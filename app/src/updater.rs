// Actualizaciones desde el repositorio público de releases en GitHub.
//
// Modelo: el código fuente vive en un repo privado; cada build que se quiere
// distribuir se publica (release.sh) como una release del repo PÚBLICO
// `DEPLOY_REPO` con la etiqueta `vX.Y.Z` (la versión de app/Cargo.toml) y un
// `.tar.gz` con el binario. La app compara su versión con la de la última
// release y, si hay una más nueva, la baja y reemplaza su binario.
// Compatibilidad: las instalaciones anteriores a v0.2.0 comparaban un número
// de build (`build-<número>`, segundos Unix de la compilación, app/build.rs).
// La release puente (`./release.sh --puente`) conserva esa etiqueta para que
// ellas todavía la reconozcan; esta versión entiende los dos tipos de etiqueta.
//
// Sin dependencias nuevas: usa `curl` y `tar` del sistema (siempre presentes
// en una instalación normal de Linux) y serde_json, que el core ya trae.
use std::path::PathBuf;
use std::process::Command;

use relm4::gtk;

use crate::i18n::{tr, tr_dyn, trf};

/// Repo público con las releases (owner/nombre). Cambiar acá si se mueve. (Se llamaba
/// `explorador-releases`: GitHub redirige el nombre viejo.)
pub const DEPLOY_REPO: &str = "Amariless/Waypoint-Explorer";
const ASSET_NAME: &str = "waypoint-explorer-linux-x86_64.tar.gz";
/// Sumas SHA-256 de los archivos de la release (las genera release.sh).
const SUMS_NAME: &str = "SHA256SUMS";
/// Archivo de la release que corresponde a un AppImage.
const APPIMAGE_ASSET: &str = "Waypoint-Explorer-x86_64.AppImage";

/// Ruta del AppImage que está corriendo (el archivo `.AppImage`, no su carpeta montada).
fn appimage_path() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file())
}

/// Qué archivo de la release hay que bajar para esta copia.
fn asset_name() -> &'static str {
    if appimage_path().is_some() { APPIMAGE_ASSET } else { ASSET_NAME }
}

/// Clave pública de las actualizaciones, tal como la guarda Tauri (`waypoint-updater.key.pub`: el
/// texto minisign en base64), en `app/updater.pub`. Una actualización sin firma válida no se instala;
/// solo si el archivo estuviera vacío (compilación de prueba, `WAYPOINT_ALLOW_UNSIGNED`) se comprueba
/// nada más la suma SHA-256. Las compilaciones de release se niegan a salir con la clave vacía (`build.rs`).
const PUBLIC_KEY: &str = include_str!("../updater.pub");

/// Versión de esta copia (la de app/Cargo.toml).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Segundos Unix de la compilación: solo sirve para fechar la copia y para comparar contra una
/// etiqueta vieja `build-<número>`.
pub fn current_build() -> u64 {
    env!("WAYPOINT_BUILD_NUMBER").parse().unwrap_or(0)
}

/// `v0.2.1`, `0.2.1` o `0.2.1-beta` -> (0, 2, 1). Las partes que falten valen 0.
fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let core = text.trim().trim_start_matches('v').split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().map_or(Some(0), |p| p.parse().ok())?;
    let patch = parts.next().map_or(Some(0), |p| p.parse().ok())?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// ¿La etiqueta de la release es más nueva que esta copia?
fn is_newer(tag: &str) -> Result<bool, String> {
    if let Some(n) = tag.strip_prefix("build-") {
        let n: u64 = n.parse().map_err(|_| format!("Etiqueta de release no reconocida: {tag}"))?;
        return Ok(n > current_build());
    }
    let theirs = parse_version(tag).ok_or_else(|| format!("Etiqueta de release no reconocida: {tag}"))?;
    let mine = parse_version(VERSION).unwrap_or((0, 0, 0));
    Ok(theirs > mine)
}

