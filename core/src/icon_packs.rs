// Paquetes de íconos de terceros: Papirus (descarga con suma comprobada) e importar un tema propio
// desde una carpeta o un archivo zip/tar. Todo va a `~/.local/share/icons` (la carpeta de temas del
// usuario). Papirus es GPL-3.0: se descarga aparte, nunca va dentro de la app (autoría en CREDITOS.md).

use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const PAPIRUS_VERSION: &str = "20260801";
pub const PAPIRUS_URL: &str = "https://github.com/PapirusDevelopmentTeam/papirus-icon-theme/archive/refs/tags/20260801.tar.gz";
pub const PAPIRUS_SHA256: &str = "646f622e9e7e9e65eef9d0ab58999d4920ddb33d98e6a75232627cfe3bd508f9";
pub const PAPIRUS_SIZE: u64 = 33_053_628;
/// Tope de lo que se acepta al importar (archivo y ya extraído), contra bombas de compresión.
pub const MAX_ARCHIVE_BYTES: u64 = 300 * 1024 * 1024;
pub const MAX_EXTRACTED_BYTES: u64 = 600 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 120_000;

pub fn icons_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
    base.join("icons")
}

pub fn theme_present(name: &str) -> bool {
    let mut dirs = vec![icons_dir(), PathBuf::from("/usr/share/icons"), PathBuf::from("/usr/local/share/icons")];
    if let Some(h) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(h).join(".icons"));
    }
    dirs.iter().any(|d| d.join(name).join("index.theme").is_file())
}

pub fn papirus_installed() -> bool {
    theme_present("Papirus")
}

