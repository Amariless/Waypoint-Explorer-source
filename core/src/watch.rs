// Auto-refresh: cuando algo cambia en la carpeta que se está mostrando
// (se agrega/borra/renombra un archivo desde afuera de la app, por ej. una
// descarga terminando), quien nos haya llamado se entera y puede recargar
// el listado solo, sin que el usuario tenga que apretar F5.
//
// Único módulo de esta tanda que no es una copia mecánica del original de
// src-tauri: la versión Tauri le mandaba el evento al frontend con
// `app.emit("dir-changed", ...)` (AppHandle, específico de Tauri). Acá
// `watch_dir` recibe un callback genérico en vez de un AppHandle — quien
// arme la UI real (relm4) le puede pasar un sender de su propio canal de
// mensajes sin que este módulo necesite saber que relm4 existe.

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::sync::{Mutex, OnceLock};

struct WatchState {
    watcher: Option<RecommendedWatcher>,
    path: Option<String>,
}

fn state() -> &'static Mutex<WatchState> {
    static STATE: OnceLock<Mutex<WatchState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(WatchState { watcher: None, path: None }))
}

pub fn watch_dir(path: String, on_changed: impl Fn(String) + Send + 'static) -> Result<(), String> {
    let mut st = state().lock().unwrap();
    if st.path.as_deref() == Some(path.as_str()) {
        return Ok(()); // ya observando esta carpeta
    }
    let watch_path = path.clone();
    let mut watcher: RecommendedWatcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if res.is_ok() {
            on_changed(watch_path.clone());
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

pub fn unwatch_dir() {
    let mut st = state().lock().unwrap();
    st.watcher = None;
    st.path = None;
}