/// Cómo se nombra una etiqueta en pantalla: `v0.2.1` tal cual, `build-123` como «build 123».
pub fn tag_label(tag: &str) -> String {
    match tag.strip_prefix("build-") {
        Some(n) => format!("build {n}"),
        None => format!("v{}", tag.trim_start_matches('v')),
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ReleaseInfo {
    pub tag: String,
    /// Página de la release en GitHub (para quien no puede actualizarse desde la app).
    pub page_url: String,
    /// Suma SHA-256 que GitHub calculó del paquete al subirlo (campo `digest` de la API).
    pub api_sha256: Option<String>,
    /// Archivo `SHA256SUMS` publicado por `release.sh` junto al paquete.
    pub sums_url: Option<String>,
    /// Firma minisign (base64) del paquete: `<paquete>.sig` en la release.
    pub sig_url: Option<String>,
    pub notes: String,
    pub asset_url: String,
}

const OFFLINE: &str = "No se pudo conectar con GitHub (¿sin internet?).";
const NO_RELEASE: &str = "Todavía no hay ninguna versión publicada.";
const RATE_LIMITED: &str = "GitHub no admite más consultas desde tu conexión por ahora. Inténtalo de nuevo más tarde.";

/// Separa la salida de `curl -i`: código y cabeceras de la última respuesta (antes pueden venir las de
/// un proxy o de una redirección) y el cuerpo.
fn split_response(mut raw: &[u8]) -> (u16, String, &[u8]) {
    let (mut status, mut headers) = (0, String::new());
    while raw.starts_with(b"HTTP/") {
        let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") else { break };
        headers = String::from_utf8_lossy(&raw[..end]).into_owned();
        status = headers.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
        raw = &raw[end + 4..];
    }
    (status, headers, raw)
}

fn header<'a>(headers: &'a str, name: &str) -> Option<&'a str> {
    headers.lines().filter_map(|l| l.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim())
}

/// Hora local `HH:MM`, redondeada hacia arriba: a esa hora el límite ya pasó.
fn clock_time(epoch: u64) -> Option<String> {
    let at = gtk::glib::DateTime::from_unix_local(epoch.div_ceil(60) as i64 * 60).ok()?;
    Some(at.format("%H:%M").ok()?.to_string())
}

/// Qué decir cuando GitHub contesta algo que no es la release. 403 y 429 son también el límite de
/// consultas sin sesión (60 por hora por dirección de internet).
fn api_error(status: u16, headers: &str, body: &[u8], now: u64) -> String {
    let used_up = header(headers, "x-ratelimit-remaining") == Some("0");
    let retry_after = header(headers, "retry-after").and_then(|v| v.parse::<u64>().ok());
    let limited = status == 429
        || (status == 403 && (used_up || retry_after.is_some() || String::from_utf8_lossy(body).to_lowercase().contains("rate limit")));
    if limited {
        // `Retry-After` es la espera pedida; si no viene, la hora en que se renueva el cupo agotado.
        let until = retry_after
            .map(|wait| now.saturating_add(wait))
            .or_else(|| header(headers, "x-ratelimit-reset").filter(|_| used_up).and_then(|v| v.parse().ok()))
            .filter(|&t| t > now && t - now <= 24 * 60 * 60);
        return match until.and_then(clock_time) {
            Some(time) => format!("GitHub no admite más consultas desde tu conexión por ahora. Inténtalo de nuevo a partir de las {time}."),
            None => RATE_LIMITED.to_string(),
        };
    }
    if status == 404 {
        return NO_RELEASE.to_string();
    }
    format!("GitHub respondió con un error ({status}). Inténtalo de nuevo más tarde.")
}

/// `Ok(None)` = ya está al día. Bloqueante: llamar desde un hilo.
pub fn check_latest() -> Result<Option<ReleaseInfo>, String> {
    check_latest_at(&format!("https://api.github.com/repos/{DEPLOY_REPO}/releases/latest"))
}

fn check_latest_at(url: &str) -> Result<Option<ReleaseInfo>, String> {
    // Sin `-f`: hace falta leer el código y las cabeceras de las respuestas de error.
    let out = Command::new("curl")
        .args(["-sSLi", "--max-time", "15", "-H", "Accept: application/vnd.github+json", url])
        .output()
        .map_err(|e| format!("No se pudo ejecutar curl: {e}"))?;
    if !out.status.success() {
        return Err(OFFLINE.to_string());
    }
    let (status, headers, body) = split_response(&out.stdout);
    if status != 200 {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        return Err(api_error(status, &headers, body, now));
    }
    let json: serde_json::Value = serde_json::from_slice(body).map_err(|e| format!("Respuesta inesperada de GitHub: {e}"))?;
    let tag = json.get("tag_name").and_then(|t| t.as_str()).ok_or("La release no tiene etiqueta")?.to_string();
    if !is_newer(&tag)? {
        return Ok(None);
    }
    let asset_url = json
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|assets| assets.iter().find(|a| a.get("name").and_then(|n| n.as_str()) == Some(asset_name())))
        .and_then(|a| a.get("browser_download_url"))
        .and_then(|u| u.as_str())
        .ok_or("La release no trae el archivo para Linux")?
        .to_string();
    let notes = json.get("body").and_then(|b| b.as_str()).unwrap_or("").to_string();
    let assets = json.get("assets").and_then(|a| a.as_array());
    let named = |name: &str| assets.and_then(|list| list.iter().find(|a| a.get("name").and_then(|n| n.as_str()) == Some(name)));
    let api_sha256 = named(asset_name())
        .and_then(|a| a.get("digest"))
        .and_then(|d| d.as_str())
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(|h| h.to_ascii_lowercase());
    let sig_url = named(&format!("{}.sig", asset_name())).and_then(|a| a.get("browser_download_url")).and_then(|u| u.as_str()).map(String::from);
    let sums_url = named(SUMS_NAME).and_then(|a| a.get("browser_download_url")).and_then(|u| u.as_str()).map(String::from);
    let page_url = json.get("html_url").and_then(|u| u.as_str()).map(String::from).unwrap_or_else(|| format!("https://github.com/{DEPLOY_REPO}/releases"));
    Ok(Some(ReleaseInfo { tag, page_url, api_sha256, sums_url, sig_url, notes, asset_url }))
}

