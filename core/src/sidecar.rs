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
    let dir = base.join("waypoint-explorer");
    static MIGRATE: std::sync::Once = std::sync::Once::new();
    MIGRATE.call_once(|| migrate_legacy_data_dir(&base, &dir));
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Carpeta de cache de la app (`$XDG_CACHE_HOME` o `~/.cache`, mas `waypoint-explorer`).
pub fn cache_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache"));
    base.join("waypoint-explorer")
}

/// La app se llamaba "Explorador" y guardaba todo en `<datos>/explorador`.
/// Se mueve la carpeta al nombre nuevo y se deja un enlace simbólico con el
/// nombre viejo, así una ventana vieja que siga abierta escribe en el mismo
/// lugar y no se pierde ni se duplica nada.
fn migrate_legacy_data_dir(base: &Path, new: &Path) {
    let old = base.join("explorador");
    let Ok(meta) = fs::symlink_metadata(&old) else { return };
    if !meta.is_dir() {
        return; // ya es el enlace (o no existe): nada que migrar
    }
    let new_is_empty = fs::read_dir(new).map(|mut d| d.next().is_none()).unwrap_or(true);
    if !new_is_empty {
        return; // ya hay datos nuevos: no pisar nada
    }
    let _ = fs::remove_dir(new);
    if fs::rename(&old, new).is_ok() {
        let _ = std::os::unix::fs::symlink(new, &old);
    }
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
            eprintln!("waypoint: '{filename}' no se pudo parsear ({e}), se usan los valores por defecto");
            // El próximo guardado pisaría el archivo roto con uno vacío: se deja una copia al lado
            // (`<nombre>.corrupto`) para que los datos se puedan rescatar a mano.
            let _ = fs::write(path.with_extension("json.corrupto"), &text);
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
