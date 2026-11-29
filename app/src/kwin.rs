//! Pequeños pedidos a KWin (Plasma) que una app Wayland no puede hacer sola: traer una ventana
//! al frente cuando nadie le pasó una ficha de activación, o ponerla donde está el cursor (al
//! sacar una pestaña a una ventana nueva). Se hace con un script de KWin cargado por D-Bus; en
//! otro escritorio las llamadas fallan en silencio y no pasa nada.

use gtk::gio;
use gtk::glib::{self, prelude::*};
use std::sync::atomic::{AtomicU32, Ordering};

fn call(conn: &gio::DBusConnection, path: &str, iface: &str, method: &str, args: Option<&glib::Variant>) -> Option<glib::Variant> {
    conn.call_sync(Some("org.kde.KWin"), path, iface, method, args, None, gio::DBusCallFlags::NO_AUTO_START, 1500, gio::Cancellable::NONE).ok()
}

/// Texto como literal de JavaScript (los títulos llevan nombres de carpeta: pueden traer comillas).
fn js_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Elige la ventana propia con ese título (la más nueva; con `prefer_active`, la activa si es una
/// de ellas) y la activa; con `at_cursor` además la mueve para que la zona de las pestañas quede
/// bajo el puntero, sin salirse de la pantalla.
fn script(pid: u32, title: &str, at_cursor: bool, prefer_active: bool) -> String {
    let place = if at_cursor {
        "var p = workspace.cursorPos, g = pick.frameGeometry;
    var out = workspace.screenAt ? workspace.screenAt(p) : null;
    var area = out ? out.geometry : workspace.virtualScreenGeometry;
    if (pick.setMaximize) { pick.setMaximize(false, false); }
    var x = Math.max(area.x, Math.min(p.x - 140, area.x + area.width - g.width));
    var y = Math.max(area.y, Math.min(p.y - 22, area.y + area.height - g.height));
    pick.frameGeometry = { x: x, y: y, width: g.width, height: g.height };"
    } else {
        ""
    };
    format!(
        "var all = (workspace.windowList ? workspace.windowList() : workspace.clientList())
    .filter(function (w) {{ return w.pid === {pid} && w.normalWindow; }});
var named = all.filter(function (w) {{ return w.caption === {title}; }});
var act = workspace.activeWindow;
var pick = ({prefer_active} && named.indexOf(act) >= 0) ? act : (named.length ? named : all).pop();
if (pick) {{
    {place}
    pick.minimized = false;
    workspace.activeWindow = pick;
}}
",
        title = js_string(title),
    )
}

fn run(code: String) {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let name = format!("waypoint-explorer-{}-{n}", std::process::id());
    std::thread::spawn(move || {
        let Ok(conn) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else { return };
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let file = dir.join(format!("{name}.js"));
        if std::fs::write(&file, code).is_err() {
            return;
        }
        let path = file.to_string_lossy().to_string();
        let id = call(&conn, "/Scripting", "org.kde.kwin.Scripting", "loadScript", Some(&(path.as_str(), name.as_str()).to_variant()))
            .and_then(|r| r.child_value(0).get::<i32>());
        if let Some(id) = id.filter(|id| *id >= 0) {
            call(&conn, &format!("/Scripting/Script{id}"), "org.kde.kwin.Script", "run", None);
            std::thread::sleep(std::time::Duration::from_millis(500));
            call(&conn, "/Scripting", "org.kde.kwin.Scripting", "unloadScript", Some(&(name.as_str(),).to_variant()));
        }
        let _ = std::fs::remove_file(&file);
    });
}

/// Un momento después de mostrar la ventana: si no quedó activa le pide a KWin que la active; con
/// `at_cursor` además la mueve bajo el puntero (en ese caso se hace siempre).
pub fn bring_forward(window: &gtk::Window, at_cursor: bool) {
    schedule(window, at_cursor, false);
}

/// Lleva bajo el puntero una ventana que ya estaba abierta (la que se estaba usando).
pub fn move_to_cursor(window: &gtk::Window) {
    schedule(window, true, true);
}

fn schedule(window: &gtk::Window, at_cursor: bool, prefer_active: bool) {
    use gtk::prelude::GtkWindowExt;
    let delay = if at_cursor { 220 } else { 450 };
    let weak = window.downgrade();
    glib::timeout_add_local_once(std::time::Duration::from_millis(delay), move || {
        let Some(w) = weak.upgrade() else { return };
        if !at_cursor && w.is_active() {
            return;
        }
        let title = w.title().map(|t| t.to_string()).unwrap_or_default();
        run(script(std::process::id(), &title, at_cursor, prefer_active));
    });
}

/// Las ventanas que cuelgan de otra (Preferencias, Propiedades, vista previa...) no van como
/// entrada aparte en la barra de tareas. Plasma ya las esconde, pero otras barras (shells propios
/// sobre KWin) solo miran esta marca. Llamar una vez, antes de abrir ninguna.
pub fn keep_dialogs_off_taskbar() {
    use gtk::prelude::{Cast, GtkWindowExt, ListModelExt, WidgetExt};
    let windows = gtk::Window::toplevels();
    windows.connect_items_changed(|list, position, _, added| {
        for i in position..position + added {
            let Some(window) = list.item(i).and_then(|o| o.downcast::<gtk::Window>().ok()) else { continue };
            window.connect_map(|w| {
                if w.transient_for().is_some() {
                    // Recién cuando KWin ya la conoce.
                    glib::timeout_add_local_once(std::time::Duration::from_millis(120), || {
                        run(format!(
                            "(workspace.windowList ? workspace.windowList() : workspace.clientList())
    .filter(function (w) {{ return w.pid === {} && w.transient; }})
    .forEach(function (w) {{ w.skipTaskbar = true; }});
",
                            std::process::id()
                        ));
                    });
                }
            });
        }
    });
    // La lista tiene que seguir viva mientras la app: si se suelta, deja de avisar.
    std::mem::forget(windows);
}

#[cfg(test)]
mod tests {
    #[test]
    fn titulos_con_comillas_no_rompen_el_script() {
        assert_eq!(super::js_string("a\"b\\c\nd"), "\"a\\\"b\\\\c\\u000ad\"");
    }
}
