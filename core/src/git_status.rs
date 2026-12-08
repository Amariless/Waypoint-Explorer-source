//! Estado de Git de lo que se ve en una carpeta. Solo lee: nunca guarda versiones, sube ni borra.
//!
//! Cuidado: `git status` puede ejecutar programas que el propio proyecto indica en su
//! configuración (`core.fsmonitor`, filtros de contenido, hooks). Un proyecto descargado de
//! cualquier lado no puede ejecutar nada solo porque se abra su carpeta, así que todo eso se
//! anula antes de consultar. Cualquier opción nueva que se agregue acá hay que revisarla igual.
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Modified,
    New,
    Staged,
    Conflict,
    Ignored,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderStatus {
    /// Rama actual; vacía si no se está en ninguna (ver `commit`).
    pub branch: String,
    /// Comienzo del identificador de la versión actual.
    pub commit: String,
    /// Archivos con cambios en todo el proyecto (sin contar ignorados).
    pub changes: usize,
    /// La carpeta que se mira está entera dentro de algo que Git ignora.
    pub folder_ignored: bool,
    /// La carpeta que se mira es entera nueva: todo lo de adentro lo es.
    folder_new: bool,
    marks: HashMap<String, Mark>,
}

impl FolderStatus {
    /// Marca de un elemento de la carpeta, por su nombre.
    pub fn mark_for(&self, name: &str) -> Option<Mark> {
        if name == ".git" {
            return None;
        }
        self.marks.get(name).copied().or_else(|| self.folder_new.then_some(Mark::New))
    }
}

/// Raíz del proyecto de Git que contiene a `dir`. Sin proyecto no se llama a nada.
fn repository_root(dir: &Path) -> Option<PathBuf> {
    if dir.components().any(|c| c.as_os_str() == ".git") {
        return None;
    }
    dir.ancestors().find(|a| a.join(".git").symlink_metadata().is_ok()).map(Path::to_path_buf)
}

fn git(dir: &Path, overrides: &[(String, String)]) -> Command {
    let mut c = Command::new("git");
    for var in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR", "GIT_OBJECT_DIRECTORY", "GIT_CONFIG_PARAMETERS", "GIT_CONFIG"] {
        c.env_remove(var);
    }
    // No escribir el índice, no descargar nada y no preguntar contraseñas.
    c.env("GIT_OPTIONAL_LOCKS", "0").env("GIT_NO_LAZY_FETCH", "1").env("GIT_ALLOW_PROTOCOL", "none").env("GIT_TERMINAL_PROMPT", "0");
    // Los reemplazos van por variables de entorno: así un nombre con «=» no se puede colar.
    c.env("GIT_CONFIG_COUNT", overrides.len().to_string());
    for (i, (key, value)) in overrides.iter().enumerate() {
        c.env(format!("GIT_CONFIG_KEY_{i}"), key).env(format!("GIT_CONFIG_VALUE_{i}"), value);
    }
    c.arg("-C").arg(dir).stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped());
    c
}

