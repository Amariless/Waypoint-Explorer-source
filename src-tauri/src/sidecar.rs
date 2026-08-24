// Almacenamiento de metadata "de la app" que Linux no tiene forma nativa de
// guardar pegada al archivo (notas, ocultos propios, reglas de relación,
// marcadores). Todo vive en JSON dentro del data dir de la app, indexado
// por la ruta ABSOLUTA y CANÓNICA del archivo/carpeta.
//
// Limitación conocida y aceptada: si el usuario mueve o renombra algo desde
// AFUERA de esta app (otro explorador, terminal), el vínculo con su nota/
// oculto se pierde — no hay inode tracking. Mientras la operación pase por
// los comandos de este módulo (rename/move de fs_ops.rs), la clave se
// actualiza sola y no se pierde nada.

use serde::{de::DeserializeOwned, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub fn data_dir() -> PathBuf {
    let base = dirs_data_dir();
    let dir = base.join("explorador");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn dirs_data_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg);
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join(".local/share")
}

pub fn load<T: DeserializeOwned + Default>(filename: &str) -> T {
    let path = data_dir().join(filename);
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => T::default(),
    }
}

pub fn save<T: Serialize>(filename: &str, value: &T) -> anyhow::Result<()> {
    let path = data_dir().join(filename);
    let text = serde_json::to_string_pretty(value)?;
    fs::write(path, text)?;
    Ok(())
}

/// Normaliza una ruta a su forma canónica cuando existe; si no existe más
/// (por ejemplo, se está por crear) usa la ruta tal cual llegó.
pub fn canon_key(path: &str) -> String {
    match fs::canonicalize(path) {
        Ok(p) => p.to_string_lossy().to_string(),
        Err(_) => path.to_string(),
    }
}

pub fn canon_key_path(path: &Path) -> String {
    canon_key(&path.to_string_lossy())
}