/// Por qué esta copia no puede reemplazarse a sí misma (paquete del sistema, Flatpak, AppImage,
/// carpeta sin permiso de escritura). `None` = puede actualizarse desde la app.
pub fn self_update_blocker() -> Option<String> {
    static CACHE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    CACHE.get_or_init(compute_blocker).clone()
}

fn compute_blocker() -> Option<String> {
    if let Some(image) = appimage_path() {
        // Un AppImage se reemplaza a sí mismo (el archivo, no su carpeta montada) si se puede escribir ahí.
        let dir = image.parent()?;
        let probe = dir.join(format!(".waypoint-explorer.prueba-{}", std::process::id()));
        return match std::fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
            Ok(_) => {
                let _ = std::fs::remove_file(&probe);
                None
            }
            Err(_) => Some("No hay permiso para escribir en la carpeta donde está este AppImage.".to_string()),
        };
    }
    if std::env::var_os("APPDIR").is_some() {
        return Some("Esta copia es un AppImage abierto sin su archivo: para actualizar descarga el AppImage nuevo.".to_string());
    }
    if std::env::var_os("FLATPAK_ID").is_some() || std::path::Path::new("/.flatpak-info").exists() {
        return Some("Esta copia está instalada con Flatpak: se actualiza con Flatpak.".to_string());
    }
    if std::env::var_os("SNAP").is_some() {
        return Some("Esta copia está instalada con Snap: se actualiza con Snap.".to_string());
    }
    let exe = installed_binary().ok()?;
    if ["/usr/bin", "/usr/lib", "/opt", "/nix/store", "/app"].iter().any(|p| exe.starts_with(p)) {
        return Some("Esta copia la instaló el sistema: se actualiza con el gestor de paquetes.".to_string());
    }
    let dir = exe.parent()?;
    let probe = dir.join(format!(".waypoint-explorer.prueba-{}", std::process::id()));
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            None
        }
        Err(_) => Some("No hay permiso para escribir en la carpeta donde está instalada esta copia.".to_string()),
    }
}

/// El archivo del programa que está corriendo. Si ya lo reemplazaron en disco mientras seguía
/// abierto, Linux le agrega " (deleted)" a la ruta: se quita para escribir donde corresponde.
fn installed_binary() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(match exe.to_str().and_then(|s| s.strip_suffix(" (deleted)")) {
        Some(real) => PathBuf::from(real),
        None => exe,
    })
}

/// Carpeta propia del usuario para la descarga (no /tmp, que comparten todos).
fn cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
        .join("waypoint-explorer")
}

/// `waypoint-explorer --update`: busca, instala y cuenta lo que hizo. Devuelve el código de salida.
pub fn run_cli() -> i32 {
    if let Some(reason) = self_update_blocker() {
        eprintln!("{}", tr_dyn(&reason));
        return 1;
    }
    println!("{}", tr("Buscando actualizaciones…"));
    let info = match check_latest() {
        Ok(Some(info)) => info,
        Ok(None) => {
            println!("{}", trf("Ya tienes la última versión ({}).", &[&format!("v{VERSION}")]));
            return 0;
        }
        Err(e) => {
            eprintln!("{}", tr_dyn(&e));
            return 1;
        }
    };
    println!("{}", trf("Descargando {}…", &[&tag_label(&info.tag)]));
    match install(&info) {
        Ok(_) => {
            println!("{}", trf("Instalada la versión {}. Cierra todas las ventanas de Waypoint Explorer y vuelve a abrirlo para usarla.", &[&tag_label(&info.tag)]));
            0
        }
        Err(e) => {
            eprintln!("{}", tr_dyn(&e));
            1
        }
    }
}

