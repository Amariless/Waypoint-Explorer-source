// Auto-refresh: cuando algo cambia en la carpeta que se está mostrando
// (se agrega/borra/renombra un archivo desde afuera de la app, por ej. una
// descarga terminando), el frontend recibe un evento y puede recargar el
// listado solo, sin que el usuario tenga que apretar F5.

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter};

struct WatchState {
    watcher: Option<RecommendedWatcher>,
    path: Option<String>,
}

fn state() -> &'static Mutex<WatchState> {
    static STATE: OnceLock<Mutex<WatchState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(WatchState { watcher: None, path: None }))
}

#[tauri::command]
pub fn watch_dir(app: AppHandle, path: String) -> Result<(), String> {
    let mut st = state().lock().unwrap();
    if st.path.as_deref() == Some(path.as_str()) {
        return Ok(()); // ya observando esta carpeta
    }
    let handle = app.clone();
    let watch_path = path.clone();
    let mut watcher: RecommendedWatcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if res.is_ok() {
            let _ = handle.emit("dir-changed", watch_path.clone());
        }
    })
    .map_err(|e| e.to_string())?;
    watcher
        .watch(std::path::Path::new(&path), RecursiveMode::NonRecursive)
        .map_err(|e| e.to_string())?;
    st.watcher = Some(watcher);
    st.path = Some(path);
    Ok(())
}

#[tauri::command]
pub fn unwatch_dir() {
    let mut st = state().lock().unwrap();
    st.watcher = None;
    st.path = None;
}
