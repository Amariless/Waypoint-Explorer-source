// Operaciones básicas de archivo: listar, propiedades, renombrar, copiar/
// mover, papelera, búsqueda y unidades montadas. El "núcleo" del
// explorador — todo lo demás (notas, ocultos, relaciones) se apoya en esto.

use crate::{metadata_migrate, sidecar};
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct EntryMeta {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub symlink_target: Option<String>,
    pub size: u64,
    pub modified: i64, // unix ms
    pub extension: Option<String>,
    pub mime: Option<String>,
    pub dotfile_hidden: bool, // convención unix: empieza con "."
    pub app_hidden: bool,     // ocultado a mano desde esta app
    pub note: Option<String>,
}

fn to_unix_ms(t: std::io::Result<std::time::SystemTime>) -> i64 {
    t.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn build_entry(path: &Path, hidden_set: &std::collections::HashSet<String>) -> Option<EntryMeta> {
    let meta = fs::symlink_metadata(path).ok()?;
    let is_symlink = meta.file_type().is_symlink();
    let (real_meta, symlink_target) = if is_symlink {
        let target = fs::read_link(path).ok().map(|p| p.to_string_lossy().to_string());
        (fs::metadata(path).unwrap_or(meta.clone()), target)
    } else {
        (meta.clone(), None)
    };
    let name = path.file_name()?.to_string_lossy().to_string();
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase());
    let mime = if real_meta.is_file() {
        Some(mime_guess::from_path(path).first_or_octet_stream().to_string())
    } else {
        None
    };
    let key = sidecar::canon_key_path(path);
    Some(EntryMeta {
        name: name.clone(),
        path: path.to_string_lossy().to_string(),
        is_dir: real_meta.is_dir(),
        is_symlink,
        symlink_target,
        size: real_meta.len(),
        modified: to_unix_ms(real_meta.modified()),
        extension,
        mime,
        dotfile_hidden: name.starts_with('.'),
        app_hidden: hidden_set.contains(&key),
        note: crate::notes::get_note_sync(&key),
    })
}

#[tauri::command]
pub fn list_dir(path: String) -> Result<Vec<EntryMeta>, String> {
    let dir = PathBuf::from(&path);
    let read = fs::read_dir(&dir).map_err(|e| format!("No se pudo abrir '{path}': {e}"))?;
    let hidden_set = crate::hidden::hidden_set();
    let mut out = Vec::new();
    for entry in read.flatten() {
        if let Some(m) = build_entry(&entry.path(), &hidden_set) {
            out.push(m);
        }
    }
    out.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });
    Ok(out)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Properties {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub size_on_disk_note: String,
    pub owner: String,
    pub group: String,
    pub mode_octal: String,
    pub readable: bool,
    pub writable: bool,
    pub executable: bool,
    pub modified: i64,
    pub accessed: i64,
    pub mime: Option<String>,
    pub item_count: Option<u64>, // para carpetas: hijos directos
}

#[tauri::command]
pub fn get_properties(path: String) -> Result<Properties, String> {
    let p = PathBuf::from(&path);
    let meta = fs::metadata(&p).map_err(|e| e.to_string())?;
    let mode = meta.permissions().mode();
    let owner = users::get_user_by_uid(meta.uid())
        .map(|u| u.name().to_string_lossy().to_string())
        .unwrap_or_else(|| meta.uid().to_string());
    let group = users::get_group_by_gid(meta.gid())
        .map(|g| g.name().to_string_lossy().to_string())
        .unwrap_or_else(|| meta.gid().to_string());
    let item_count = if meta.is_dir() {
        fs::read_dir(&p).ok().map(|d| d.flatten().count() as u64)
    } else {
        None
    };
    let mime = if meta.is_file() {
        Some(mime_guess::from_path(&p).first_or_octet_stream().to_string())
    } else {
        None
    };
    Ok(Properties {
        path: path.clone(),
        name: p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or(path),
        is_dir: meta.is_dir(),
        size: meta.len(),
        size_on_disk_note: "Tamaño en bloques no calculado (usar 'du' para exacto)".into(),
        owner,
        group,
        mode_octal: format!("{:o}", mode & 0o7777),
        readable: mode & 0o400 != 0,
        writable: mode & 0o200 != 0,
        executable: mode & 0o100 != 0,
        modified: to_unix_ms(meta.modified()),
        accessed: to_unix_ms(meta.accessed()),
        mime,
        item_count,
    })
}