/// ¿Es una ruta de archivo comprimido segura? Relativa y sin `..`.
pub fn safe_entry_path(p: &str) -> bool {
    let path = Path::new(p);
    !p.is_empty() && !path.is_absolute() && path.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// Descarga Papirus (versión fija), comprueba la suma y deja solo los temas `Papirus` y
/// `Papirus-Dark` más su licencia y autores. `progress(bajado, total)`; `cancel` lo corta.
pub fn install_papirus(progress: &dyn Fn(u64, u64), cancel: &AtomicBool) -> Result<(), String> {
    let work = crate::sidecar::cache_dir().join("papirus-download");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let result = (|| {
        let file = work.join("papirus.tar.gz");
        let mut child = std::process::Command::new("curl")
            .args(["-fsSL", "--max-filesize", "60000000", "-o"])
            .arg(&file)
            .arg(PAPIRUS_URL)
            .stdin(std::process::Stdio::null())
            .spawn()
            .map_err(|_| "No se pudo descargar (falta curl).".to_string())?;
        loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Cancelado.".to_string());
            }
            progress(std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0), PAPIRUS_SIZE);
            match child.try_wait() {
                Ok(Some(status)) if status.success() => break,
                Ok(Some(_)) => return Err("La descarga falló. Revisa la conexión.".to_string()),
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(150)),
                Err(e) => return Err(e.to_string()),
            }
        }
        progress(PAPIRUS_SIZE, PAPIRUS_SIZE);
        let sum = crate::checksum::sha256_hex(&file).map_err(|e| e.to_string())?;
        if sum != PAPIRUS_SHA256 {
            return Err("La descarga no coincide con la suma esperada. No se instaló.".to_string());
        }
        let out = work.join("x");
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let status = std::process::Command::new("tar")
            .args(["xzf"])
            .arg(&file)
            .args(["-C"])
            .arg(&out)
            .args(["--strip-components=1", "--no-same-owner", "--wildcards", "*/Papirus/*", "*/Papirus-Dark/*", "*/LICENSE", "*/AUTHORS"])
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("No se pudo extraer Papirus.".to_string());
        }
        sanitize_symlinks(&out);
        for name in ["Papirus", "Papirus-Dark"] {
            let src = out.join(name);
            if !src.is_dir() {
                continue;
            }
            for extra in ["LICENSE", "AUTHORS"] {
                let _ = std::fs::copy(out.join(extra), src.join(extra));
            }
            move_into_icons(&src, name)?;
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn move_into_icons(src: &Path, name: &str) -> Result<(), String> {
    let dir = icons_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(name);
    let _ = std::fs::remove_dir_all(&dest);
    // rename si es el mismo disco; si no, copia.
    if std::fs::rename(src, &dest).is_ok() {
        return Ok(());
    }
    let status = std::process::Command::new("cp").arg("-a").arg(src).arg(&dest).status().map_err(|e| e.to_string())?;
    status.success().then_some(()).ok_or_else(|| "No se pudo copiar el tema.".to_string())
}

/// Borra los enlaces simbólicos que apuntan fuera de `root` (un paquete de íconos solo necesita
/// enlaces internos y relativos).
pub fn sanitize_symlinks(root: &Path) {
    let Ok(root_canon) = root.canonicalize() else { return };
    for entry in walkdir::WalkDir::new(root).follow_links(false).into_iter().flatten() {
        if !entry.path_is_symlink() {
            continue;
        }
        let ok = std::fs::read_link(entry.path()).ok().is_some_and(|t| {
            if t.is_absolute() {
                return false;
            }
            let base = entry.path().parent().unwrap_or(root);
            // Resuelve sin seguir enlaces intermedios: normaliza `..` a mano.
            let mut resolved = base.canonicalize().unwrap_or_else(|_| base.to_path_buf());
            for c in t.components() {
                match c {
                    Component::ParentDir => {
                        resolved.pop();
                    }
                    Component::Normal(n) => resolved.push(n),
                    _ => {}
                }
            }
            resolved.starts_with(&root_canon)
        });
        if !ok {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Importa un tema desde una carpeta, un `.zip` o un `.tar(.gz/.xz/.bz2/.zst)`. Devuelve el nombre
/// con el que quedó en `~/.local/share/icons`.
pub fn import_theme(src: &Path) -> Result<String, String> {
    let work = crate::sidecar::cache_dir().join("icon-import");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let result = (|| {
        let stage = work.join("stage");
        std::fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
        if src.is_dir() {
            let status = std::process::Command::new("cp").arg("-a").arg(src).arg(stage.join(src.file_name().unwrap_or_default())).status().map_err(|e| e.to_string())?;
            if !status.success() {
                return Err("No se pudo leer la carpeta.".to_string());
            }
        } else {
            let size = std::fs::metadata(src).map_err(|e| e.to_string())?.len();
            if size > MAX_ARCHIVE_BYTES {
                return Err("El archivo es demasiado grande (más de 300 MB).".to_string());
            }
            let lower = src.to_string_lossy().to_lowercase();
            if lower.ends_with(".zip") {
                extract_zip(src, &stage)?;
            } else {
                extract_tar(src, &stage)?;
            }
        }
        sanitize_symlinks(&stage);
        if dir_size(&stage) > MAX_EXTRACTED_BYTES {
            return Err("El tema ocupa demasiado (más de 600 MB).".to_string());
        }
        // El tema es la carpeta (a lo sumo dos niveles adentro) que tiene index.theme.
        let theme_dir = walkdir::WalkDir::new(&stage)
            .max_depth(3)
            .into_iter()
            .flatten()
            .find(|e| e.file_name() == "index.theme" && e.depth() <= 2)
            .and_then(|e| e.path().parent().map(|p| p.to_path_buf()))
            .ok_or_else(|| "No parece un tema de íconos (falta index.theme).".to_string())?;
        let base = theme_dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Importado".to_string());
        let name: String = base.chars().filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ')).collect();
        let name = if name.trim().is_empty() { "Importado".to_string() } else { name };
        let mut final_name = name.clone();
        let mut n = 2;
        while icons_dir().join(&final_name).exists() {
            final_name = format!("{name} {n}");
            n += 1;
        }
        move_into_icons(&theme_dir, &final_name)?;
        Ok(final_name)
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn dir_size(root: &Path) -> u64 {
    walkdir::WalkDir::new(root).into_iter().flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum()
}

fn extract_zip(src: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(src).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| "No se pudo leer el zip.".to_string())?;
    if zip.len() > MAX_ENTRIES {
        return Err("El zip tiene demasiados archivos.".to_string());
    }
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        // Rutas que se salen de la carpeta (../, absolutas) se ignoran.
        let Some(rel) = entry.enclosed_name() else { continue };
        if entry.is_symlink() {
            continue;
        }
        total = total.saturating_add(entry.size());
        if total > MAX_EXTRACTED_BYTES {
            return Err("El zip ocupa demasiado al abrirse (más de 600 MB).".to_string());
        }
        let out = dest.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
            // `take` por si el tamaño declarado miente.
            std::io::copy(&mut std::io::Read::take(&mut entry, MAX_EXTRACTED_BYTES), &mut f).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn extract_tar(src: &Path, dest: &Path) -> Result<(), String> {
    let list = std::process::Command::new("tar").arg("-tf").arg(src).output().map_err(|e| e.to_string())?;
    if !list.status.success() {
        return Err("No se pudo leer el archivo (¿es un zip o tar?).".to_string());
    }
    let names = String::from_utf8_lossy(&list.stdout);
    let mut count = 0;
    for line in names.lines() {
        count += 1;
        if count > MAX_ENTRIES || !safe_entry_path(line.trim_end_matches('/')) && !line.trim_end_matches('/').is_empty() {
            return Err("El archivo trae rutas que se salen de la carpeta o demasiados elementos.".to_string());
        }
    }
    let status = std::process::Command::new("tar")
        .arg("-xf")
        .arg(src)
        .arg("-C")
        .arg(dest)
        .args(["--no-same-owner", "--no-same-permissions"])
        .status()
        .map_err(|e| e.to_string())?;
    status.success().then_some(()).ok_or_else(|| "No se pudo extraer el archivo.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rutas_seguras() {
        assert!(safe_entry_path("Tema/index.theme"));
        assert!(!safe_entry_path("../fuera"));
        assert!(!safe_entry_path("a/../../fuera"));
        assert!(!safe_entry_path("/etc/passwd"));
        assert!(!safe_entry_path(""));
    }
    #[test]
    fn los_enlaces_que_salen_se_borran() {
        let dir = std::env::temp_dir().join(format!("wp-sym-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::write(dir.join("a/real.svg"), "x").unwrap();
        std::os::unix::fs::symlink("real.svg", dir.join("a/bueno.svg")).unwrap();
        std::os::unix::fs::symlink("../../../etc/passwd", dir.join("a/malo.svg")).unwrap();
        std::os::unix::fs::symlink("/etc/passwd", dir.join("a/malo2.svg")).unwrap();
        sanitize_symlinks(&dir);
        assert!(dir.join("a/bueno.svg").exists());
        assert!(!dir.join("a/malo.svg").is_symlink());
        assert!(!dir.join("a/malo2.svg").is_symlink());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
