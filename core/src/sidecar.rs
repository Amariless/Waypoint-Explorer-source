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
        // Con save() atómico un JSON truncado ya no debería ocurrir, pero si
        // pasa (corrupción externa, disco lleno) queda registrado en vez de
        // caer en Default() en silencio total.
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
            eprintln!("explorador: '{filename}' no se pudo parsear ({e}), se usan los valores por defecto");
            T::default()
        }),
        Err(_) => T::default(),
    }
}

pub fn save<T: Serialize>(filename: &str, value: &T) -> anyhow::Result<()> {
    let path = data_dir().join(filename);
    let text = serde_json::to_string_pretty(value)?;
    // Escritura ATÓMICA: tmp + rename (mismo patrón que las miniaturas de
    // icon_resolve.rs). fs::write directo truncaba el JSON si la app moría a
    // mitad de escritura, y load() cae en Default() silenciosamente sobre un
    // JSON roto — o sea, UN CORTE DE LUZ borraba todas las notas, marcadores,
    // ocultos, reglas y temas de íconos del usuario sin ningún error visible.
    // rename() dentro del mismo filesystem es atómico: el archivo viejo queda
    // intacto hasta el instante en que el nuevo está completo en disco.
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    fs::write(&tmp, text)?;
    fs::rename(&tmp, &path)?;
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
