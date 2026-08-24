// Buscador de duplicados: agrupa primero por tamaño (barato, descarta la
// gran mayoría sin leer nada) y recién ahí hashea (sha256, streaming, sin
// cargar el archivo entero a memoria) solo los que comparten tamaño con
// al menos otro archivo — así una carpeta con miles de archivos únicos no
// hashea nada de más.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

// Límites de cordura: una carpeta gigante (ej. toda la home) no debería
// colgar la app ni comerse memoria de más.
const MAX_FILES_SCANNED: usize = 30_000;
const MAX_FILE_SIZE_TO_HASH: u64 = 2_000_000_000; // 2 GB

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DuplicateGroup {
    pub size: u64,
    pub paths: Vec<String>,
}

fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[tauri::command]
pub fn find_duplicates(root: String) -> Result<Vec<DuplicateGroup>, String> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let mut scanned = 0usize;
    for entry in walkdir::WalkDir::new(&root).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let size = meta.len();
        if size == 0 || size > MAX_FILE_SIZE_TO_HASH {
            continue;
        }
        by_size.entry(size).or_default().push(entry.path().to_path_buf());
        scanned += 1;
        if scanned > MAX_FILES_SCANNED {
            break;
        }
    }

    let mut groups: Vec<DuplicateGroup> = Vec::new();
    for (size, paths) in by_size {
        if paths.len() < 2 {
            continue; // único con ese tamaño, no puede ser duplicado de nada
        }
        let mut by_hash: HashMap<String, Vec<String>> = HashMap::new();
        for p in paths {
            if let Ok(hash) = hash_file(&p) {
                by_hash.entry(hash).or_default().push(p.to_string_lossy().to_string());
            }
        }
        for group_paths in by_hash.into_values() {
            if group_paths.len() > 1 {
                groups.push(DuplicateGroup { size, paths: group_paths });
            }
        }
    }

    // Los grupos que más espacio desperdician van primero (tamaño × copias
    // de más), para que lo más rentable de limpiar quede arriba de la lista.
    groups.sort_by(|a, b| {
        let waste_a = a.size * (a.paths.len() as u64 - 1);
        let waste_b = b.size * (b.paths.len() as u64 - 1);
        waste_b.cmp(&waste_a)
    });
    Ok(groups)
}
