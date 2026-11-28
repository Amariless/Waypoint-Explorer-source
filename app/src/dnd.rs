// Arrastrar y soltar entre filas, barra lateral, pestañas y panel dividido.
//
// El payload interno es un String con las rutas separadas por saltos de
// línea. Si el usuario tenía Ctrl apretado al EMPEZAR el arrastre, el
// payload lleva el prefijo `COPY_PREFIX` y el soltar COPIA en vez de mover.
//
// Por qué se lleva en el payload y no en la acción de GDK: la negociación
// automática de acciones de GTK4 elegía COPY por defecto aun sin Ctrl (bug
// real ya pisado), así que los destinos siguen aceptando solo MOVE y la
// intención de copiar viaja con los datos. Limitación: el modificador se lee
// al empezar el arrastre; apretar Ctrl a mitad de camino no cambia nada.
use waypoint_core::{archive, fs_ops};
use gtk::prelude::*;
use gtk::{gdk, glib};

pub const COPY_PREFIX: &str = "waypoint-copy:";
/// Marca al principio de CADA ruta cuando se arrastra con Ctrl+Mayús: soltar crea enlaces simbólicos en vez de copiar o mover.
pub const LINK_MARK: &str = "\u{1}link:";

/// Marca las rutas para que el soltar cree enlaces simbólicos.
pub fn mark_links(paths: &[String]) -> Vec<String> {
    paths.iter().map(|p| format!("{LINK_MARK}{p}")).collect()
}

/// Payload de arrastre de una PESTAÑA: `waypoint-tab:<ventana>:<índice>:<nonce>:<ruta>`.
pub const TAB_PREFIX: &str = "waypoint-tab:";
/// Tipo de contenido propio de las pestañas arrastradas (no es texto: el escritorio no lo acepta).
pub const TAB_MIME: &str = "application/x-waypoint-tab";

pub fn tab_payload(window: u64, idx: usize, nonce: &str, path: &str) -> String {
    format!("{TAB_PREFIX}{window}:{idx}:{nonce}:{path}")
}

/// Identificador de una ventana, distinto aun entre ventanas del mismo proceso.
pub fn new_window_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    (u64::from(std::process::id()) << 20) | NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

pub fn is_tab_payload(raw: &str) -> bool {
    raw.starts_with(TAB_PREFIX)
}

/// (ventana de origen, índice de la pestaña, nonce, ruta) de un payload de pestaña.
pub fn parse_tab(raw: &str) -> Option<(u64, usize, String, String)> {
    let rest = raw.strip_prefix(TAB_PREFIX)?;
    let mut it = rest.splitn(4, ':');
    let window = it.next()?.parse().ok()?;
    let idx = it.next()?.parse().ok()?;
    let nonce = it.next()?.to_string();
    let path = it.next()?.to_string();
    Some((window, idx, nonce, path))
}

/// Archivo que la ventana DESTINO crea al aceptar una pestaña de otra ventana:
/// es la forma de avisarle a la ventana de origen que puede cerrarla (los
/// procesos son independientes y GDK no informa de forma confiable si
/// alguien aceptó la soltada).
pub fn tab_accept_marker(nonce: &str) -> std::path::PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join(format!("waypoint-tab-{nonce}.ok"))
}

pub fn new_nonce() -> String {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_micros().to_string()).unwrap_or_else(|_| "0".to_string())
}

/// Payload propio de un arrastre de archivos de ESTA app. Es un tipo sin
/// serializador a propósito: dentro de la app viaja tal cual, y las apps de
/// afuera no ven ningún texto raro (solo la lista de archivos, text/uri-list).
#[derive(Clone, Debug, gtk::glib::Boxed)]
#[boxed_type(name = "WaypointDragFiles")]
pub struct DragFiles(pub String);

/// Valor para el ContentProvider del arrastre (rutas por línea, con la
/// intención de copiar si Ctrl estaba apretado al empezar).
pub fn drag_value(payload: String, copy: bool) -> glib::Value {
    DragFiles(tag(payload, copy)).to_value()
}

/// Tipos que aceptan los destinos de archivos: el payload propio y una lista
/// de archivos de AFUERA (escritorio, otra app: text/uri-list).
pub fn drop_types() -> &'static [glib::Type] {
    static TYPES: std::sync::OnceLock<[glib::Type; 2]> = std::sync::OnceLock::new();
    TYPES.get_or_init(|| [DragFiles::static_type(), gdk::FileList::static_type()])
}

/// Igual, más texto: la barra lateral también recibe marcadores arrastrados
/// (un String con prefijo propio) para reordenarlos.
pub fn drop_types_with_text() -> &'static [glib::Type] {
    static TYPES: std::sync::OnceLock<[glib::Type; 3]> = std::sync::OnceLock::new();
    TYPES.get_or_init(|| [DragFiles::static_type(), gdk::FileList::static_type(), glib::Type::STRING])
}

