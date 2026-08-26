// Analizador de espacio en disco: tamaño de cada hijo directo de una
// carpeta (sumando recursivo para las que son carpetas), ordenado de
// mayor a menor. El treemap en sí (el layout visual) se arma en el
// frontend — acá solo se calculan los números.

use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SizeEntry {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub is_dir: bool,
    pub is_other_fs: bool, // otro sistema de archivos montado adentro — no se cuenta
}

/// Bug real reportado: analizar "/" mostraba /proc con 128TB (kcore es un
/// archivo virtual que "representa" toda la memoria física, no ocupa nada
/// de verdad) — /proc, /sys, cualquier partición montada aparte, etc. NO
/// deberían sumarse al espacio de ESTE filesystem. `du -x` resuelve esto
/// mismo comparando el dispositivo (st_dev) en vez de una lista de
/// nombres a mano — más robusto, cubre cualquier punto de montaje nuevo
/// sin tener que actualizar una blacklist.
fn dir_size(path: &Path, boundary_dev: u64) -> u64 {
    let mut total = 0u64;
    let Ok(read) = fs::read_dir(path) else { return 0 };
    for entry in read.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else { continue };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if meta.dev() != boundary_dev {
                continue; // otro filesystem montado adentro — no cruzar
            }
            total += dir_size(&p, boundary_dev);
        } else {
            total += meta.len();
        }
    }
    total
}

#[tauri::command]
pub fn get_dir_sizes(path: String) -> Result<Vec<SizeEntry>, String> {
    let dir = PathBuf::from(&path);
    let root_meta = fs::metadata(&dir).map_err(|e| format!("No se pudo abrir '{path}': {e}"))?;
    let boundary_dev = root_meta.dev();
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
        let is_other_fs = is_dir && meta.dev() != boundary_dev;
        let size = if !is_dir {
            meta.len()
        } else if is_other_fs {
            0
        } else {
            dir_size(&p, boundary_dev)
        };
        out.push(SizeEntry { name, path: p.to_string_lossy().to_string(), size, is_dir, is_other_fs });
    }
    out.sort_by(|a, b| b.size.cmp(&a.size));
    Ok(out)
}
