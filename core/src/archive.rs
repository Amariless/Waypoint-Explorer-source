// Extraer archivadores — se apoya en `7z` (p7zip), que solo instalando ESE
// binario ya entiende zip/7z/rar/tar/gz/bz2/xz/etc, así que no hace falta
// una librería de Rust distinta por formato ni adivinar cuál usar según la
// extensión (mismo criterio que el resto del backend: shellear a un
// binario del sistema ya instalado en vez de sumar una dependencia pesada
// — ver xdg-mime, busctl, etc.).

use std::path::Path;

/// "archivo.tar.gz" → "archivo" — file_stem() de std solo saca la ÚLTIMA
/// extensión ("archivo.tar"), así que las dobles hay que pelarlas a mano.
fn archive_base_name(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    for suffix in [".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst", ".tar.lz"] {
        if let Some(stripped) = name.strip_suffix(suffix) {
            return stripped.to_string();
        }
    }
    path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or(name)
}

/// Nombre del ejecutable de 7-Zip disponible: según la distribución se llama
/// `7z` (p7zip), `7zz` (7zip oficial, Debian 13/Ubuntu 24.04+), `7za` o `7zr`
/// (estos dos sin soporte de rar). Si no hay ninguno, `7z` y el error dice qué instalar.
fn seven_zip_binary() -> &'static str {
    static BIN: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    BIN.get_or_init(|| {
        let path = std::env::var_os("PATH").unwrap_or_default();
        ["7z", "7zz", "7za", "7zr"]
            .into_iter()
            .find(|b| std::env::split_paths(&path).any(|d| d.join(b).is_file()))
            .unwrap_or("7z")
    })
}

/// Base de todos los Command de 7z — con `LC_ALL=C`: los nombres de campo
/// del listado `-slt` (Path/Folder/Size/...) que se parsean literalmente
/// acá no están garantizados bajo otro locale, y así los mensajes de error
/// también salen estables. Los comandos que reciben NOMBRES de entradas
/// además llevan `-spd` (disable pattern matching): 7z interpreta `*` y
/// `?` como comodines por defecto — borrar/extraer la entrada "100*.txt"
/// se llevaba TODAS las que matchearan el patrón, no solo esa.
fn seven_zip() -> std::process::Command {
    let mut cmd = std::process::Command::new(seven_zip_binary());
    cmd.env("LC_ALL", "C");
    // Sin teclado: ante un comprimido con contraseña 7z se quedaba esperando que alguien la escriba.
    cmd.stdin(std::process::Stdio::null());
    cmd
}

/// Lo que dijo 7z al fallar, en palabras de la app.
fn seven_zip_error(stderr: &str) -> String {
    if stderr.contains("Wrong password") || stderr.contains("Cannot open encrypted") {
        "El comprimido tiene contraseña".to_string()
    } else {
        stderr.trim().to_string()
    }
}

/// En una orden del sistema caben unos 2 MB de argumentos, contando el entorno: con decenas de miles
/// de nombres hay que repartirlos en tandas. No van en un archivo de lista porque 7z le recorta los
/// espacios a cada línea: «informe.txt » acabaría siendo «informe.txt».
const ARG_BUDGET: usize = 500_000;

fn batches<T: AsRef<std::ffi::OsStr>>(names: &[T]) -> Vec<&[T]> {
    let mut out = Vec::new();
    let (mut start, mut used) = (0, 0);
    for (i, name) in names.iter().enumerate() {
        let cost = name.as_ref().len() + 16; // el texto, su cierre y el puntero
        if used + cost > ARG_BUDGET && i > start {
            out.push(&names[start..i]);
            (start, used) = (i, 0);
        }
        used += cost;
    }
    if start < names.len() {
        out.push(&names[start..]);
    }
    out
}

/// Cambia un comprimido. Si el cambio necesita varias órdenes, se hace sobre una copia que solo al
/// final reemplaza al original: un fallo a mitad no lo deja a medias. Con una sola, 7z ya trabaja así.
fn edit_archive(archive: &Path, steps: usize, change: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
    if steps <= 1 {
        return change(archive);
    }
    let failed = |e: std::io::Error| format!("No se pudo preparar la copia del comprimido: {e}");
    let real = std::fs::canonicalize(archive).map_err(failed)?;
    let ext = real.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let copy = real.with_file_name(format!(".waypoint-editar-{}-{stamp}.{ext}", std::process::id()));
    let result = std::fs::copy(&real, &copy).map_err(failed).and_then(|_| change(&copy)).and_then(|()| std::fs::rename(&copy, &real).map_err(failed));
    if result.is_err() {
        let _ = std::fs::remove_file(&copy);
    }
    result
}

// En todas las órdenes, los nombres van después de `--`: sin eso, un archivo llamado «-r» o
// «@lista» se tomaba como una orden para 7z.

/// Para que `run_7z` pueda leer el avance. Van antes del `--` de cada orden.
const PROGRESS: [&str; 2] = ["-bso0", "-bsp1"];

/// Corre un comando de 7z mostrando el avance: `-bsp1` hace que 7z escriba
/// "NN%" en su salida, y ese número va a `progress` (modo porcentaje). Si se
/// cancela desde la UI se mata el proceso. Sin `progress` corre igual.
fn run_7z(cmd: std::process::Command, progress: Option<&crate::fs_ops::OpProgress>) -> Result<(), String> {
    run_7z_part(cmd, progress, (0, 1))
}