/// Payload (formato interno de este módulo) de lo que se soltó: el String
/// propio tal cual, o una lista de archivos de afuera convertida. Una lista
/// de afuera se MUEVE (como en Dolphin dentro del mismo disco) y se COPIA si hay
/// Ctrl apretado al soltar. Rutas no locales (http, etc.) se ignoran.
pub fn payload_from_value(value: &glib::Value) -> Option<String> {
    if let Ok(d) = value.get::<DragFiles>() {
        return Some(d.0);
    }
    if let Ok(s) = value.get::<String>() {
        return Some(s);
    }
    let list = value.get::<gdk::FileList>().ok()?;
    let paths: Vec<String> = list.files().iter().filter_map(|f| f.path()).map(|p| p.to_string_lossy().to_string()).collect();
    if paths.is_empty() {
        return None;
    }
    // No sirve mirar target.current_drop().actions(): GDK solo informa la acción ya
    // negociada (COPY por defecto), no lo que el origen soporta de verdad.
    let ctrl = gdk::Display::default()
        .and_then(|d| d.default_seat())
        .and_then(|s| s.keyboard())
        .is_some_and(|k| k.modifier_state().contains(gdk::ModifierType::CONTROL_MASK));
    Some(tag(paths.join("\n"), ctrl))
}

/// Desplazamiento automático: mientras se arrastra algo y el puntero está
/// cerca del borde de arriba o de abajo del `ScrolledWindow`, la lista se
/// desplaza sola (más rápido cuanto más cerca del borde). Sin esto no se
/// puede soltar un archivo sobre una carpeta que está fuera de la pantalla.
pub fn install_autoscroll(sw: &gtk::ScrolledWindow) {
    use std::cell::Cell;
    use std::rc::Rc;
    const ZONE: f64 = 56.0;
    const MAX_SPEED: f64 = 900.0; // px por segundo en el borde mismo
    let pointer_y: Rc<Cell<Option<f64>>> = Rc::new(Cell::new(None));
    let running = Rc::new(Cell::new(false));

    let motion = gtk::DropControllerMotion::new();
    // Capture: lo ve antes que los destinos de las filas (que son más específicos).
    motion.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let pointer_y = pointer_y.clone();
        let running = running.clone();
        let sw_weak = sw.downgrade();
        motion.connect_motion(move |_, _, y| {
            pointer_y.set(Some(y));
            if running.get() {
                return;
            }
            let Some(sw) = sw_weak.upgrade() else { return };
            running.set(true);
            let pointer_y = pointer_y.clone();
            let running = running.clone();
            let last = Cell::new(0i64);
            sw.add_tick_callback(move |sw, clock| {
                let Some(y) = pointer_y.get() else {
                    running.set(false);
                    return glib::ControlFlow::Break;
                };
                let now = clock.frame_time();
                let dt = if last.get() == 0 { 0.016 } else { ((now - last.get()) as f64 / 1_000_000.0).min(0.1) };
                last.set(now);
                let h = sw.height() as f64;
                let push = if y < ZONE {
                    -(ZONE - y.max(0.0)) / ZONE
                } else if y > h - ZONE {
                    (y.min(h) - (h - ZONE)) / ZONE
                } else {
                    0.0
                };
                if push != 0.0 {
                    let adj = sw.vadjustment();
                    let max = (adj.upper() - adj.page_size()).max(adj.lower());
                    adj.set_value((adj.value() + push * MAX_SPEED * dt).clamp(adj.lower(), max));
                }
                glib::ControlFlow::Continue
            });
        });
    }
    {
        let pointer_y = pointer_y.clone();
        motion.connect_leave(move |_| pointer_y.set(None));
    }
    sw.add_controller(motion);
}

/// ¿Lo soltado viene de AFUERA (escritorio, otra app) y no es el payload propio?
pub fn is_external(value: &glib::Value) -> bool {
    value.get::<DragFiles>().is_err() && value.get::<String>().is_err()
}

/// Si lo soltado viene de afuera, SIN Ctrl y la preferencia está prendida,
/// pregunta "Mover aquí / Copiar aquí / Cancelar" (como Dolphin) y recién
/// entonces llama a `then` con el payload ya marcado como mover o copiar.
/// En los demás casos `then` corre al instante con el payload tal cual.
/// `widget` es cualquier widget de la ventana (para colgar el diálogo).
pub fn with_choice(widget: Option<gtk::Widget>, external: bool, payload: String, dest_name: &str, then: impl FnOnce(String) + 'static) {
    let ctrl = payload.starts_with(COPY_PREFIX);
    if !external || ctrl || !crate::preferences::load().ask_on_external_drop {
        then(payload);
        return;
    }
    let (paths, _) = parse(&payload);
    let what = match paths.as_slice() {
        [one] => format!("'{}'", std::path::Path::new(one).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()),
        many => format!("{} elementos", many.len()),
    };
    let window = widget.and_then(|w| w.root()).and_then(|r| r.downcast::<gtk::Window>().ok());
    let dialog = gtk::AlertDialog::builder()
        .message(crate::i18n::tr_dyn(&format!("¿Qué hacer con {what}?")))
        .detail(crate::i18n::tr_dyn(&format!("Viene de otra aplicación. Destino: {dest_name}")))
        .buttons([crate::i18n::tr("Mover aquí"), crate::i18n::tr("Copiar aquí"), crate::i18n::tr("Cancelar")])
        .cancel_button(2)
        .default_button(0)
        .modal(true)
        .build();
    dialog.choose(window.as_ref(), gtk::gio::Cancellable::NONE, move |res| match res {
        Ok(0) => then(tag(payload, false)),
        Ok(1) => then(tag(payload, true)),
        _ => {}
    });
}

