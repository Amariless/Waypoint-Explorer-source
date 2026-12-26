// Auto-refresh: cuando algo cambia en la carpeta que se está mostrando (se agrega, borra o
// renombra algo desde afuera, por ejemplo una descarga que termina), quien pidió la vigilancia se
// entera y puede recargar el listado solo.
//
// Cada panel de cada ventana guarda SU propia vigilancia: con una sola compartida, abrir una
// segunda ventana (o entrar a la Papelera en una) dejaba a las demás sin actualizarse.

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

/// Vigilancia de una carpeta. Se deja de vigilar al soltarla.
pub struct DirWatch {
    _watcher: RecommendedWatcher,
}

pub fn watch_dir(path: String, on_changed: impl Fn(String) + Send + 'static) -> Result<DirWatch, String> {
    let watch_path = path.clone();
    let mut watcher: RecommendedWatcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if res.is_ok() {
            on_changed(watch_path.clone());
        }
    })
    .map_err(|e| e.to_string())?;
    watcher.watch(std::path::Path::new(&path), RecursiveMode::NonRecursive).map_err(|e| e.to_string())?;
    Ok(DirWatch { _watcher: watcher })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    #[test]
    fn dos_vigilancias_no_se_pisan() {
        let base = std::env::temp_dir().join(format!("wp-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (a, b) = (base.join("a"), base.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let (ta, ra) = channel();
        let (tb, rb) = channel();
        let _wa = watch_dir(a.to_string_lossy().to_string(), move |p| {
            let _ = ta.send(p);
        })
        .unwrap();
        let _wb = watch_dir(b.to_string_lossy().to_string(), move |p| {
            let _ = tb.send(p);
        })
        .unwrap();
        std::fs::write(a.join("x"), b"1").unwrap();
        std::fs::write(b.join("x"), b"1").unwrap();
        assert!(ra.recv_timeout(Duration::from_secs(5)).is_ok(), "la primera dejó de avisar");
        assert!(rb.recv_timeout(Duration::from_secs(5)).is_ok());
        let _ = std::fs::remove_dir_all(&base);
    }
}