/// `part` = (tanda, total de tandas), para que el avance no vuelva a cero en cada una.
fn run_7z_part(mut cmd: std::process::Command, progress: Option<&crate::fs_ops::OpProgress>, part: (usize, usize)) -> Result<(), String> {
    use std::io::Read;
    use std::sync::atomic::Ordering;
    cmd.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("No se pudo ejecutar 7z (instala 'p7zip' o '7zip'): {e}"))?;
    if let Some(p) = progress {
        p.percent_mode.store(true, Ordering::Relaxed);
        p.total.store(100, Ordering::Relaxed);
    }
    let mut stderr = child.stderr.take();
    let err_thread = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(e) = stderr.as_mut() {
            let _ = e.read_to_string(&mut text);
        }
        text
    });
    if let Some(mut out) = child.stdout.take() {
        let mut buf = [0u8; 512];
        let mut cancelled = false;
        while let Ok(n) = out.read(&mut buf) {
            if n == 0 {
                break;
            }
            if let Some(p) = progress {
                if p.cancelled.load(Ordering::Relaxed) {
                    cancelled = true;
                    break;
                }
                // El último "NN%" del trozo leído.
                let text = String::from_utf8_lossy(&buf[..n]);
                if let Some(idx) = text.rfind('%') {
                    let digits: String = text[..idx].chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
                    if let Ok(v) = digits.parse::<u64>() {
                        p.done.store((part.0 as u64 * 100 + v.min(100)) / part.1 as u64, Ordering::Relaxed);
                    }
                }
            }
        }
        if cancelled {
            let _ = child.kill();
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let stderr_text = err_thread.join().unwrap_or_default();
    if progress.is_some_and(|p| p.cancelled.load(Ordering::Relaxed)) {
        return Err("Cancelado".to_string());
    }
    if !status.success() {
        return Err(seven_zip_error(&stderr_text));
    }
    Ok(())
}

fn run_7z_extract(archive_path: &str, dest_dir: &Path, progress: Option<&crate::fs_ops::OpProgress>) -> Result<(), String> {
    std::fs::create_dir_all(dest_dir).map_err(|e| format!("No se pudo crear la carpeta de destino: {e}"))?;
    let mut cmd = seven_zip();
    cmd.arg("x").arg("-spd").arg("-p").arg("-y").args(PROGRESS).arg(format!("-o{}", dest_dir.to_string_lossy())).arg("--").arg(archive_path);
    run_7z(cmd, progress).map_err(|e| format!("7z no pudo extraer el archivo: {e}"))
}

/// Limpieza de carpetas temporales viejas de esta app en /tmp (preview de
/// comprimidos, staging de escritura, movimientos entre comprimidos) —
/// extract_single_to_temp nunca limpiaba las suyas y /tmp crecía sin límite
/// a lo largo de las sesiones. Se llama una vez al arrancar; sobrevivientes
/// de más de 24 horas (de sesiones anteriores, no la de ahora) se borran.
pub fn cleanup_stale_temp() {
    let base = std::env::temp_dir();
    for dir in ["waypoint-archive-preview", "waypoint-archive-write", "waypoint-archive-move"] {
        let dir = base.join(dir);
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let cutoff = std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(24 * 3600));
        let Some(cutoff) = cutoff else { continue };
        for entry in entries.flatten() {
            let stale = entry.metadata().and_then(|m| m.modified()).map(|m| m < cutoff).unwrap_or(false);
            if stale {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
}

/// Extrae en una carpeta nueva AL LADO del archivador, con su mismo
/// nombre (sin extensión) — así "Extraer aquí" nunca desparrama archivos
/// sueltos en la carpeta actual, sea cual sea el contenido real del
/// archivador. Devuelve la ruta de la carpeta creada.
pub fn extract_archive_here(archive_path: String, progress: Option<&crate::fs_ops::OpProgress>) -> Result<String, String> {
    let path = Path::new(&archive_path);
    let parent = path.parent().ok_or("Ruta inválida")?;
    let base = archive_base_name(path);
    let mut dest = parent.join(&base);
    let mut i = 2;
    // La carpeta se crea acá mismo (falla si ya hay algo): dos extracciones a la vez no comparten
    // carpeta, y si esta falla se puede borrar sin tocar la de la otra.
    loop {
        match std::fs::create_dir(&dest) {
            Ok(()) => break,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                dest = parent.join(format!("{base} ({i})"));
                i += 1;
            }
            Err(e) => return Err(format!("No se pudo crear la carpeta de destino: {e}")),
        }
    }
    // Si se cancela o falla (disco lleno...), se quita lo que quedó a medias.
    if let Err(e) = run_7z_extract(&archive_path, &dest, progress) {
        let _ = std::fs::remove_dir_all(&dest);
        return Err(e);
    }
    Ok(dest.to_string_lossy().to_string())
}

/// "Comprimir" — pedido real: "aprovecha el espacio extra [del menú de
/// clic derecho en vacío] para funciones como... comprimir". Arma un
/// archivo .zip nuevo (formato más compatible/universal, se abre en
/// cualquier lado incluso fuera de Linux) al lado de `dest_archive`, con
/// TODO lo que haya en `source_dir` adentro — usado desde el menú de
/// fondo para comprimir la carpeta ACTUAL entera. `dest_archive` ya viene
/// con nombre único resuelto del lado del llamador (mismo criterio que
/// unique_create_name en fs_ops). "7z a" agrega cada entrada de
/// source_dir por separado (no el directorio en sí) para que el .zip
/// resultante tenga los archivos/carpetas SUELTOS adentro, no un único
/// nivel extra con el nombre de la carpeta original envolviendo todo.
pub fn compress_dir_contents(source_dir: &str, dest_archive: &str, progress: Option<&crate::fs_ops::OpProgress>) -> Result<String, String> {
    let read = |e: std::io::Error| format!("No se pudo leer la carpeta a comprimir: {e}");
    let entries: Vec<std::path::PathBuf> = std::fs::read_dir(source_dir).map_err(read)?.map(|e| e.map(|e| e.path())).collect::<Result<_, _>>().map_err(read)?;
    if entries.is_empty() {
        return Err("La carpeta está vacía, no hay nada que comprimir".to_string());
    }
    compress_entries(&entries, dest_archive, progress)
}

/// "Comprimir" sobre una SELECCIÓN puntual de archivos/carpetas — pedido
/// real (revisión de comodidad): "no se puede comprimir una selección,
/// solo la carpeta entera desde el menú de fondo". Mismo "7z a" de
/// compress_dir_contents, generalizado para recibir rutas sueltas en vez
/// de leer un directorio completo.
pub fn compress_paths(paths: &[String], dest_archive: &str, progress: Option<&crate::fs_ops::OpProgress>) -> Result<String, String> {
    if paths.is_empty() {
        return Err("No hay nada seleccionado para comprimir".to_string());
    }
    let entries: Vec<std::path::PathBuf> = paths.iter().map(std::path::PathBuf::from).collect();
    compress_entries(&entries, dest_archive, progress)
}

fn compress_entries(entries: &[std::path::PathBuf], dest_archive: &str, progress: Option<&crate::fs_ops::OpProgress>) -> Result<String, String> {
    compress_entries_with(entries, dest_archive, &CompressOptions::default(), progress)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompressFormat {
    Zip,
    SevenZ,
    TarGz,
    TarXz,
    TarZst,
}

impl CompressFormat {
    pub const ALL: [CompressFormat; 5] = [CompressFormat::Zip, CompressFormat::SevenZ, CompressFormat::TarGz, CompressFormat::TarXz, CompressFormat::TarZst];
    pub fn extension(self) -> &'static str {
        match self {
            CompressFormat::Zip => "zip",
            CompressFormat::SevenZ => "7z",
            CompressFormat::TarGz => "tar.gz",
            CompressFormat::TarXz => "tar.xz",
            CompressFormat::TarZst => "tar.zst",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            CompressFormat::Zip => "ZIP (abre en cualquier sistema)",
            CompressFormat::SevenZ => "7z (comprime más)",
            CompressFormat::TarGz => "tar.gz (estándar en Linux)",
            CompressFormat::TarXz => "tar.xz (comprime mucho, lento)",
            CompressFormat::TarZst => "tar.zst (rápido y bueno)",
        }
    }
    pub fn supports_password(self) -> bool {
        matches!(self, CompressFormat::Zip | CompressFormat::SevenZ)
    }
}

#[derive(Clone, Debug)]
pub struct CompressOptions {
    pub format: CompressFormat,
    /// 0 = solo empaquetar, 1 = rápida, 5 = normal, 9 = máxima.
    pub level: u8,
    pub password: Option<String>,
}

impl Default for CompressOptions {
    fn default() -> Self {
        CompressOptions { format: CompressFormat::Zip, level: 5, password: None }
    }
}

/// "Comprimir" con formato, nivel y contraseña a elección. `dest_archive` ya lleva su extensión.
/// Devuelve dónde quedó (si ese nombre se ocupó mientras tanto, se numera).
pub fn compress_paths_with(paths: &[String], dest_archive: &str, opts: &CompressOptions, progress: Option<&crate::fs_ops::OpProgress>) -> Result<String, String> {
    if paths.is_empty() {
        return Err("No hay nada seleccionado para comprimir".to_string());
    }
    let entries: Vec<std::path::PathBuf> = paths.iter().map(std::path::PathBuf::from).collect();
    compress_entries_with(&entries, dest_archive, opts, progress)
}

/// Comprime a un nombre provisional y recién al terminar le pone el definitivo: cancelar o fallar no
/// deja un comprimido a medias, y nunca se agrega ni se escribe encima de uno que ya estaba.
fn compress_entries_with(entries: &[std::path::PathBuf], dest_archive: &str, opts: &CompressOptions, progress: Option<&crate::fs_ops::OpProgress>) -> Result<String, String> {
    let mut names = std::collections::HashSet::new();
    if let Some(twice) = entries.iter().filter_map(|e| e.file_name()).find(|n| !names.insert(*n)) {
        return Err(format!("Hay dos archivos llamados '{}' y uno pisaría al otro dentro del comprimido", twice.to_string_lossy()));
    }
    let dest = Path::new(dest_archive);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let tmp = dest.with_file_name(format!(".waypoint-compress-{}-{stamp:x}.{}", std::process::id(), opts.format.extension()));
    if let Err(e) = write_archive(entries, &tmp, opts, progress) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    loop {
        let target = crate::fs_ops::fresh_path(dest);
        match crate::fs_ops::rename_noreplace(&tmp, &target) {
            Ok(()) => return Ok(target.to_string_lossy().to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(e.to_string());
            }
        }
    }
}

/// Borra la carpeta temporal al salir, por donde sea que se salga.
struct RemoveOnDrop(std::path::PathBuf);

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_archive(entries: &[std::path::PathBuf], dest_archive: &Path, opts: &CompressOptions, progress: Option<&crate::fs_ops::OpProgress>) -> Result<(), String> {
    // BUG REAL que reemplaza esto: pasando rutas ABSOLUTAS ("7z a dest.zip
    // /home/usuario/...") 7z solo les pela la barra inicial y el .zip salía con
    // TODA la jerarquía anidada adentro (home/usuario/...) en vez de los
    // archivos/carpetas SUELTOS. Se corre con current_dir = la carpeta de
    // cada entrada y se le pasa solo el file_name. Si las entradas vienen de
    // carpetas distintas, una llamada por carpeta (el caso común es una sola).
    let mut by_parent: std::collections::HashMap<&Path, Vec<&std::ffi::OsStr>> = std::collections::HashMap::new();
    for entry in entries {
        let Some(parent) = entry.parent() else { continue };
        let Some(name) = entry.file_name() else { continue };
        by_parent.entry(parent).or_default().push(name);
    }
    if by_parent.is_empty() {
        return Err("No hay nada seleccionado para comprimir".to_string());
    }
    let level = opts.level.min(9);
    if matches!(opts.format, CompressFormat::TarGz | CompressFormat::TarXz | CompressFormat::TarZst) {
        // Un solo `tar` con un -C por carpeta de origen.
        let mut cmd = std::process::Command::new("tar");
        match opts.format {
            CompressFormat::TarGz => {
                cmd.arg("-czf").env("GZIP", format!("-{}", level.max(1)));
            }
            CompressFormat::TarXz => {
                cmd.arg("-cJf").env("XZ_OPT", format!("-{level}"));
            }
            _ => {
                cmd.arg("--zstd").arg("-cf").env("ZSTD_CLEVEL", format!("{}", (level as u32 * 2).max(1)));
            }
        }
        cmd.arg(dest_archive);
        // Los nombres van en una lista por carpeta, separados por cero y tomados al pie de la letra:
        // así caben cualquiera que sea la cantidad y uno que empiece con guion no es una orden.
        let tmp_error = |e: std::io::Error| format!("No se pudo armar la carpeta temporal: {e}");
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let lists = std::env::temp_dir().join("waypoint-archive-write").join(format!("listas-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&lists).map_err(tmp_error)?;
        let _cleanup = RemoveOnDrop(lists.clone());
        for (i, (parent, names)) in by_parent.iter().enumerate() {
            use std::os::unix::ffi::OsStrExt;
            let mut bytes = Vec::new();
            for n in names {
                bytes.extend_from_slice(n.as_bytes());
                bytes.push(0);
            }
            let list = lists.join(i.to_string());
            std::fs::write(&list, bytes).map_err(tmp_error)?;
            cmd.arg("-C").arg(parent).args(["--null", "--verbatim-files-from", "-T"]).arg(list);
        }
        cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| format!("No se pudo ejecutar tar: {e}"))?;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    if status.success() {
                        return Ok(());
                    }
                    let mut err = String::new();
                    if let Some(mut e) = child.stderr.take() {
                        use std::io::Read;
                        let _ = e.read_to_string(&mut err);
                    }
                    return Err(format!("tar no pudo comprimir: {}", err.trim()));
                }
                Ok(None) => {
                    if progress.is_some_and(|p| p.cancelled.load(std::sync::atomic::Ordering::Relaxed)) {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err("Cancelado".to_string());
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                Err(e) => return Err(format!("tar falló: {e}")),
            }
        }
    }
    let jobs: Vec<(&Path, &[&std::ffi::OsStr])> = by_parent.iter().flat_map(|(parent, names)| batches(names).into_iter().map(move |b| (*parent, b))).collect();
    for (i, (parent, names)) in jobs.iter().enumerate() {
        let mut cmd = seven_zip();
        cmd.arg("a").arg("-spd").args(PROGRESS).arg(if opts.format == CompressFormat::SevenZ { "-t7z" } else { "-tzip" }).arg(format!("-mx={level}"));
        if let Some(pw) = opts.password.as_deref().filter(|p| !p.is_empty()) {
            cmd.arg(format!("-p{pw}"));
            // Cifrado fuerte (el de ZIP por defecto es débil); en 7z también esconde los nombres.
            cmd.arg(if opts.format == CompressFormat::SevenZ { "-mhe=on" } else { "-mem=AES256" });
        }
        cmd.arg("--").arg(dest_archive).args(*names);
        cmd.current_dir(parent);
        run_7z_part(cmd, progress, (i, jobs.len())).map_err(|e| format!("7z no pudo comprimir: {e}"))?;
    }
    Ok(())
}

// ---------- navegar ADENTRO de un comprimido, como si fuera una carpeta
// más — pedido real: "poder acceder a ellos como carpetas... sin estar
// abriendo ventanas extras de otras apps". Primera vuelta: solo lectura
// (navegar + copiar HACIA AFUERA). Escribir DENTRO (cortar/pegar/eliminar/
// renombrar hacia adentro) se sumó en una vuelta aparte — ver
// WRITABLE_EXTENSIONS/add_entries/delete_entries/rename_entry más abajo.
//
// Una "ruta virtual" es un String con la forma
// "/ruta/real/archivo.zip!/carpeta/adentro" — el separador "!/" (mismo
// criterio que las URLs jar: de Java) no aparece nunca en una ruta real
// de Linux, así que sirve para reconocer de un vistazo si una ruta común
// (String, la única "moneda" que usa el resto de la app para current_path)
// es en realidad "adentro" de un comprimido, sin tener que sumar un tipo
// nuevo por todos lados. La RAÍZ del comprimido es "archivo.zip!/" (parte
// interna vacía).
pub const VIRTUAL_SEP: &str = "!/";

/// Extensiones que 7z sabe abrir Y que tiene sentido "entrar" — no
/// cualquier cosa que 7z entienda cuenta: un .exe también lo puede listar
/// (es un ejecutable con recursos empaquetados), pero entrar ahí como si
/// fuera una carpeta no es lo que nadie espera al hacerle doble clic.
const ENTERABLE_EXTENSIONS: &[&str] = &["zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "tzst", "lz", "lzma", "cab", "iso"];

/// ¿Ya va comprimido (archivadores, paquetes, cómics, apps empaquetadas)? Volver a comprimirlo no
/// achica nada. `.tar` e `.iso` se abren como carpeta pero no comprimen, así que no cuentan.
pub fn is_already_compressed(path: &str) -> bool {
    const PACKED: &[&str] = &[
        "jar", "war", "ear", "apk", "apks", "apkm", "xapk", "aab", "ipa", "cbz", "cbr", "cb7", "epub", "whl", "crate", "deb", "rpm", "nupkg", "vsix", "zipx", "lz4", "lzo", "br", "zpaq", "appimage",
        "flatpak", "snap",
    ];
    let lower = path.to_lowercase();
    let Some((_, ext)) = lower.rsplit_once('.') else { return false };
    ext != "tar" && ext != "iso" && (ENTERABLE_EXTENSIONS.contains(&ext) || PACKED.contains(&ext))
}

pub fn is_archive_extension(path: &str) -> bool {
    let lower = path.to_lowercase();
    ENTERABLE_EXTENSIONS.iter().any(|ext| lower.ends_with(&format!(".{ext}")))
}

/// Ruta virtual de la RAÍZ de un comprimido — lo que se navega al "entrar"
/// haciéndole doble clic.
pub fn make_virtual_root(archive_path: &str) -> String {
    format!("{archive_path}{VIRTUAL_SEP}")
}

/// Si `path` es una ruta virtual, separa el archivo comprimido real de la
/// ruta interna (vacía = raíz del comprimido). None si es una ruta común
/// y corriente — el "!/" tiene que estar presente Y el archivo de antes
/// tiene que existir de verdad y ser un comprimido reconocido, así una
/// ruta real que por alguna casualidad tenga "!/" en el nombre (rarísimo,
/// pero mejor no confiar solo en el separador) no se confunde con esto.
pub fn parse_virtual_path(path: &str) -> Option<(String, String)> {
    let (archive, internal) = path.split_once(VIRTUAL_SEP)?;
    if !is_archive_extension(archive) || !Path::new(archive).is_file() {
        return None;
    }
    Some((archive.to_string(), internal.to_string()))
}

/// Una entrada cruda del listado de 7z — antes de decidir cuáles son
/// "hijos directos" de qué nivel (eso lo hace list_archive_dir).
struct RawEntry {
    path: String, // relativa ADENTRO del comprimido, con '/' siempre (7z normaliza así)
    is_dir: bool,
    size: u64,
    modified_ms: i64,
}

/// Corre `7z l -slt` (listado "técnico", una línea por campo — mucho más
/// fácil de parsear bien que la tabla con columnas alineadas a ojo del
/// listado normal) y devuelve TODAS las entradas del comprimido, sin
/// filtrar por nivel todavía. Formato real confirmado contra un .zip de
/// verdad: bloques separados por línea en blanco, cada uno con líneas
/// "Clave = Valor" (Path/Folder/Size/Modified/Attributes entre otras) —
/// el primer bloque (antes de la línea "----------") describe el
/// comprimido en sí, no una entrada, se descarta.
fn list_raw_entries(archive_path: &str) -> Result<Vec<RawEntry>, String> {
    let output = seven_zip()
        .args(["l", "-slt", "-p", "--", archive_path])
        .output()
        .map_err(|e| format!("No se pudo ejecutar 7z (instala 'p7zip' o '7zip'): {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("7z no pudo listar el archivo: {}", seven_zip_error(&stderr)));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let Some((_, after_marker)) = stdout.split_once("----------\n") else {
        return Ok(Vec::new()); // comprimido vacío — no hay entradas de verdad
    };

    let mut out = Vec::new();
    for block in after_marker.split("\n\n") {
        let mut path = None;
        let mut is_dir = false;
        let mut size = 0u64;
        let mut modified_ms = 0i64;
        for line in block.lines() {
            let Some((key, value)) = line.split_once(" = ") else { continue };
            match key {
                "Path" => path = Some(value.replace('\\', "/")), // por si algún comprimido viene con separador de Windows
                "Folder" => is_dir = value == "+",
                "Size" => size = value.parse().unwrap_or(0),
                "Modified" => {
                    // "2026-09-03 13:02:19.4990103" — se descarta la parte
                    // fraccionaria de segundo, no hace falta esa
                    // precisión para mostrar/ordenar por fecha. 7z reporta
                    // en hora LOCAL, no UTC — se toma tal cual como si
                    // fuera UTC (un desfasaje fijo de unas horas, no
                    // afecta el ORDEN entre archivos, que es lo que
                    // realmente importa acá) en vez de sumar el peso de
                    // resolver la zona horaria del sistema para esto.
                    if let Some(whole) = value.split('.').next() {
                        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(whole, "%Y-%m-%d %H:%M:%S") {
                            // 7z imprime la hora en la zona horaria local (no en UTC).
                            modified_ms = chrono::TimeZone::from_local_datetime(&chrono::Local, &dt).earliest().map(|d| d.timestamp_millis()).unwrap_or_else(|| dt.and_utc().timestamp_millis());
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(path) = path {
            if !path.is_empty() {
                out.push(RawEntry { path, is_dir, size, modified_ms });
            }
        }
    }
    Ok(out)
}

/// Lista los hijos DIRECTOS de `internal_path` adentro de `archive_path`
/// — mismo contrato que fs_ops::list_dir (una tanda completa, no
/// progresiva: un comprimido no suele tener tantas entradas como para
/// necesitar eso, y 7z ya entrega todo junto de una). `internal_path`
/// vacío = raíz del comprimido.
///
/// Reconstruye carpetas que 7z no haya listado como entrada propia —
/// pasa con comprimidos armados por otras herramientas que solo guardan
/// rutas de archivo completas ("a/b/c.txt") sin una entrada aparte para
/// "a" ni "a/b" — inferidas mirando qué archivos tienen MÁS segmentos de
/// ruta que el nivel actual.
pub fn list_archive_dir(archive_path: &str, internal_path: &str) -> Result<Vec<crate::fs_ops::EntryMeta>, String> {
    let raw = list_raw_entries(archive_path)?;
    let prefix = if internal_path.is_empty() { String::new() } else { format!("{}/", internal_path.trim_end_matches('/')) };

    // nombre-del-hijo-directo -> (es carpeta, tamaño, modificado) — un
    // solo paso por todas las entradas, quedándose con la mejor
    // información vista para cada nombre (una entrada explícita de
    // carpeta le gana a una inferida por profundidad).
    let mut children: std::collections::HashMap<String, (bool, u64, i64)> = std::collections::HashMap::new();
    for entry in &raw {
        let Some(rest) = entry.path.strip_prefix(&prefix) else { continue };
        if rest.is_empty() {
            continue; // es el propio internal_path listado como entrada, no un hijo
        }
        match rest.split_once('/') {
            None => {
                // hijo directo, sin nada más profundo en su ruta
                let slot = children.entry(rest.to_string()).or_insert((false, 0, 0));
                *slot = (entry.is_dir, entry.size, entry.modified_ms);
            }
            Some((child_name, _deeper)) => {
                // hay algo MÁS ADENTRO de child_name — child_name es una
                // carpeta aunque 7z nunca la haya listado como entrada
                // propia. No pisa una entrada explícita ya vista (esa
                // trae tamaño/fecha reales, esto es solo inferencia).
                children.entry(child_name.to_string()).or_insert((true, 0, 0));
            }
        }
    }

    let mut out: Vec<crate::fs_ops::EntryMeta> = children
        .into_iter()
        .map(|(name, (is_dir, size, modified_ms))| {
            let internal_full = format!("{prefix}{name}");
            let virtual_path = format!("{archive_path}{VIRTUAL_SEP}{internal_full}");
            let extension = if is_dir { None } else { Path::new(&name).extension().map(|e| e.to_string_lossy().to_lowercase()) };
            let mime = if is_dir { None } else { Some(mime_guess::from_path(&name).first_or_octet_stream().to_string()) };
            let icon_path = if is_dir {
                crate::icon_resolve::resolve("folder", 128)
            } else {
                let icon_name = crate::icon_resolve::icon_name_for_mime(mime.as_deref().unwrap_or(""));
                crate::icon_resolve::resolve(&icon_name, 128)
            };
            crate::fs_ops::EntryMeta {
                name: name.clone(),
                path: virtual_path,
                is_dir,
                is_symlink: false,
                symlink_target: None,
                size,
                modified: modified_ms,
                extension,
                mime,
                dotfile_hidden: name.starts_with('.'),
                app_hidden: false,
                note: None,
                tags: Vec::new(),
                custom_icon: None,
                icon_path,
                inner_icon_path: None,
                accessible: true,
                executable: false,
            }
        })
        .collect();
    out.sort_by_key(|e| e.name.to_lowercase());
    Ok(out)
}

/// Tamaño real de TODO lo que hay bajo `internal_path` (subcarpetas
/// incluidas) — mismo criterio que fs_ops::dir_size_recursive, para la
/// barra de estado. Prácticamente gratis acá (a diferencia de recorrer
/// un filesystem real): `7z l` ya trae TODAS las entradas de una, esto
/// solo sub-suma las que caen bajo el prefijo actual.
pub fn recursive_size(archive_path: &str, internal_path: &str) -> u64 {
    let Ok(raw) = list_raw_entries(archive_path) else { return 0 };
    let prefix = if internal_path.is_empty() { String::new() } else { format!("{}/", internal_path.trim_end_matches('/')) };
    raw.iter().filter(|e| !e.is_dir && e.path.starts_with(&prefix)).map(|e| e.size).sum()
}

/// Extrae entradas puntuales (archivos O carpetas enteras) de un
/// comprimido hacia una carpeta REAL — pedido real: "poder copiar/
/// pegar... directamente". `internal_paths` son rutas relativas ADENTRO
/// del comprimido (sin el prefijo "archivo.zip!/", eso ya se separó
/// antes de llamar acá). `7z x` con una lista de rutas de destino
/// puntuales extrae SOLO esas, preservando su estructura de carpetas
/// relativa — no hace falta extraer el comprimido entero para copiar
/// dos archivos de adentro.
/// Una ruta interna de comprimido es segura si es relativa y no sube con `..`:
/// 7z ya las neutraliza al extraer, pero acá además se cierra la puerta a
/// que una entrada rara haga leer/abrir un archivo FUERA de la carpeta de destino.
fn is_safe_internal_path(p: &str) -> bool {
    let p = p.replace('\\', "/");
    !p.starts_with('/') && !p.split('/').any(|c| c == "..")
}

pub fn extract_entries(archive_path: &str, internal_paths: &[String], dest_dir: &str) -> Result<(), String> {
    if internal_paths.is_empty() {
        return Ok(());
    }
    if let Some(bad) = internal_paths.iter().find(|p| !is_safe_internal_path(p)) {
        return Err(format!("El comprimido trae una ruta sospechosa ('{bad}'): no se extrae."));
    }
    std::fs::create_dir_all(dest_dir).map_err(|e| format!("No se pudo crear la carpeta de destino: {e}"))?;
    for batch in batches(internal_paths) {
        let output = seven_zip()
            .arg("x")
            .arg("-spd")
            .arg("-p")
            .arg("-y")
            .arg(format!("-o{dest_dir}"))
            .arg("--")
            .arg(archive_path)
            .args(batch)
            .output()
            .map_err(|e| format!("No se pudo ejecutar 7z (instala 'p7zip' o '7zip'): {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("7z no pudo extraer: {}", seven_zip_error(&stderr)));
        }
    }
    Ok(())
}

/// Igual que `extract_entries`, pero para sacar cosas a una carpeta de verdad del usuario: lo que ya
/// exista con el mismo nombre NO se pisa (el archivo que llega se guarda como «nombre 1.ext»), y si
/// algo falla no queda nada a medias. `extract_entries` por sí sola contesta «sí» a todo y reemplazaría.
pub fn extract_entries_keeping_existing(archive_path: &str, internal_paths: &[String], dest_dir: &str) -> Result<(), String> {
    if internal_paths.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(dest_dir).map_err(|e| format!("No se pudo crear la carpeta de destino: {e}"))?;
    let stage = Path::new(dest_dir).join(format!(".waypoint-extraer-{}-{:x}", std::process::id(), md5::compute(format!("{:?}", std::time::SystemTime::now()))));
    let result = extract_entries(archive_path, internal_paths, &stage.to_string_lossy()).and_then(|()| {
        // Llega lo elegido, no las carpetas que lo contenían adentro del comprimido.
        for internal in internal_paths {
            let src = stage.join(internal.trim_end_matches('/'));
            let Some(name) = src.file_name() else { continue };
            // Si no está es que ya salió junto con una carpeta elegida que lo contiene.
            if std::fs::symlink_metadata(&src).is_ok() {
                place_without_overwriting(&src, Path::new(dest_dir), &name.to_string_lossy()).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    });
    let _ = std::fs::remove_dir_all(&stage);
    result
}

/// Pone `src` dentro de `to` sin pisar nada: las carpetas que ya existen se mezclan y los archivos
/// que chocan se renombran.
fn place_without_overwriting(src: &Path, to: &Path, name: &str) -> std::io::Result<()> {
    let is_dir = std::fs::symlink_metadata(src)?.is_dir();
    let existing = to.join(name);
    if is_dir && std::fs::symlink_metadata(&existing).map(|m| m.is_dir()).unwrap_or(false) {
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            place_without_overwriting(&entry.path(), &existing, &entry.file_name().to_string_lossy())?;
        }
        return Ok(());
    }
    loop {
        match crate::fs_ops::rename_noreplace(src, &crate::fs_ops::unique_dest(to, name, is_dir)) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            done => return done,
        }
    }
}

/// Extrae UN solo archivo (nunca una carpeta) a una carpeta temporal
/// propia, para "Abrir" algo que está adentro de un comprimido sin tener
/// que extraer todo — pedido real, mismo espíritu que "sin estar abriendo
/// ventanas extras de otras apps": doble clic en un archivo de adentro de
/// un .zip tiene que poder abrirlo con su app de siempre, como si fuera
/// un archivo común. La carpeta temporal es única por comprimido (mismo
/// hash MD5 de siempre) para no ir dejando basura sin límite en /tmp con
/// cada clic.
pub fn extract_single_to_temp(archive_path: &str, internal_path: &str) -> Result<String, String> {
    let hash = format!("{:x}", md5::compute(archive_path.as_bytes()));
    let dest_dir = std::env::temp_dir().join("waypoint-archive-preview").join(hash);
    // La copia anterior es de solo lectura: se quita para volver a sacarla.
    if is_safe_internal_path(internal_path) {
        let _ = std::fs::remove_file(dest_dir.join(internal_path));
    }
    extract_entries(archive_path, &[internal_path.to_string()], &dest_dir.to_string_lossy())?;
    let extracted = dest_dir.join(internal_path);
    // Un enlace simbólico nunca se abre (podría apuntar a cualquier archivo del equipo).
    let is_link = std::fs::symlink_metadata(&extracted).map(|m| m.file_type().is_symlink()).unwrap_or(false);
    if extracted.is_file() && !is_link {
        // Es una copia suelta: de solo lectura, para que el programa que la abra no deje creer que
        // los cambios se guardan dentro del comprimido.
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&extracted, std::fs::Permissions::from_mode(0o400));
        Ok(extracted.to_string_lossy().to_string())
    } else {
        Err("7z no dejó el archivo esperado en el destino".to_string())
    }
}

// ---------- escribir ADENTRO de un comprimido — pedido real: "poder
// cortar/pegar directamente, sin estar abriendo ventanas extras de otras
// apps". A diferencia de leer (extraer/listar, que nunca toca el archivo
// original), esto reescribe el .zip/.7z de verdad — por eso se restringe
// a formatos donde `7z` sabe agregar/borrar/renombrar entradas de forma
// confiable (zip/7z/tar), no a CUALQUIER cosa que 7z sepa LISTAR (rar es
// de solo lectura para 7z — el formato es propietario y ni siquiera la
// herramienta oficial "rar" lo reescribe sin licencia; iso/cab son
// imágenes de disco, no pensadas para reescritura incremental).

const WRITABLE_EXTENSIONS: &[&str] = &["zip", "7z", "tar"];

/// Si el comprimido en `archive_path` soporta agregar/borrar/renombrar
/// entradas de forma confiable — ver WRITABLE_EXTENSIONS. Los llamadores
/// (Pegar/Eliminar/Renombrar hacia ADENTRO de un comprimido) tienen que
/// chequear esto ANTES de intentar la operación, para poder avisar con un
/// mensaje claro en vez de que falle a mitad de camino con un error de 7z
/// que no dice nada útil.
pub fn supports_write(archive_path: &str) -> bool {
    let lower = archive_path.to_lowercase();
    WRITABLE_EXTENSIONS.iter().any(|ext| lower.ends_with(&format!(".{ext}")))
}

/// Agrega archivos/carpetas REALES (del filesystem de verdad) adentro de
/// un comprimido, en la ruta interna `internal_dest_dir` (vacía = raíz).
/// `sources` son rutas ABSOLUTAS reales — nunca rutas virtuales (mover
/// algo de un comprimido a otro es un caso aparte, no soportado por
/// ahora).
///
/// `7z a` guarda cada entrada con la ruta RELATIVA al directorio desde
/// donde se lo corre — no hay una bandera directa para decir "esto va en
/// tal carpeta interna". El truco: armar una carpeta temporal que
/// REPLIQUE la estructura interna deseada (symlinks a los archivos reales,
/// no copias — mismo contenido, sin duplicar espacio en disco ni esperar
/// a que se copien archivos grandes) y correr 7z con el CWD puesto ahí, así
/// las rutas relativas que ve 7z YA son las que hacen falta adentro del
/// comprimido.
/// Dos cambios a la vez sobre el mismo comprimido (dos ventanas) perdían uno.
static ARCHIVE_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn write_lock() -> std::sync::MutexGuard<'static, ()> {
    ARCHIVE_WRITE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Nombres que ya hay directamente dentro de la carpeta `dir` del comprimido.
fn child_names(entries: &[RawEntry], dir: &str) -> std::collections::HashSet<String> {
    let dir = dir.trim_end_matches('/');
    let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
    entries.iter().filter_map(|e| e.path.strip_prefix(&prefix)).filter_map(|rest| rest.split('/').next()).map(str::to_string).collect()
}

pub fn add_entries(archive_path: &str, sources: &[String], internal_dest_dir: &str) -> Result<(), String> {
    if sources.is_empty() {
        return Ok(());
    }
    if !supports_write(archive_path) {
        return Err("Este tipo de comprimido no soporta agregar archivos (solo .zip/.7z/.tar), prueba extraer, editar afuera y volver a comprimir.".to_string());
    }
    if !internal_dest_dir.is_empty() && !is_safe_internal_path(internal_dest_dir) {
        return Err(format!("El comprimido trae una ruta sospechosa ('{internal_dest_dir}'): no se escribe ahí."));
    }
    if let Ok(real) = std::fs::canonicalize(archive_path) {
        if sources.iter().any(|s| std::fs::canonicalize(s).is_ok_and(|s| real.starts_with(&s))) {
            return Err("No se puede meter un comprimido dentro de sí mismo".to_string());
        }
    }
    let _lock = write_lock();
    let present = child_names(&list_raw_entries(archive_path)?, internal_dest_dir);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let staging = std::env::temp_dir().join("waypoint-archive-write").join(format!("{:x}", md5::compute(format!("{archive_path}{internal_dest_dir}{}{stamp}", std::process::id()))));
    let dest_dir = if internal_dest_dir.is_empty() { staging.clone() } else { staging.join(internal_dest_dir) };
    std::fs::create_dir_all(&dest_dir).map_err(|e| format!("No se pudo armar la carpeta temporal: {e}"))?;

    let mut rel_paths = Vec::new();
    for src in sources {
        let src_path = Path::new(src);
        let Some(name) = src_path.file_name() else { continue };
        // BUG REAL: dos orígenes con el MISMO file_name (pegar una selección
        // que venía de carpetas distintas) chocaban en el symlink con EEXIST
        // y abortaban TODO el pegado. El segundo (y siguientes) se agregan
        // con nombre único, mismo criterio "1, 2, 3..." que unique_dest.
        // Tampoco se pisa lo que el comprimido ya tenía con ese nombre.
        let mut final_name = name.to_string_lossy().to_string();
        let mut link = dest_dir.join(&final_name);
        if present.contains(&final_name) || link.symlink_metadata().is_ok() {
            let (stem, ext) = crate::fs_ops::split_name(&name.to_string_lossy(), src_path.is_dir());
            let mut i = 1;
            loop {
                i += 1;
                final_name = match &ext {
                    Some(e) => format!("{stem} {i}.{e}"),
                    None => format!("{stem} {i}"),
                };
                link = dest_dir.join(&final_name);
                if !present.contains(&final_name) && link.symlink_metadata().is_err() {
                    break;
                }
            }
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(src_path, &link).map_err(|e| format!("No se pudo preparar '{}': {e}", src_path.display()))?;
        let rel = if internal_dest_dir.is_empty() {
            final_name
        } else {
            format!("{}/{}", internal_dest_dir.trim_end_matches('/'), final_name)
        };
        rel_paths.push(rel);
    }

    // Ruta ABSOLUTA del comprimido — el CWD para correr 7z va a ser
    // `staging`, así que la ruta al .zip/.7z tiene que seguir siendo
    // válida desde ahí (una relativa se rompería).
    let abs_archive = std::fs::canonicalize(archive_path).map_err(|e| format!("No se pudo resolver la ruta del comprimido: {e}"))?;

    let parts = batches(&rel_paths);
    let result = edit_archive(&abs_archive, parts.len(), |target| {
        for batch in &parts {
            // Sin -l (esa versión de 7z ni la reconoce): sigue los symlinks de `staging` por su
            // cuenta y guarda el contenido REAL adentro del comprimido, no un puntero roto.
            let output = seven_zip()
                .arg("a")
                .arg("-spd")
                .arg("--")
                .arg(target)
                .args(*batch)
                .current_dir(&staging)
                .output()
                .map_err(|e| format!("No se pudo ejecutar 7z (instala 'p7zip' o '7zip'): {e}"))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(format!("7z no pudo agregar al comprimido: {}", seven_zip_error(&stderr)));
            }
        }
        Ok(())
    });
    let _ = std::fs::remove_dir_all(&staging);
    result
}

/// Borra entradas (archivos o carpetas enteras) de ADENTRO de un
/// comprimido — `internal_paths` son rutas relativas adentro (sin el
/// prefijo "archivo.zip!/").
pub fn delete_entries(archive_path: &str, internal_paths: &[String]) -> Result<(), String> {
    if internal_paths.is_empty() {
        return Ok(());
    }
    if !supports_write(archive_path) {
        return Err("Este tipo de comprimido no soporta borrar archivos de adentro (solo .zip/.7z/.tar).".to_string());
    }
    let _lock = write_lock();
    // Cada entrada exacta, sin `-r`: con él, borrar «a.txt» se llevaba los «a.txt» de TODAS las
    // carpetas. De una carpeta se nombra además todo lo que tiene adentro.
    let entries = list_raw_entries(archive_path)?;
    let mut names: Vec<&str> = Vec::new();
    for internal in internal_paths {
        let internal = internal.trim_end_matches('/');
        let prefix = format!("{internal}/");
        names.extend(entries.iter().map(|e| e.path.as_str()).filter(|p| *p == internal || p.starts_with(&prefix)));
    }
    if names.is_empty() {
        return Ok(());
    }
    let parts = batches(&names);
    edit_archive(Path::new(archive_path), parts.len(), |target| {
        for batch in &parts {
            let output = seven_zip()
                .arg("d")
                .arg("-spd")
                .arg("-r-")
                .arg("--")
                .arg(target)
                .args(*batch)
                .output()
                .map_err(|e| format!("No se pudo ejecutar 7z (instala 'p7zip' o '7zip'): {e}"))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(format!("7z no pudo borrar del comprimido: {}", stderr.trim()));
            }
        }
        Ok(())
    })
}

/// Renombra (o mueve, es la misma operación) una entrada adentro de un
/// comprimido — `7z rn archivo vieja nueva`, un solo par de rutas
/// relativas adentro del comprimido.
pub fn rename_entry(archive_path: &str, old_internal: &str, new_internal: &str) -> Result<(), String> {
    if !supports_write(archive_path) {
        return Err("Este tipo de comprimido no soporta renombrar adentro (solo .zip/.7z/.tar).".to_string());
    }
    let _lock = write_lock();
    if old_internal == new_internal {
        return Ok(());
    }
    // Dos entradas con el mismo nombre: al extraer, una pisa a la otra.
    let prefix = format!("{new_internal}/");
    if list_raw_entries(archive_path)?.iter().any(|e| e.path == new_internal || e.path.starts_with(&prefix)) {
        let name = new_internal.rsplit('/').next().unwrap_or(new_internal);
        return Err(format!("Ya existe '{name}' en esta carpeta"));
    }
    let output = seven_zip()
        .arg("rn")
        .arg("-spd")
        .arg("--")
        .arg(archive_path)
        .arg(old_internal)
        .arg(new_internal)
        .output()
        .map_err(|e| format!("No se pudo ejecutar 7z (instala 'p7zip' o '7zip'): {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("7z no pudo renombrar adentro del comprimido: {}", stderr.trim()));
    }
    Ok(())
}

/// "Mover" de verdad — cubre las CUATRO combinaciones real/virtual entre
/// origen y destino, para que cortar/pegar (menú Y arrastrar-soltar) se
/// comporte igual sea cual sea el lado que esté adentro de un comprimido:
/// - real → real: `fs_ops::move_paths` de siempre.
/// - real → adentro de un comprimido: `add_entries` y, si sale bien, el
///   original real se borra (a la papelera — mismo criterio "red de
///   seguridad" que Eliminar, ver `fs_ops::delete_to_trash`).
/// - adentro de un comprimido → real: `extract_entries` (copiar hacia
///   afuera) y, si el comprimido de origen soporta escritura, borra las
///   entradas de ahí para que sea un MOVER de verdad y no una copia
///   disfrazada.
/// - adentro de un comprimido → adentro de OTRO (o el mismo) comprimido:
///   extrae a una carpeta temporal, agrega al destino, y recién si eso
///   salió bien borra del origen — nunca antes, así una falla a mitad de
///   camino no pierde nada.
pub fn move_paths_smart(paths: Vec<String>, dest: String) -> Result<(), String> {
    let dest_virtual = parse_virtual_path(&dest);
    // BUG REAL que reemplaza esto: el tipo de TODA la selección se decidía
    // con paths.first() — una selección MIXTA (archivos reales + entradas de
    // adentro de un comprimido, por ejemplo pegar sobre un comprimido con una
    // selección que arrastraba ambas cosas) tomaba la rama según el PRIMERO y
    // los del otro tipo se CAÍAN en silencio (filter_map los descartaba sin
    // error). Se particiona y se procesan ambos grupos.
    let mut virtuals: Vec<String> = Vec::new();
    let mut reals: Vec<String> = Vec::new();
    for p in &paths {
        if parse_virtual_path(p).is_some() {
            virtuals.push(p.clone());
        } else {
            reals.push(p.clone());
        }
    }
    let mut result = Ok(());
    if !virtuals.is_empty() {
        result = move_virtuals(virtuals, dest.clone(), dest_virtual.as_ref().map(|(a, i)| (a.clone(), i.clone())));
    }
    if result.is_ok() && !reals.is_empty() {
        match &dest_virtual {
            // Reales → adentro de un comprimido: agregar y borrar el original
            // a la papelera (mismo criterio "red de seguridad" que Eliminar).
            Some((dest_archive, dest_internal)) => {
                result = add_entries(dest_archive, &reals, dest_internal)
                    .and_then(|()| crate::fs_ops::delete_to_trash(reals));
            }
            None => {
                result = crate::fs_ops::move_paths(reals, dest, crate::fs_ops::ConflictMode::AutoRename).map(|_pairs| ());
            }
        }
    }
    result
}

/// Copia o mueve entradas de un comprimido a una carpeta de otro (o del mismo).
pub fn transfer_between_archives(src_archive: &str, internals: &[String], dest_archive: &str, dest_internal: &str, remove_source: bool) -> Result<(), String> {
    if internals.is_empty() {
        return Ok(());
    }
    let same_archive = std::fs::canonicalize(src_archive).ok() == std::fs::canonicalize(dest_archive).ok();
    let dest_internal = dest_internal.trim_matches('/');
    let mut internals: Vec<String> = internals.iter().map(|i| i.trim_end_matches('/').to_string()).collect();
    if same_archive {
        if internals.iter().any(|i| dest_internal == i || dest_internal.starts_with(&format!("{i}/"))) {
            return Err("Una carpeta no se puede copiar ni mover dentro de sí misma".to_string());
        }
        // Moverlo a donde ya está es no hacer nada (antes se agregaba encima y después se borraba).
        if remove_source {
            internals.retain(|i| i.rsplit_once('/').map_or("", |(parent, _)| parent) != dest_internal);
            if internals.is_empty() {
                return Ok(());
            }
        }
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let tmp = std::env::temp_dir().join("waypoint-archive-move").join(format!("{:x}", md5::compute(format!("{src_archive}{dest_archive}{stamp}{}", std::process::id()))));
    let result = extract_entries(src_archive, &internals, &tmp.to_string_lossy()).and_then(|()| {
        // La extracción conserva la ruta completa; `add_entries` toma solo el nombre propio.
        let sources: Vec<String> = internals.iter().map(|i| tmp.join(i).to_string_lossy().to_string()).collect();
        add_entries(dest_archive, &sources, dest_internal)
    });
    let _ = std::fs::remove_dir_all(&tmp);
    result?;
    if remove_source {
        delete_entries(src_archive, &internals).map_err(|e| format!("Se copió al destino, pero no se pudo borrar del comprimido de origen: {e}"))?;
    }
    Ok(())
}

/// La mitad "adentro de un comprimido" de move_paths_smart — ver el
/// comentario grande ahí.
fn move_virtuals(paths: Vec<String>, dest: String, dest_virtual: Option<(String, String)>) -> Result<(), String> {
    let Some((src_archive, _)) = paths.first().and_then(|p| parse_virtual_path(p)) else { return Ok(()) };
    let internals: Vec<String> = paths.iter().filter_map(|p| parse_virtual_path(p)).map(|(_, i)| i).collect();
    match dest_virtual {
        Some((dest_archive, dest_internal)) => transfer_between_archives(&src_archive, &internals, &dest_archive, &dest_internal, true),
        None => {
            extract_entries_keeping_existing(&src_archive, &internals, &dest)?;
            if supports_write(&src_archive) {
                delete_entries(&src_archive, &internals)?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_tandas_no_pierden_ni_repiten_nombres() {
        let names: Vec<String> = (0..30_000).map(|i| format!("{i:040}")).collect();
        let parts = batches(&names);
        assert!(parts.len() > 1);
        assert!(parts.iter().all(|p| p.iter().map(|n| n.len() + 16).sum::<usize>() <= ARG_BUDGET));
        assert_eq!(parts.concat(), names);
    }

    #[test]
    fn un_cambio_en_varias_tandas_que_falla_no_toca_el_comprimido() {
        let dir = std::env::temp_dir().join(format!("waypoint-prueba-tandas-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let zip = dir.join("a.zip");
        std::fs::write(&zip, "original").unwrap();
        let failed = edit_archive(&zip, 2, |copy| {
            std::fs::write(copy, "a medias").unwrap();
            Err("se llenó el disco".to_string())
        });
        assert!(failed.is_err());
        assert_eq!(std::fs::read_to_string(&zip).unwrap(), "original");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        edit_archive(&zip, 2, |copy| std::fs::write(copy, "cambiado").map_err(|e| e.to_string())).unwrap();
        assert_eq!(std::fs::read_to_string(&zip).unwrap(), "cambiado");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rutas_internas_seguras() {
        assert!(is_safe_internal_path("a/b/c.txt"));
        assert!(is_safe_internal_path("a..b/c"));
        assert!(!is_safe_internal_path("../x"));
        assert!(!is_safe_internal_path("a/../../x"));
        assert!(!is_safe_internal_path("/etc/passwd"));
        assert!(!is_safe_internal_path("a\\..\\b"));
    }

    #[test]
    fn strips_double_extension() {
        assert_eq!(archive_base_name(Path::new("proyecto.tar.gz")), "proyecto");
        assert_eq!(archive_base_name(Path::new("proyecto.tar.bz2")), "proyecto");
        assert_eq!(archive_base_name(Path::new("proyecto.tar.xz")), "proyecto");
    }

    #[test]
    fn strips_single_extension() {
        assert_eq!(archive_base_name(Path::new("proyecto.zip")), "proyecto");
        assert_eq!(archive_base_name(Path::new("proyecto.7z")), "proyecto");
    }

    #[test]
    fn keeps_name_without_extension() {
        assert_eq!(archive_base_name(Path::new("proyecto")), "proyecto");
    }

    #[test]
    fn does_not_confuse_name_containing_tar_with_double_extension() {
        // "notar.gz" no termina en ".tar.gz" — no debería pelarle el ".gz"
        // como si fuera la extensión doble.
        assert_eq!(archive_base_name(Path::new("notar.gz")), "notar");
    }
}

#[cfg(test)]
mod compress_tests {
    use super::*;

    #[test]
    fn comprime_en_cada_formato() {
        let dir = std::env::temp_dir().join(format!("wp-compress-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("carpeta")).unwrap();
        std::fs::write(dir.join("carpeta/a.txt"), "hola ".repeat(1000)).unwrap();
        std::fs::write(dir.join("b.txt"), "chao").unwrap();
        let paths = vec![dir.join("carpeta").to_string_lossy().to_string(), dir.join("b.txt").to_string_lossy().to_string()];
        for fmt in CompressFormat::ALL {
            let dest = dir.join(format!("salida.{}", fmt.extension()));
            let opts = CompressOptions { format: fmt, level: 5, password: fmt.supports_password().then(|| "clave".to_string()) };
            compress_paths_with(&paths, &dest.to_string_lossy(), &opts, None).unwrap_or_else(|e| panic!("{fmt:?}: {e}"));
            assert!(std::fs::metadata(&dest).map(|m| m.len() > 20).unwrap_or(false), "{fmt:?} vacío");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod keep_existing_tests {
    use super::*;

    #[test]
    fn sacar_de_un_comprimido_no_pisa_lo_que_ya_hay() {
        let dir = std::env::temp_dir().join(format!("wp-keep-existing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("origen")).unwrap();
        std::fs::create_dir_all(dir.join("destino")).unwrap();
        std::fs::write(dir.join("origen/nota.txt"), "del comprimido").unwrap();
        let zip = dir.join("paquete.zip");
        compress_paths_with(&[dir.join("origen/nota.txt").to_string_lossy().to_string()], &zip.to_string_lossy(), &CompressOptions { format: CompressFormat::Zip, level: 5, password: None }, None).unwrap();
        // Lo que ya estaba en la carpeta de destino con el mismo nombre.
        std::fs::write(dir.join("destino/nota.txt"), "mio, no se toca").unwrap();
        extract_entries_keeping_existing(&zip.to_string_lossy(), &["nota.txt".to_string()], &dir.join("destino").to_string_lossy()).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("destino/nota.txt")).unwrap(), "mio, no se toca");
        assert_eq!(std::fs::read_to_string(dir.join("destino/nota 1.txt")).unwrap(), "del comprimido");
        // No queda la carpeta de trabajo escondida.
        assert!(std::fs::read_dir(dir.join("destino")).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with(".waypoint-extraer")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
