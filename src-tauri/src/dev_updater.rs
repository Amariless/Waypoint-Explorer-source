// "Actualizar desde desarrollo": el mismo patrón que Sonora
// (src-tauri/src/dev_updater.rs allá) pero simplificado para Linux — acá
// no hace falta copiar el binario a mano a una carpeta de instalación
// aparte ni generar un .bat: se compila la build release DENTRO de la
// carpeta de desarrollo elegida y se relanza directo desde ahí
// (src-tauri/target/release/explorador), matando esta instancia.
//
// Pensado para usarse desde la copia "de uso diario" de la app (la que ya
// tenías corriendo), NO desde una sesión de `tauri dev` — ahí los cambios
// ya se ven solos con hot-reload, no hace falta este botón.

use crate::sidecar;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use tauri::AppHandle;

const CONFIG_FILE: &str = "dev-updater.json";
const HASH_FILE: &str = "dev-build-hash.txt";

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct DevUpdaterConfig {
    pub dev_folder: Option<String>,
}

fn store() -> &'static Mutex<DevUpdaterConfig> {
    static STORE: OnceLock<Mutex<DevUpdaterConfig>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(sidecar::load(CONFIG_FILE)))
}

#[tauri::command]
pub fn get_dev_updater_config() -> DevUpdaterConfig {
    store().lock().unwrap().clone()
}

#[tauri::command]
pub fn set_dev_folder(path: String) -> Result<(), String> {
    let src_tauri = Path::new(&path).join("src-tauri");
    if !src_tauri.is_dir() {
        return Err("Esa carpeta no parece ser la raíz del proyecto (no tiene 'src-tauri' adentro)".into());
    }
    let mut cfg = store().lock().unwrap();
    cfg.dev_folder = Some(path);
    sidecar::save(CONFIG_FILE, &*cfg).map_err(|e| e.to_string())
}

/// Hash de todo lo que puede afectar el binario final: src/, src-tauri/src/,
/// y los tres manifest (package.json, Cargo.toml, tauri.conf.json). Mismo
/// criterio que el script de Sonora — si esto no cambió, no hace falta
/// recompilar nada.
fn compute_source_hash(dev_folder: &str) -> Result<String, String> {
    let root = PathBuf::from(dev_folder);
    let mut files: Vec<PathBuf> = Vec::new();
    for sub in ["src", "src-tauri/src"] {
        let dir = root.join(sub);
        if dir.is_dir() {
            for entry in walkdir::WalkDir::new(&dir).into_iter().filter_map(|e| e.ok()) {
                if entry.file_type().is_file() {
                    files.push(entry.path().to_path_buf());
                }
            }
        }
    }
    for manifest in ["package.json", "src-tauri/Cargo.toml", "src-tauri/tauri.conf.json"] {
        let p = root.join(manifest);
        if p.is_file() {
            files.push(p);
        }
    }
    files.sort();

    let mut hasher = Sha256::new();
    for f in files {
        let bytes = std::fs::read(&f).map_err(|e| format!("Leyendo '{}': {e}", f.display()))?;
        hasher.update(&bytes);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn stored_hash_path() -> PathBuf {
    sidecar::data_dir().join(HASH_FILE)
}

#[tauri::command]
pub fn check_for_dev_changes(dev_folder: String) -> Result<bool, String> {
    let current = compute_source_hash(&dev_folder)?;
    let stored = std::fs::read_to_string(stored_hash_path()).unwrap_or_default();
    Ok(current.trim() != stored.trim())
}

#[tauri::command]
pub fn run_dev_build_and_relaunch(app: AppHandle, dev_folder: String) -> Result<(), String> {
    let status = std::process::Command::new("npm")
        .args(["run", "tauri", "build", "--", "--no-bundle"])
        .current_dir(&dev_folder)
        .status()
        .map_err(|e| format!("No se pudo ejecutar npm: {e}"))?;
    if !status.success() {
        return Err("La build falló — revisá la terminal donde corre la app para ver el error de compilación.".into());
    }

    let new_hash = compute_source_hash(&dev_folder)?;
    std::fs::write(stored_hash_path(), &new_hash).map_err(|e| e.to_string())?;

    let binary = PathBuf::from(&dev_folder).join("src-tauri/target/release/explorador");
    if !binary.is_file() {
        return Err(format!("La build terminó pero no encontré el binario en {}", binary.display()));
    }
    std::process::Command::new(&binary)
        .spawn()
        .map_err(|e| format!("La build compiló pero no pude relanzar: {e}"))?;

    // Le da tiempo a la respuesta de este comando de llegar al frontend
    // (para que pueda mostrar "reiniciando…") antes de que el proceso
    // actual muera de golpe.
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(400));
        handle.exit(0);
    });
    Ok(())
}
