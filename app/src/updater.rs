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

use crate::i18n::{tr, tr_dyn, trf};

/// Repo público con las releases (owner/nombre). Cambiar acá si se mueve. (Se llamaba
/// `explorador-releases`: GitHub redirige el nombre viejo.)
pub const DEPLOY_REPO: &str = "Amariless/waypoint-explorer-releases";
const ASSET_NAME: &str = "waypoint-explorer-linux-x86_64.tar.gz";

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
    pub notes: String,
    pub asset_url: String,
}

/// `Ok(None)` = ya está al día. Bloqueante: llamar desde un hilo.
pub fn check_latest() -> Result<Option<ReleaseInfo>, String> {
    let url = format!("https://api.github.com/repos/{DEPLOY_REPO}/releases/latest");
    let out = Command::new("curl")
        .args(["-fsSL", "--max-time", "15", "-H", "Accept: application/vnd.github+json", &url])
        .output()
        .map_err(|e| format!("No se pudo ejecutar curl: {e}"))?;
    if !out.status.success() {
        return Err("No se pudo consultar GitHub (¿sin internet, o todavía no hay ninguna release publicada?).".to_string());
    }
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| format!("Respuesta inesperada de GitHub: {e}"))?;
    let tag = json.get("tag_name").and_then(|t| t.as_str()).ok_or("La release no tiene etiqueta")?.to_string();
    if !is_newer(&tag)? {
        return Ok(None);
    }
    let asset_url = json
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|assets| assets.iter().find(|a| a.get("name").and_then(|n| n.as_str()) == Some(ASSET_NAME)))
        .and_then(|a| a.get("browser_download_url"))
        .and_then(|u| u.as_str())
        .ok_or("La release no trae el archivo para Linux")?
        .to_string();
    let notes = json.get("body").and_then(|b| b.as_str()).unwrap_or("").to_string();
    Ok(Some(ReleaseInfo { tag, notes, asset_url }))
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

/// Baja la release y reemplaza el binario en ejecución. Devuelve la ruta del
/// binario nuevo, para relanzarlo. Bloqueante: llamar desde un hilo.
pub fn install(info: &ReleaseInfo) -> Result<PathBuf, String> {
    let target = installed_binary()?;
    let dir = target.parent().ok_or("Ruta de instalación inválida")?;
    let work = cache_dir().join(format!("update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let tarball = work.join(ASSET_NAME);
    let dl = Command::new("curl")
        .args(["-fsSL", "--max-time", "300", "-o"])
        .arg(&tarball)
        .arg(&info.asset_url)
        .status()
        .map_err(|e| format!("No se pudo ejecutar curl: {e}"))?;
    if !dl.success() {
        let _ = std::fs::remove_dir_all(&work);
        return Err("No se pudo descargar la actualización.".to_string());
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
    if !smoke.map(|o| o.status.success()).unwrap_or(false) {
        let _ = std::fs::remove_file(&staged);
        let _ = std::fs::remove_dir_all(&work);
        return Err("La versión nueva no arranca en este equipo (bibliotecas del sistema más viejas). Se conserva la actual.".to_string());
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
    fn nombra_las_etiquetas() {
        assert_eq!(tag_label("v0.2.1"), "v0.2.1");
        assert_eq!(tag_label("build-1796925261"), "build 1796925261");
    }
}