/// Compara el SHA-256 del paquete descargado con el publicado: primero el `SHA256SUMS` de la release
/// y, si no lo trae, la suma que GitHub calculó al subirlo. Sin ninguna de las dos no se instala.
/// Protege de descargas cortadas o corruptas y de un paquete cambiado sin su suma; NO prueba quién lo
/// publicó (la suma viaja por el mismo canal que el paquete): eso pide una firma (ver CLAUDE.md).
fn verify_download(info: &ReleaseInfo, tarball: &std::path::Path, asset: &str) -> Result<(), String> {
    verify_download_with(info, tarball, asset, PUBLIC_KEY)
}

fn verify_download_with(info: &ReleaseInfo, tarball: &std::path::Path, asset: &str, public_key: &str) -> Result<(), String> {
    let from_sums = info.sums_url.as_ref().and_then(|url| {
        let out = Command::new("curl").args(["-fsSL", "--max-time", "30", "--max-filesize", "1000000", url]).output().ok()?;
        out.status.success().then(|| waypoint_core::checksum::find_in_sums(&String::from_utf8_lossy(&out.stdout), asset)).flatten()
    });
    let expected = from_sums.or_else(|| info.api_sha256.clone()).ok_or("La release no trae una suma de verificación, así que no se instala desde la app.")?;
    let actual = waypoint_core::checksum::sha256_hex(tarball).map_err(|e| format!("No se pudo comprobar la descarga: {e}"))?;
    if actual != expected {
        return Err("La descarga no coincide con la suma publicada (archivo dañado o cambiado). No se instaló.".to_string());
    }
    if public_key.trim().is_empty() {
        return Ok(());
    }
    let url = info.sig_url.as_ref().ok_or("La release no trae firma. No se instaló.")?;
    let out = Command::new("curl").args(["-fsSL", "--max-time", "30", "--max-filesize", "20000", url]).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("No se pudo descargar la firma de la actualización. No se instaló.".to_string());
    }
    let data = std::fs::read(tarball).map_err(|e| format!("No se pudo leer la descarga: {e}"))?;
    verify_signature(public_key, &data, &String::from_utf8_lossy(&out.stdout))
}

/// Comprueba una firma minisign. `public_key` y `signature` vienen en base64 del texto minisign
/// completo, como los escribe Tauri (`tauri signer`).
fn verify_signature(public_key: &str, data: &[u8], signature: &str) -> Result<(), String> {
    use base64::Engine;
    let decode = |s: &str| -> Result<String, String> {
        let raw = base64::engine::general_purpose::STANDARD.decode(s.trim()).map_err(|_| "Firma o clave con formato inválido.".to_string())?;
        String::from_utf8(raw).map_err(|_| "Firma o clave con formato inválido.".to_string())
    };
    let pk = minisign_verify::PublicKey::decode(&decode(public_key)?).map_err(|_| "La clave pública de actualizaciones no es válida.".to_string())?;
    let sig = minisign_verify::Signature::decode(&decode(signature)?).map_err(|_| "La firma de la actualización no es válida. No se instaló.".to_string())?;
    pk.verify(data, &sig, true).map_err(|_| "La firma de la actualización no coincide. No se instaló.".to_string())
}

/// La firma y la suma comprueban que el paquete es el que publicaron, pero no que sea la versión que
/// dice la etiqueta: quien pudiera subir a la release podría servir un paquete viejo, bien firmado,
/// bajo una etiqueta nueva. Por eso lo que imprime `--version` el binario descargado tiene que ser la
/// versión de la etiqueta (o su número de build, en las etiquetas puente `build-N`) y mayor que la actual.
fn check_downloaded_version(output: &[u8], tag: &str) -> Result<(), String> {
    check_version_line(&String::from_utf8_lossy(output), tag, VERSION, current_build())
}

fn check_version_line(output: &str, tag: &str, my_version: &str, my_build: u64) -> Result<(), String> {
    let bad = || "El paquete descargado no es la versión que anuncia la release. No se instala.".to_string();
    // `waypoint-explorer 0.3.0 (build 1798049022)`
    let mut words = output.split_whitespace();
    let theirs = parse_version(words.nth(1).ok_or_else(bad)?).ok_or_else(bad)?;
    let build: Option<u64> = output.split("(build ").nth(1).and_then(|t| t.split(')').next()).and_then(|n| n.trim().parse().ok());
    let mine = parse_version(my_version).unwrap_or((0, 0, 0));
    if let Some(n) = tag.strip_prefix("build-") {
        // Etiqueta puente: el build tiene que ser el de la etiqueta, más nuevo que este, y la versión no puede bajar.
        let n: u64 = n.parse().map_err(|_| bad())?;
        if build != Some(n) || n <= my_build || theirs < mine {
            return Err(bad());
        }
        return Ok(());
    }
    let tagged = parse_version(tag).ok_or_else(bad)?;
    if theirs != tagged || theirs <= mine {
        return Err(bad());
    }
    Ok(())
}

