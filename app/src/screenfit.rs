//! Que ninguna ventana nazca más grande que la pantalla donde se abre.

use gtk::gdk;
use gtk::prelude::*;
use relm4::gtk;

/// Lo que ocupan, como mucho, paneles y barra de título: GTK 4 da el tamaño del
/// monitor, no el área libre.
const MARGIN: (i32, i32) = (16, 72);

/// Recorta un tamaño a un monitor, sin bajar de 200 px.
fn clamp(size: (i32, i32), monitor: (i32, i32)) -> (i32, i32) {
    (size.0.min((monitor.0 - MARGIN.0).max(200)), size.1.min((monitor.1 - MARGIN.1).max(200)))
}

fn geometry(m: &gdk::Monitor) -> (i32, i32) {
    let g = m.geometry();
    (g.width(), g.height())
}

/// Tamaño de una ventana secundaria según el monitor de su ventana principal;
/// sin ella (arranque), según el monitor más grande.
pub fn size(parent: Option<&gtk::Window>, w: i32, h: i32) -> (i32, i32) {
    let Some(display) = gdk::Display::default() else { return (w, h) };
    let own = parent.and_then(|p| p.surface()).and_then(|s| display.monitor_at_surface(&s));
    let area = own.map(|m| geometry(&m)).or_else(|| {
        let all = display.monitors();
        (0..all.n_items()).filter_map(|i| all.item(i).and_downcast::<gdk::Monitor>()).map(|m| geometry(&m)).max_by_key(|g| g.0 as i64 * g.1 as i64)
    });
    area.map_or((w, h), |a| clamp((w, h), a))
}

/// Recorta el tamaño inicial de una ventana ya construida.
pub fn fit(win: &gtk::Window) {
    let (w, h) = win.default_size();
    let (fw, fh) = size(win.transient_for().as_ref(), w, h);
    if (fw, fh) != (w, h) {
        win.set_default_size(fw, fh);
    }
}

/// La ventana principal puede haber caído en un monitor más pequeño que aquel
/// donde se guardó su tamaño: eso solo se sabe cuando ya está en pantalla.
pub fn watch(win: &gtk::Window) {
    win.connect_map(|win| {
        let Some(surface) = win.surface() else { return };
        let win = win.downgrade();
        let done = std::cell::Cell::new(false);
        surface.connect_enter_monitor(move |_, m| {
            let Some(win) = win.upgrade() else { return };
            if done.replace(true) || win.is_maximized() || win.is_fullscreen() {
                return;
            }
            let now = win.default_size();
            let fit = clamp(now, geometry(m));
            if fit != now {
                win.set_default_size(fit.0, fit.1);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::clamp;

    #[test]
    fn cabe_en_la_pantalla() {
        for m in [(1366, 768), (1280, 720), (1024, 768), (910, 512)] {
            let (w, h) = clamp((1900, 1200), m);
            assert!(w < m.0 && h < m.1, "{m:?}");
        }
        assert_eq!(clamp((1000, 640), (1920, 1080)), (1000, 640));
    }
}
