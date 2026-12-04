// Actualizaciones desde el repositorio público de releases en GitHub.
//
// Modelo: el código fuente vive en un repo privado; cada build que se quiere
// distribuir se publica (release.sh) como una release del repo PÚBLICO
// `DEPLOY_REPO` con la etiqueta `build-<número>` y un `.tar.gz` con el
// binario. La app compara su propio número de build (app/build.rs) con el de
// la última release y, si hay uno más nuevo, lo baja y reemplaza su binario.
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

pub fn current_build() -> u64 {
    env!("WAYPOINT_BUILD_NUMBER").parse().unwrap_or(0)
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ReleaseInfo {
    pub tag: String,
    pub build: u64,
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
    let build: u64 = tag.trim_start_matches("build-").parse().map_err(|_| format!("Etiqueta de release no reconocida: {tag}"))?;
    if build <= current_build() {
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
    Ok(Some(ReleaseInfo { tag, build, notes, asset_url }))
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
            println!("{}", trf("Ya tienes la última versión (build {}).", &[&current_build().to_string()]));
            return 0;
        }
        Err(e) => {
            eprintln!("{}", tr_dyn(&e));
            return 1;
        }
    };
    println!("{}", trf("Descargando la build {}…", &[&info.build.to_string()]));
    match install(&info) {
        Ok(_) => {
            println!("{}", trf("Instalada la build {}. Cierra todas las ventanas de Waypoint Explorer y vuelve a abrirlo para usarla.", &[&info.build.to_string()]));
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