/// AppImage: se baja el archivo nuevo al lado del actual, se comprueba (suma, firma y que arranque)
/// y recién entonces se renombra encima. El actual sigue funcionando hasta que se cierre.
fn install_appimage(info: &ReleaseInfo, image: &std::path::Path) -> Result<PathBuf, String> {
    install_appimage_with(info, image, PUBLIC_KEY)
}

fn install_appimage_with(info: &ReleaseInfo, image: &std::path::Path, public_key: &str) -> Result<PathBuf, String> {
    let dir = image.parent().ok_or("Ruta de instalación inválida")?;
    let staged = dir.join(".Waypoint-Explorer.nuevo");
    let _ = std::fs::remove_file(&staged);
    let dl = Command::new("curl")
        .args(["-fsSL", "--max-time", "600", "--max-filesize", "300000000", "-o"])
        .arg(&staged)
        .arg(&info.asset_url)
        .status()
        .map_err(|e| format!("No se pudo ejecutar curl: {e}"))?;
    if !dl.success() {
        let _ = std::fs::remove_file(&staged);
        return Err("No se pudo descargar la actualización.".to_string());
    }
    if let Err(e) = verify_download_with(info, &staged, APPIMAGE_ASSET, public_key) {
        let _ = std::fs::remove_file(&staged);
        return Err(e);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755));
    }
    let smoke = Command::new(&staged).arg("--version").env("APPIMAGE_EXTRACT_AND_RUN", "1").env_remove("APPIMAGE").env_remove("APPDIR").output();
    match smoke {
        Ok(o) if o.status.success() => {
            if let Err(e) = check_downloaded_version(&o.stdout, &info.tag) {
                let _ = std::fs::remove_file(&staged);
                return Err(e);
            }
        }
        _ => {
            let _ = std::fs::remove_file(&staged);
            return Err("La versión nueva no arranca en este equipo. Se conserva la actual.".to_string());
        }
    }
    std::fs::rename(&staged, image).map_err(|e| format!("No se pudo reemplazar el AppImage: {e}"))?;
    Ok(image.to_path_buf())
}