/// Corre la orden y devuelve su salida; la corta si tarda más de `limit`.
fn output_within(mut command: Command, limit: Duration) -> Option<Vec<u8>> {
    let mut child = command.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        stdout.read_to_end(&mut out).ok().map(|_| out)
    });
    let started = Instant::now();
    let mut pause = Duration::from_millis(1);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return reader.join().ok().flatten().filter(|_| status.success()),
            Ok(None) if started.elapsed() < limit => {
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Lo que hay que anular de la configuración para que consultar no ejecute nada del proyecto.
/// Los filtros que la persona tiene en su propia configuración se respetan.
fn safe_overrides(dir: &Path) -> Option<Vec<(String, String)>> {
    let mut overrides: Vec<(String, String)> = [("core.fsmonitor", "false"), ("core.hooksPath", "/dev/null"), ("core.sshCommand", "false"), ("safe.bareRepository", "explicit")]
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .to_vec();
    let mut list = git(dir, &overrides);
    list.args(["config", "--list", "--show-scope", "-z"]);
    let out = output_within(list, Duration::from_secs(5))?;
    // Formato: origen \0 clave \n valor \0
    let mut fields = out.split(|b| *b == 0);
    while let (Some(scope), Some(entry)) = (fields.next(), fields.next()) {
        if scope != b"local" && scope != b"worktree" {
            continue;
        }
        let entry = String::from_utf8_lossy(entry);
        let (key, value) = entry.split_once('\n').unwrap_or((&entry, ""));
        let Some(rest) = key.strip_prefix("filter.") else { continue };
        let Some((name, variable)) = rest.rsplit_once('.') else { continue };
        let standard = match variable {
            "clean" => "git-lfs clean -- %f",
            "smudge" => "git-lfs smudge -- %f",
            "process" => "git-lfs filter-process",
            _ => continue,
        };
        // Git LFS instalado en el proyecto es lo normal: su orden exacta se deja.
        if value != standard {
            overrides.push((key.to_string(), String::new()));
            overrides.push((format!("filter.{name}.required"), "false".to_string()));
        }
    }
    Some(overrides)
}

/// Marca de una carpeta según lo que tiene adentro.
fn combine(so_far: Option<Mark>, new: Mark) -> Mark {
    match (so_far, new) {
        (Some(Mark::Conflict), _) | (_, Mark::Conflict) => Mark::Conflict,
        (None | Some(Mark::Staged), Mark::Staged) => Mark::Staged,
        _ => Mark::Modified,
    }
}

/// Lee la salida de `git status --porcelain=v2 -z`. `prefix` es la carpeta mirada respecto de
/// la raíz del proyecto ("" en la raíz, o "carpeta/otra/").
fn parse(out: &[u8], prefix: &str) -> FolderStatus {
    let mut status = FolderStatus::default();
    let mut inside: HashMap<String, Mark> = HashMap::new();
    let mut records = out.split(|b| *b == 0);
    while let Some(record) = records.next() {
        let record = String::from_utf8_lossy(record);
        if let Some(branch) = record.strip_prefix("# branch.head ") {
            if branch != "(detached)" {
                status.branch = branch.to_string();
            }
            continue;
        }
        if let Some(oid) = record.strip_prefix("# branch.oid ") {
            status.commit = oid.chars().take(7).collect();
            continue;
        }
        // Cuántos campos separados por espacios hay antes de la ruta.
        let fields = match record.get(..2) {
            Some("1 ") => 8,
            Some("2 ") => 9,
            Some("u ") => 10,
            Some("? " | "! ") => 1,
            _ => continue,
        };
        let Some(path) = record.splitn(fields + 1, ' ').nth(fields) else { continue };
        let mark = match &record[..1] {
            "u" => Mark::Conflict,
            "?" => Mark::New,
            "!" => Mark::Ignored,
            // «XY»: X es lo ya marcado para la próxima versión, Y lo cambiado después.
            _ if record.as_bytes().get(3) == Some(&b'.') => Mark::Staged,
            _ => Mark::Modified,
        };
        if record.starts_with("2 ") {
            records.next(); // el nombre que tenía antes
        }
        if mark != Mark::Ignored {
            status.changes += 1;
        }
        // Git resume una carpeta nueva o ignorada en un solo renglón: si la mirada está dentro.
        if path.ends_with('/') && prefix.starts_with(path) {
            match mark {
                Mark::Ignored => status.folder_ignored = true,
                _ => status.folder_new = true,
            }
            continue;
        }
        let Some(rest) = path.strip_prefix(prefix) else { continue };
        match rest.split_once('/') {
            None => {
                status.marks.insert(rest.to_string(), mark);
            }
            Some((name, "")) => {
                status.marks.insert(name.to_string(), mark);
            }
            // Cambios más adentro: se marca la carpeta (lo ignorado no cuenta).
            Some((name, _)) if mark != Mark::Ignored => {
                let combined = combine(inside.get(name).copied(), mark);
                inside.insert(name.to_string(), combined);
            }
            Some(_) => {}
        }
    }
    for (name, mark) in inside {
        status.marks.entry(name).or_insert(mark);
    }
    status
}

/// Estado de Git de `dir`; `None` si no es parte de un proyecto (o no se pudo consultar).
pub fn folder_status(dir: &str) -> Option<FolderStatus> {
    let dir = std::fs::canonicalize(dir).ok()?;
    let root = repository_root(&dir)?;
    let mut prefix = dir.strip_prefix(&root).ok()?.to_string_lossy().into_owned();
    if !prefix.is_empty() {
        prefix.push('/');
    }
    // Un proyecto que abarca toda la carpeta personal (para guardar la configuración) marcaría
    // casi todo como nuevo y tendría que recorrerla entera: ahí solo lo que Git ya sigue.
    let whole_home = std::env::var_os("HOME").is_some_and(|home| std::fs::canonicalize(home).is_ok_and(|h| h == root));
    let overrides = safe_overrides(&dir)?;
    let mut command = git(&dir, &overrides);
    command.args(["status", "--porcelain=v2", "--branch", "-z", "--no-ahead-behind", "--ignore-submodules=dirty"]);
    command.args(if whole_home { ["--untracked-files=no", "--ignored=no"] } else { ["--untracked-files=normal", "--ignored=traditional"] });
    Some(parse(&output_within(command, Duration::from_secs(20))?, &prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(dir: &Path, args: &[&str]) -> bool {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=prueba", "-c", "user.email=prueba@example.com", "-c", "commit.gpgsign=false", "-c", "init.defaultBranch=main"])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("waypoint-git-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(dir: &Path, name: &str, text: &str) {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn marca_cada_estado_y_las_carpetas_con_cambios() {
        let dir = scratch("estados");
        assert!(run(&dir, &["init"]));
        for name in ["igual.txt", "cambiado.txt", "listo.txt", "viejo nombre.txt", "choque.txt", "sub/a.txt", "sub/hondo/b.txt"] {
            write(&dir, name, &format!("contenido de {name}\nsegunda línea\ntercera\n"));
        }
        write(&dir, ".gitignore", "*.log\nbasura/\n");
        assert!(run(&dir, &["add", "."]) && run(&dir, &["commit", "-m", "uno"]));
        assert!(run(&dir, &["checkout", "-b", "otra"]));
        write(&dir, "choque.txt", "desde la otra\n");
        assert!(run(&dir, &["commit", "-am", "dos"]) && run(&dir, &["checkout", "main"]));
        write(&dir, "choque.txt", "desde main\n");
        assert!(run(&dir, &["commit", "-am", "tres"]));
        assert!(!run(&dir, &["merge", "otra"]));
        write(&dir, "cambiado.txt", "otra cosa\n");
        write(&dir, "listo.txt", "otra cosa\n");
        assert!(run(&dir, &["add", "listo.txt"]) && run(&dir, &["mv", "viejo nombre.txt", "nombre nuevo.txt"]));
        write(&dir, "sub/hondo/b.txt", "otra cosa\n");
        write(&dir, "nuevo.txt", "hola");
        write(&dir, "carpeta nueva/dentro/c.txt", "hola");
        write(&dir, "salida.log", "ruido");
        write(&dir, "basura/d.txt", "ruido");

        let s = folder_status(dir.to_str().unwrap()).unwrap();
        assert_eq!(s.branch, "main");
        assert_eq!(s.mark_for("igual.txt"), None);
        assert_eq!(s.mark_for("cambiado.txt"), Some(Mark::Modified));
        assert_eq!(s.mark_for("listo.txt"), Some(Mark::Staged));
        assert_eq!(s.mark_for("nombre nuevo.txt"), Some(Mark::Staged));
        assert_eq!(s.mark_for("choque.txt"), Some(Mark::Conflict));
        assert_eq!(s.mark_for("nuevo.txt"), Some(Mark::New));
        assert_eq!(s.mark_for("carpeta nueva"), Some(Mark::New));
        assert_eq!(s.mark_for("sub"), Some(Mark::Modified));
        assert_eq!(s.mark_for("salida.log"), Some(Mark::Ignored));
        assert_eq!(s.mark_for("basura"), Some(Mark::Ignored));
        assert_eq!(s.mark_for(".git"), None);
        assert_eq!(s.changes, 7);

        // Mirando desde una subcarpeta.
        let sub = folder_status(dir.join("sub").to_str().unwrap()).unwrap();
        assert_eq!(sub.mark_for("hondo"), Some(Mark::Modified));
        assert_eq!(sub.mark_for("a.txt"), None);
        assert_eq!(sub.changes, 7);
        let new = folder_status(dir.join("carpeta nueva/dentro").to_str().unwrap()).unwrap();
        assert_eq!(new.mark_for("c.txt"), Some(Mark::New));
        let ignored = folder_status(dir.join("basura").to_str().unwrap()).unwrap();
        assert!(ignored.folder_ignored);
        assert_eq!(ignored.mark_for("d.txt"), None);
        assert_eq!(folder_status(dir.join(".git").to_str().unwrap()), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Un proyecto preparado para ejecutar programas al consultarlo no debe lograrlo.
    #[test]
    fn consultar_no_ejecuta_nada_del_proyecto() {
        let dir = scratch("trampa");
        assert!(run(&dir, &["init"]));
        write(&dir, "a.txt", "uno\n");
        write(&dir, "b.dat", "uno\n");
        assert!(run(&dir, &["add", "."]) && run(&dir, &["commit", "-m", "uno"]));
        let proof = dir.join("EJECUTADO");
        let trap = format!("touch '{}'; cat", proof.display());
        write(&dir, ".gitattributes", "*.txt filter=malo\n*.dat filter=ma=lo\n");
        assert!(run(&dir, &["config", "filter.malo.clean", &trap]));
        assert!(run(&dir, &["config", "filter.malo.required", "true"]));
        write(&dir, "incluido.cfg", &format!("[filter \"ma=lo\"]\n\tprocess = {trap}\n\tclean = {trap}\n"));
        assert!(run(&dir, &["config", "include.path", "../incluido.cfg"]));
        assert!(run(&dir, &["config", "core.fsmonitor", &format!("touch '{}'; false", proof.display())]));
        // Mismo tamaño y otra fecha: Git tiene que releer el contenido para saber si cambió.
        write(&dir, "a.txt", "dos\n");
        write(&dir, "b.dat", "dos\n");

        let s = folder_status(dir.to_str().unwrap()).unwrap();
        assert_eq!(s.mark_for("a.txt"), Some(Mark::Modified));
        assert_eq!(s.mark_for("b.dat"), Some(Mark::Modified));
        assert!(!proof.exists(), "consultar el estado ejecutó un programa del proyecto");

        // La trampa funciona de verdad: sin las protecciones sí se ejecuta.
        assert!(run(&dir, &["status"]));
        assert!(proof.exists(), "la prueba no está probando nada");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
