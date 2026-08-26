// Analizador de espacio en disco: tamaño de cada hijo directo de una
// carpeta (sumando recursivo para las que son carpetas), ordenado de
// mayor a menor. El treemap en sí (el layout visual) se arma en el
// frontend — acá solo se calculan los números.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SizeEntry {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub is_dir: bool,
}

fn dir_size(path: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(read) = fs::read_dir(path) else { return 0 };
    for entry in read.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else { continue };
        // No seguir symlinks: evita ciclos (un symlink que apunta para
        // arriba de sí mismo) y contar el mismo espacio dos veces.
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            total += dir_size(&p);
        } else {
            total += meta.len();
        }
    }
    total
}

#[tauri::command]
pub fn get_dir_sizes(path: String) -> Result<Vec<SizeEntry>, String> {
    let dir = PathBuf::from(&path);
    let read = fs::read_dir(&dir).map_err(|e| format!("No se pudo abrir '{path}': {e}"))?;
    let mut out = Vec::new();
    for entry in read.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else { continue };
        if meta.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let is_dir = meta.is_dir();
        let size = if is_dir { dir_size(&p) } else { meta.len() };
        out.push(SizeEntry { name, path: p.to_string_lossy().to_string(), size, is_dir });
    }
    out.sort_by(|a, b| b.size.cmp(&a.size));
    Ok(out)
}