/// Baja la release y reemplaza el binario en ejecución. Devuelve la ruta del
/// binario nuevo, para relanzarlo. Bloqueante: llamar desde un hilo.
pub fn install(info: &ReleaseInfo) -> Result<PathBuf, String> {
    if let Some(reason) = self_update_blocker() {
        return Err(reason);
    }
    if let Some(image) = appimage_path() {
        return install_appimage(info, &image);
    }
    let target = installed_binary()?;
    let dir = target.parent().ok_or("Ruta de instalación inválida")?;
    let work = cache_dir().join(format!("update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let tarball = work.join(ASSET_NAME);
    let dl = Command::new("curl")
        .args(["-fsSL", "--max-time", "300", "--max-filesize", "300000000", "-o"])
        .arg(&tarball)
        .arg(&info.asset_url)
        .status()
        .map_err(|e| format!("No se pudo ejecutar curl: {e}"))?;
    if !dl.success() {
        let _ = std::fs::remove_dir_all(&work);
        return Err("No se pudo descargar la actualización.".to_string());
    }
    // Integridad: la suma del paquete tiene que coincidir con la publicada, antes de abrirlo.
    if let Err(e) = verify_download(info, &tarball, ASSET_NAME) {
        let _ = std::fs::remove_dir_all(&work);
        return Err(e);
    }
    let ex = Command::new("tar").arg("-xzf").arg(&tarball).arg("-C").arg(&work).status().map_err(|e| format!("No se pudo ejecutar tar: {e}"))?;
    let new_bin = work.join("waypoint-explorer");
    if !ex.success() || !new_bin.is_file() {
        let _ = std::fs::remove_dir_all(&work);
        return Err("El archivo descargado no es válido.".to_string());
    }
    // Se copia al lado del binario actual y se renombra encima: en Linux se
    // puede reemplazar el ejecutable de un proceso en marcha sin problema.
    let staged = dir.join(".waypoint-explorer.nuevo");
    std::fs::copy(&new_bin, &staged).map_err(|e| format!("No se pudo escribir en {}: {e}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755));
    }
    // Prueba de humo: si el binario nuevo no arranca en este equipo (otra versión de glibc o de
    // GTK, archivo dañado), se descarta y se conserva el que ya funciona.
    let smoke = Command::new(&staged).arg("--version").output();
    match smoke {
        Ok(o) if o.status.success() => {
            if let Err(e) = check_downloaded_version(&o.stdout, &info.tag) {
                let _ = std::fs::remove_file(&staged);
                let _ = std::fs::remove_dir_all(&work);
                return Err(e);
            }
        }
        _ => {
            let _ = std::fs::remove_file(&staged);
            let _ = std::fs::remove_dir_all(&work);
            return Err("La versión nueva no arranca en este equipo (bibliotecas del sistema más viejas). Se conserva la actual.".to_string());
        }
    }
    std::fs::rename(&staged, &target).map_err(|e| format!("No se pudo reemplazar el binario: {e}"))?;
    let _ = std::fs::remove_dir_all(&work);
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entiende_las_versiones_normales() {
        assert_eq!(parse_version("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_version("1.10"), Some((1, 10, 0)));
        assert_eq!(parse_version("v0.3.1-beta.2"), Some((0, 3, 1)));
        assert_eq!(parse_version("build-12"), None);
        assert_eq!(parse_version("v1.2.3.4"), None);
        assert!(parse_version("v0.10.0") > parse_version("v0.9.9"));
    }

    #[test]
    fn solo_ofrece_lo_mas_nuevo() {
        let mine = parse_version(VERSION).unwrap();
        let newer = format!("v{}.{}.{}", mine.0, mine.1, mine.2 + 1);
        assert_eq!(is_newer(&newer), Ok(true));
        assert_eq!(is_newer(&format!("v{VERSION}")), Ok(false));
        assert_eq!(is_newer("v0.0.1"), Ok(false));
        assert_eq!(is_newer(&format!("build-{}", current_build() + 1)), Ok(true));
        assert_eq!(is_newer(&format!("build-{}", current_build())), Ok(false));
        assert!(is_newer("nightly").is_err());
    }

    #[test]
    fn firma_minisign_valida_y_alterada() {
        use base64::Engine;
        let b64 = |t: &str| base64::engine::general_purpose::STANDARD.encode(t);
        let pk = b64("untrusted comment: minisign public key 29302C34BE564E55\nRWRVTly+NCwpQDl7CSchy2T2cGwhwD7vnxU2tM/9pHQmsRPUXnY7oqKO\n");
        let sig = b64("untrusted comment: signature from minisign secret key\nRWRVTly+NCwpQLjJVG9/gRGPOFX6cbAosnzOb4LQY6QU1C7MDVQXedZXaJ/pnFxVogoeOFt1dyLY9F12q3xpbqMmiEtp/NNqQQA=\ntrusted comment: timestamp:1\tfile:test\nr2KSsrwO2O2nl265B+5wtaqxj6cgklRB5JbpJw6SbsxFZavdeKNHDXn8sNvetbPwhaYwd1vgc2PlJ4NAn2AMAQ==\n");
        assert!(verify_signature(&pk, b"test", &sig).is_ok());
        assert!(verify_signature(&pk, b"tesT", &sig).is_err());
        assert!(verify_signature(&pk, b"test", "no-es-base64").is_err());
    }

    #[test]
    fn la_clave_publica_incluida_es_valida() {
        use base64::Engine;
        if PUBLIC_KEY.trim().is_empty() {
            return;
        }
        let text = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(PUBLIC_KEY.trim()).unwrap()).unwrap();
        assert!(minisign_verify::PublicKey::decode(&text).is_ok());
    }

    #[test]
    fn firma_hecha_con_tauri_signer() {
        // Clave de PRUEBA generada con `tauri signer generate` (carpeta temporal) y firma de `tauri signer sign`
        // sobre el texto de abajo. La clave privada de esta prueba no existe mas.
        let pk = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IERDMjNDOEY2MzlDRjQ0NjMKUldSalJNODU5c2dqM0hLMHVackt4Ny9SM0hrN2NSWmpjN1orbU14dG1JWHNKNXRQL1dESXVhQnoK";
        let sig = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVSalJNODU5c2dqM0dzTGo1c09DRzJONC95VUM4cDlBeGpLSGVaWHBZR21NOGFUV2xtQ1hUa1dueXlrOGMrbEtSTnk0ZDdqWTNvR0FRWjNpejJEWlJWeUlobHlOOEdXU2c4PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MDQ3Mjk0CWZpbGU6cGtnLnRhci5negpPMDFBR3hOQTRtV095b3huRlppdjNFbG05NGx4VU9iNjdoeVBlYXBUOTB3UUIxMHZrdkgxTytlbDlQZS9hUUhPL1VBdXlRVGFjQW00NDd1WnY5RlZDQT09Cg==";
        let data = b"contenido de prueba del paquete\n";
        assert!(verify_signature(pk, data, sig).is_ok());
        assert!(verify_signature(pk, b"contenido de prueba del paquetE\n", sig).is_err());
    }

    fn info(sums_url: Option<String>, api_sha256: Option<String>) -> ReleaseInfo {
        ReleaseInfo { tag: "v9.9.9".into(), page_url: String::new(), api_sha256, sums_url, sig_url: None, notes: String::new(), asset_url: String::new() }
    }

    #[test]
    fn verifica_la_suma_antes_de_instalar() {
        let dir = std::env::temp_dir().join(format!("wp-updater-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pkg = dir.join(ASSET_NAME);
        std::fs::write(&pkg, b"contenido del paquete").unwrap();
        let good = waypoint_core::checksum::sha256_hex(&pkg).unwrap();
        let sums = dir.join("SHA256SUMS");
        std::fs::write(&sums, format!("{good}  {ASSET_NAME}\n")).unwrap();
        let url = format!("file://{}", sums.display());
        // Con el archivo de sumas.
        assert!(verify_download_with(&info(Some(url.clone()), None), &pkg, ASSET_NAME, "").is_ok());
        // Con la suma de la API cuando no hay archivo de sumas.
        assert!(verify_download_with(&info(None, Some(good.clone())), &pkg, ASSET_NAME, "").is_ok());
        // Paquete cambiado: no coincide.
        std::fs::write(&pkg, b"otro contenido").unwrap();
        assert!(verify_download_with(&info(Some(url), None), &pkg, ASSET_NAME, "").unwrap_err().contains("no coincide"));
        assert!(verify_download_with(&info(None, Some(good)), &pkg, ASSET_NAME, "").is_err());
        // Sin ninguna suma publicada no se instala.
        assert!(verify_download_with(&info(None, None), &pkg, ASSET_NAME, "").unwrap_err().contains("suma de verificación"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn el_appimage_se_reemplaza_solo_si_la_suma_coincide_y_arranca() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("wp-appimage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = |name: &str, body: &str| {
            let p = dir.join(name);
            std::fs::write(&p, body).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p
        };
        let current = script("actual.AppImage", "#!/bin/sh\necho viejo\n");
        let nuevo = script("nuevo", "#!/bin/sh\necho waypoint-explorer 9.9.9\n");
        let roto = script("roto", "#!/bin/sh\nexit 3\n");
        let viejo = script("viejo", "#!/bin/sh\necho waypoint-explorer 0.0.1 '(build 5)'\n");
        let sums = |f: &std::path::Path| {
            let sum_file = dir.join("SHA256SUMS");
            std::fs::write(&sum_file, format!("{}  {APPIMAGE_ASSET}\n", waypoint_core::checksum::sha256_hex(f).unwrap())).unwrap();
            format!("file://{}", sum_file.display())
        };
        let release = |file: &std::path::Path, sums_url: String| ReleaseInfo { asset_url: format!("file://{}", file.display()), ..info(Some(sums_url), None) };
        // Suma que no corresponde: no se toca el actual.
        let wrong = sums(&nuevo);
        assert!(install_appimage_with(&release(&roto, wrong), &current, "").is_err());
        assert_eq!(std::fs::read_to_string(&current).unwrap(), "#!/bin/sh\necho viejo\n");
        // Suma buena pero no arranca: tampoco.
        let u = sums(&roto);
        assert!(install_appimage_with(&release(&roto, u), &current, "").unwrap_err().contains("no arranca"));
        assert!(std::fs::read_to_string(&current).unwrap().contains("viejo"));
        // Paquete viejo (bien firmado) bajo una etiqueta nueva: se rechaza.
        let u = sums(&viejo);
        assert!(install_appimage_with(&release(&viejo, u), &current, "").unwrap_err().contains("no es la versión"));
        assert!(std::fs::read_to_string(&current).unwrap().contains("viejo"));
        assert!(!dir.join(".Waypoint-Explorer.nuevo").exists());
        // Todo bien: se reemplaza y no queda el temporal.
        let u = sums(&nuevo);
        assert_eq!(install_appimage_with(&release(&nuevo, u), &current, "").unwrap(), current);
        assert!(std::fs::read_to_string(&current).unwrap().contains("9.9.9"));
        assert!(!dir.join(".Waypoint-Explorer.nuevo").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn el_paquete_tiene_que_ser_la_version_de_la_etiqueta() {
        let linea = |v: &str, b: u64| format!("waypoint-explorer {v} (build {b})\n");
        // Etiqueta normal: misma versión y mayor que la actual.
        assert!(check_version_line(&linea("0.3.1", 100), "v0.3.1", "0.3.0", 50).is_ok());
        assert!(check_version_line(&linea("0.3.1", 100), "0.3.1", "0.3.0", 50).is_ok());
        // Paquete viejo bajo una etiqueta nueva.
        assert!(check_version_line(&linea("0.2.0", 100), "v0.3.1", "0.3.0", 50).is_err());
        // Mayor que la etiqueta tampoco: tiene que coincidir.
        assert!(check_version_line(&linea("0.4.0", 100), "v0.3.1", "0.3.0", 50).is_err());
        // Etiqueta igual o menor que la instalada: no se baja de versión.
        assert!(check_version_line(&linea("0.3.0", 100), "v0.3.0", "0.3.0", 50).is_err());
        assert!(check_version_line(&linea("0.2.9", 100), "v0.2.9", "0.3.0", 50).is_err());
        // Salida que no es la de `--version`.
        assert!(check_version_line("hola\n", "v0.3.1", "0.3.0", 50).is_err());
        assert!(check_version_line("", "v0.3.1", "0.3.0", 50).is_err());
        // Etiqueta puente: el build tiene que ser el de la etiqueta y más nuevo.
        assert!(check_version_line(&linea("0.2.0", 777), "build-777", "0.1.0", 500).is_ok());
        assert!(check_version_line(&linea("0.2.0", 700), "build-777", "0.1.0", 500).is_err());
        assert!(check_version_line(&linea("0.2.0", 400), "build-400", "0.1.0", 500).is_err());
        // Etiqueta puente con una versión más baja que la instalada.
        assert!(check_version_line(&linea("0.1.0", 777), "build-777", "0.2.0", 500).is_err());
        assert!(check_version_line(&linea("0.2.0", 777), "build-xyz", "0.1.0", 500).is_err());
    }

    /// Servidor local que contesta una sola vez con la respuesta dada; devuelve su dirección.
    fn serve_once(response: String) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/releases/latest", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 4096]);
            let _ = stream.write_all(response.as_bytes());
        });
        url
    }

    fn reply(status: &str, headers: &str, body: &str) -> Result<Option<ReleaseInfo>, String> {
        check_latest_at(&serve_once(format!("HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())))
    }

    #[test]
    fn distingue_el_limite_de_consultas_de_la_falta_de_red_y_de_version() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let limit_body = r#"{"message":"API rate limit exceeded for 203.0.113.1."}"#;
        // Límite agotado, con la hora de renovación.
        let reset = now + 1800;
        let err = reply("403 Forbidden", &format!("x-ratelimit-remaining: 0\r\nX-RateLimit-Reset: {reset}\r\n"), limit_body).unwrap_err();
        assert!(err.ends_with(&format!("a partir de las {}.", clock_time(reset).unwrap())), "{err}");
        // 429 con `Retry-After`.
        let err = reply("429 Too Many Requests", "Retry-After: 120\r\n", "{}").unwrap_err();
        assert!(err.contains("a partir de las"), "{err}");
        // Sin hora, o con una que ya pasó: «más tarde».
        assert_eq!(reply("403 Forbidden", "", limit_body).unwrap_err(), RATE_LIMITED);
        assert_eq!(reply("429 Too Many Requests", "x-ratelimit-remaining: 0\r\nx-ratelimit-reset: 5\r\n", "").unwrap_err(), RATE_LIMITED);
        // Un 403 que no es por el límite no se disfraza de límite.
        let err = reply("403 Forbidden", "x-ratelimit-remaining: 57\r\n", r#"{"message":"Forbidden"}"#).unwrap_err();
        assert!(err.contains("(403)"), "{err}");
        assert_eq!(reply("404 Not Found", "", r#"{"message":"Not Found"}"#).unwrap_err(), NO_RELEASE);
        assert!(reply("502 Bad Gateway", "", "").unwrap_err().contains("(502)"));
        // Nadie escuchando: falta de conexión.
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        assert_eq!(check_latest_at(&format!("http://{closed}/")).unwrap_err(), OFFLINE);
        // Respuesta buena: la misma versión no se ofrece.
        assert!(reply("200 OK", "", &format!(r#"{{"tag_name":"v{VERSION}"}}"#)).unwrap().is_none());
    }

    #[test]
    fn lee_la_ultima_respuesta_de_curl() {
        let raw = b"HTTP/1.1 200 Connection established\r\n\r\nHTTP/2 403 \r\nx-ratelimit-reset: 7\r\n\r\n{\"a\":1}";
        let (status, headers, body) = split_response(raw);
        assert_eq!((status, header(&headers, "X-RateLimit-Reset"), body), (403, Some("7"), &b"{\"a\":1}"[..]));
    }

    #[test]
    fn nombra_las_etiquetas() {
        assert_eq!(tag_label("v0.2.1"), "v0.2.1");
        assert_eq!(tag_label("build-1796925261"), "build 1796925261");
    }
}
