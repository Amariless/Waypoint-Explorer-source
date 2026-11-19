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

/// Núcleo compartido de los dos watchers — SIEMPRE recrea el watcher, aun
/// con la misma ruta. El early-return viejo ("ya observando esta carpeta")
/// conservaba el CLOSURE VIEJO para siempre: un consumidor que pidiera
/// watch de la misma carpeta con un callback nuevo (destino del mensaje
/// cambiado, panel re-creado...) quedaba pegado al callback anterior sin
/// enterarse. El costo de recrear es el mismo que ya paga cada navegación
/// (de hecho, cambiar de ruta YA recreaba y tiraba el watcher viejo — no
/// hay watcher leak por navegar, se reemplaza solo).
fn install_watcher(st: &Mutex<WatchState>, path: String, on_changed: impl Fn(String) + Send + 'static) -> Result<(), String> {
    let mut st = st.lock().unwrap_or_else(|e| e.into_inner());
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
    // Reemplazar el watcher viejo LO DROPEA (libera sus inotify watches).
    st.watcher = Some(watcher);
    st.path = Some(path);
    Ok(())
}

pub fn watch_dir(path: String, on_changed: impl Fn(String) + Send + 'static) -> Result<(), String> {
    install_watcher(state(), path, on_changed)
}

pub fn unwatch_dir() {
    let mut st = state().lock().unwrap_or_else(|e| e.into_inner());
    st.watcher = None;
    st.path = None;
}

// Pedido real (revisión a fondo): el panel de pantalla dividida nunca
// llamaba a watch_dir — el auto-refresh (agregás/borrás algo desde
// AFUERA de la app y la lista se actualiza sola) solo andaba en el panel
// principal. No alcanzaba con hacer que split_pane.rs llamara a
// watch_dir de arriba: ese es un ÚNICO watcher global — si el panel
// dividido lo hubiera llamado, cada vez que uno de los dos paneles
// navegara le robaría el watcher al otro (el que se watchea de último
// gana, el otro se queda sin auto-refresh en silencio). Estado paralelo
// separado, mismo mecanismo, para que los dos paneles puedan observar su
// propia carpeta a la vez sin pisarse.
fn state_secondary() -> &'static Mutex<WatchState> {
    static STATE: OnceLock<Mutex<WatchState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(WatchState { watcher: None, path: None }))
}

pub fn watch_dir_secondary(path: String, on_changed: impl Fn(String) + Send + 'static) -> Result<(), String> {
    install_watcher(state_secondary(), path, on_changed)
}

pub fn unwatch_dir_secondary() {
    let mut st = state_secondary().lock().unwrap_or_else(|e| e.into_inner());
    st.watcher = None;
    st.path = None;
}