#[tauri::command]
pub fn set_permissions(path: String, mode_octal: String) -> Result<(), String> {
    let mode = u32::from_str_radix(mode_octal.trim(), 8).map_err(|_| "Modo octal inválido".to_string())?;
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn rename_path(path: String, new_name: String) -> Result<String, String> {
    let p = PathBuf::from(&path);
    let parent = p.parent().ok_or("Sin carpeta padre")?;
    let new_path = parent.join(&new_name);
    if new_path.exists() {
        return Err(format!("Ya existe '{new_name}' en esta carpeta"));
    }
    let old_key = sidecar::canon_key(&path);
    fs::rename(&p, &new_path).map_err(|e| e.to_string())?;
    let new_key = sidecar::canon_key_path(&new_path);
    metadata_migrate::on_path_moved(&old_key, &new_key);
    Ok(new_path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn change_extension(path: String, new_extension: String) -> Result<String, String> {
    let p = PathBuf::from(&path);
    let stem = p
        .file_stem()
        .ok_or("Nombre de archivo inválido")?
        .to_string_lossy()
        .to_string();
    let clean_ext = new_extension.trim_start_matches('.');
    let new_name = if clean_ext.is_empty() {
        stem
    } else {
        format!("{stem}.{clean_ext}")
    };
    rename_path(path, new_name)
}

#[tauri::command]
pub fn create_dir(parent: String, name: String) -> Result<String, String> {
    let p = PathBuf::from(&parent).join(&name);
    fs::create_dir(&p).map_err(|e| e.to_string())?;
    Ok(p.to_string_lossy().to_string())
}

#[tauri::command]
pub fn create_file(parent: String, name: String) -> Result<String, String> {
    let p = PathBuf::from(&parent).join(&name);
    fs::File::create(&p).map_err(|e| e.to_string())?;
    Ok(p.to_string_lossy().to_string())
}

fn copy_recursive(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)?.flatten() {
            let dest = to.join(entry.file_name());
            copy_recursive(&entry.path(), &dest)?;
        }
    } else {
        fs::copy(from, to)?;
    }
    Ok(())
}

fn unique_dest(dest_dir: &Path, name: &str) -> PathBuf {
    let mut candidate = dest_dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let p = Path::new(name);
    let stem = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let ext = p.extension().map(|e| e.to_string_lossy().to_string());
    let mut i = 1;
    loop {
        let new_name = match &ext {
            Some(e) => format!("{stem} (copia {i}).{e}"),
            None => format!("{stem} (copia {i})"),
        };
        candidate = dest_dir.join(new_name);
        if !candidate.exists() {
            return candidate;
        }
        i += 1;
    }
}

#[tauri::command]
pub fn copy_paths(paths: Vec<String>, dest_dir: String) -> Result<(), String> {
    let dest = PathBuf::from(&dest_dir);
    for path in paths {
        let src = PathBuf::from(&path);
        let name = src.file_name().ok_or("Nombre inválido")?.to_string_lossy().to_string();
        let target = unique_dest(&dest, &name);
        copy_recursive(&src, &target).map_err(|e| format!("Copiando '{name}': {e}"))?;
    }
    Ok(())
}

#[tauri::command]
pub fn move_paths(paths: Vec<String>, dest_dir: String) -> Result<(), String> {
    let dest = PathBuf::from(&dest_dir);
    for path in paths {
        let src = PathBuf::from(&path);
        let name = src.file_name().ok_or("Nombre inválido")?.to_string_lossy().to_string();
        let target = unique_dest(&dest, &name);
        let old_key = sidecar::canon_key(&path);
        // rename() falla entre distintos filesystems/particiones -> fallback a copiar + borrar.
        if fs::rename(&src, &target).is_err() {
            copy_recursive(&src, &target).map_err(|e| format!("Moviendo '{name}': {e}"))?;
            if src.is_dir() {
                fs::remove_dir_all(&src).map_err(|e| e.to_string())?;
            } else {
                fs::remove_file(&src).map_err(|e| e.to_string())?;
            }
        }
        let new_key = sidecar::canon_key_path(&target);
        metadata_migrate::on_path_moved(&old_key, &new_key);
    }
    Ok(())
}

#[tauri::command]
pub fn delete_to_trash(paths: Vec<String>) -> Result<(), String> {
    trash::delete_all(&paths).map_err(|e| e.to_string())
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TrashEntry {
    pub id: String,
    pub name: String,
    pub original_path: String,
    pub deleted_at: i64,
}

#[tauri::command]
pub fn list_trash() -> Result<Vec<TrashEntry>, String> {
    let items = trash::os_limited::list().map_err(|e| e.to_string())?;
    Ok(items
        .into_iter()
        .map(|it| TrashEntry {
            id: format!("{:?}", it.id),
            name: it.name.to_string_lossy().to_string(),
            original_path: it.original_parent.to_string_lossy().to_string(),
            deleted_at: it.time_deleted,
        })
        .collect())
}

#[tauri::command]
pub fn restore_trash_item(name: String, original_path: String) -> Result<(), String> {
    let items = trash::os_limited::list().map_err(|e| e.to_string())?;
    let matches: Vec<_> = items
        .into_iter()
        .filter(|it| {
            it.name.to_string_lossy() == name
                && it.original_parent.to_string_lossy() == original_path
        })
        .collect();
    if matches.is_empty() {
        return Err("No se encontró el ítem en la papelera".into());
    }
    trash::os_limited::restore_all(matches).map_err(|e| format!("{e:?}"))
}

#[tauri::command]
pub fn open_path(path: String) -> Result<(), String> {
    open::that(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn search_dir(root: String, query: String, recursive: bool) -> Result<Vec<EntryMeta>, String> {
    let hidden_set = crate::hidden::hidden_set();
    let q = query.to_lowercase();
    let mut out = Vec::new();
    let walker = if recursive {
        walkdir::WalkDir::new(&root)
    } else {
        walkdir::WalkDir::new(&root).max_depth(1)
    };
    for entry in walker.into_iter().filter_map(|e| e.ok()).take(5000) {
        if entry.path().to_string_lossy() == root {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.contains(&q) {
            if let Some(m) = build_entry(entry.path(), &hidden_set) {
                out.push(m);
            }
        }
    }
    Ok(out)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DriveInfo {
    pub mount_point: String,
    pub label: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

#[tauri::command]
pub fn list_drives() -> Result<Vec<DriveInfo>, String> {
    // Lee /proc/mounts a mano y filtra filesystems "reales" (evita
    // proc/sys/tmpfs/cgroup/etc que no le interesan a un usuario navegando).
    let content = fs::read_to_string("/proc/mounts").map_err(|e| e.to_string())?;
    let ignore_fs = [
        "proc", "sysfs", "devpts", "tmpfs", "cgroup", "cgroup2", "devtmpfs", "securityfs",
        "pstore", "bpf", "autofs", "mqueue", "hugetlbfs", "debugfs", "tracefs", "configfs",
        "fusectl", "overlay", "squashfs", "binfmt_misc", "efivarfs", "ramfs",
    ];
    let mut out = Vec::new();
    for line in content.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let mount_point = parts[1].replace("\\040", " ");
        let fstype = parts[2];
        if ignore_fs.contains(&fstype) {
            continue;
        }
        if !mount_point.starts_with('/') || mount_point.starts_with("/proc") || mount_point.starts_with("/sys") {
            continue;
        }
        if mount_point != "/" && (mount_point.starts_with("/boot") || mount_point.starts_with("/snap")) {
            continue;
        }
        let (total, free) = disk_space(&mount_point);
        let label = if mount_point == "/" {
            "Sistema".to_string()
        } else {
            mount_point.rsplit('/').next().unwrap_or(&mount_point).to_string()
        };
        out.push(DriveInfo {
            mount_point,
            label,
            total_bytes: total,
            free_bytes: free,
        });
    }
    Ok(out)
}

fn disk_space(path: &str) -> (u64, u64) {
    use std::mem::MaybeUninit;
    unsafe {
        let cpath = std::ffi::CString::new(path).unwrap();
        let mut stat: MaybeUninit<libc::statvfs> = MaybeUninit::zeroed();
        if libc::statvfs(cpath.as_ptr(), stat.as_mut_ptr()) == 0 {
            let s = stat.assume_init();
            let total = s.f_blocks as u64 * s.f_frsize as u64;
            let free = s.f_bavail as u64 * s.f_frsize as u64;
            (total, free)
        } else {
            (0, 0)
        }
    }
}