pub fn tag(payload: String, copy: bool) -> String {
    if copy {
        format!("{COPY_PREFIX}{payload}")
    } else {
        payload
    }
}

/// (rutas, ¿copiar?) a partir del payload recibido en un soltar.
pub fn parse(raw: &str) -> (Vec<String>, bool) {
    // Una pestaña arrastrada no son archivos: ningún destino de archivos la usa.
    if is_tab_payload(raw) {
        return (Vec::new(), false);
    }
    let (body, copy) = match raw.strip_prefix(COPY_PREFIX) {
        Some(rest) => (rest, true),
        None => (raw, false),
    };
    (body.split('\n').map(str::to_string).collect(), copy)
}

/// Qué pasó con un mover/copiar: sirve para poder deshacerlo.
#[derive(Debug, Clone)]
pub enum Done {
    Nothing,
    /// (ruta original, dónde quedó)
    Moved(Vec<(String, String)>),
    /// (ruta original, copia creada)
    Copied(Vec<(String, String)>),
}

/// Mueve o copia `paths` a `dest`. Copiar solo aplica entre carpetas reales
/// (adentro de comprimidos se sigue usando la lógica de move_paths_smart, que
/// extrae/agrega según el caso).
pub fn transfer(paths: Vec<String>, dest: String, copy: bool) -> Result<(), String> {
    transfer_undoable(paths, dest, copy).map(|_| ())
}

/// Igual que `transfer`, pero devuelve lo que hizo (para Ctrl+Z).
pub fn transfer_undoable(paths: Vec<String>, dest: String, copy: bool) -> Result<Done, String> {
    // Arrastre con Ctrl+Mayús: enlaces simbólicos (el deshacer los quita como a una copia).
    if !paths.is_empty() && paths.iter().all(|p| p.starts_with(LINK_MARK)) {
        let mut made = Vec::new();
        for p in &paths {
            let src = p.trim_start_matches(LINK_MARK);
            let name = std::path::Path::new(src).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            let target = fs_ops::fresh_path(&std::path::Path::new(&dest).join(format!("{name}")));
            std::os::unix::fs::symlink(src, &target).map_err(|e| format!("No se pudo crear el enlace: {e}"))?;
            made.push((src.to_string(), target.to_string_lossy().to_string()));
        }
        return Ok(if made.is_empty() { Done::Nothing } else { Done::Copied(made) });
    }
    // Soltar en la misma carpeta donde ya están no hace nada (ni mover ni copiar).
    let paths: Vec<String> = paths.into_iter().filter(|p| std::path::Path::new(p).parent() != Some(std::path::Path::new(&dest))).collect();
    if paths.is_empty() {
        return Ok(Done::Nothing);
    }
    let all_real = archive::parse_virtual_path(&dest).is_none() && paths.iter().all(|p| archive::parse_virtual_path(p).is_none());
    if all_real {
        let plan_mode = fs_ops::ConflictMode::AutoRename;
        if copy {
            let plan = paths.into_iter().map(|p| (p, plan_mode)).collect();
            return fs_ops::copy_paths_plan(plan, dest, None).map(Done::Copied);
        }
        return fs_ops::move_paths(paths, dest, plan_mode).map(Done::Moved);
    }
    archive::move_paths_smart(paths, dest).map(|()| Done::Nothing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_payload_roundtrip_and_is_not_files() {
        let raw = tab_payload(42, 3, "999", "/home/a:b/c");
        assert!(is_tab_payload(&raw));
        assert_eq!(parse_tab(&raw), Some((42, 3, "999".to_string(), "/home/a:b/c".to_string())));
        assert_eq!(parse(&raw), (Vec::new(), false));
    }

    #[test]
    fn roundtrip_plain_and_copy() {
        assert_eq!(parse("/a/b\n/a/c"), (vec!["/a/b".to_string(), "/a/c".to_string()], false));
        let tagged = tag("/a/b\n/a/c".to_string(), true);
        assert_eq!(parse(&tagged), (vec!["/a/b".to_string(), "/a/c".to_string()], true));
    }
}
