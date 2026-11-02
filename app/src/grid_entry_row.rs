// Misma idea que entry_row.rs pero para la vista de grilla (Gtk::FlowBox
// en vez de Gtk::ListBox): ícono grande arriba, nombre centrado abajo. La
// activación (doble clic) y el clic derecho se manejan en el FlowBox del
// padre (main.rs), igual que ya se hace para la lista — mismo patrón,
// mismo motivo (mapear posición → índice → EntryMeta desde afuera).
use crate::entry_row::EntryInit;
use waypoint_core::fs_ops::EntryMeta;
use gtk::prelude::*;
use relm4::factory::{DynamicIndex, FactoryComponent, FactorySender};
use relm4::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// Ancho del nombre en la grilla, en CARACTERES EXACTOS (width_chars, no
/// max_width_chars — ver el comentario en el Label del nombre): fija el
/// bloque de texto sin importar cuánto se estire la celda. Calza con el
/// ancho mínimo de celda ((icon+64).max(112) − 16px de padding de
/// .grid-entry-cell) para no empujar la celda más ancha que su mínimo.
const GRID_NAME_CHARS: i32 = 14;

pub struct GridEntryRow {
    pub entry: EntryMeta,
    icon_file: Option<String>,
    secondary_count: usize,
    icon_size: i32,
    // Ver el mismo campo/comentario en entry_row.rs ("clic vs arrastre
    // sobre una selección múltiple").
    press_pos: Rc<Cell<Option<(f64, f64)>>>,
    /// Press con Ctrl: el alternar se hace al soltar (ver entry_row.rs).
    ctrl_press: Rc<Cell<Option<(f64, f64)>>>,
    // Clic PLANO (sin modificadores) que puede seleccionar/deseleccionar al
    // soltar — el manejo nativo de clic del FlowBox está BLOQUEADO (ver el
    // EventControllerLegacy en main.rs), así que la selección del clic
    // simple la hace esta fila acá. None = el press no fue un clic plano
    // seleccionable (fue Ctrl/Shift, o ya se resolvió).
    plain_press: Rc<Cell<Option<(f64, f64)>>>,
    // Puente del desarme de la goma nativa — ver el comentario del campo en
    // EntryInit (entry_row.rs) y el `mode_defuser` en main.rs.
    grid_press_backup: Rc<std::cell::RefCell<Vec<String>>>,
    cut: bool,
    // Fondo de color según el tipo de archivo detrás del ícono — ver
    // entry_row::icon_chip_class (mismo criterio, no reimplementado acá).
    icon_chip_class: &'static str,
    // Ver el mismo campo/comentario en entry_row.rs — ancla de Shift+clic.
    selection_anchor: Rc<Cell<Option<i32>>>,
    // Ver el mismo campo/comentario en entry_row.rs — foto de la
    // selección tomada en el press, para que el DragSource no dependa
    // de reclamar/denegar gestos con el GestureClick hermano.
    press_selection: Rc<std::cell::RefCell<Option<Rc<str>>>>,
}

/// Restaura el modo MULTIPLE del FlowBox de la grilla y re-selecciona lo
/// guardado por el `mode_defuser` de main.rs (el pase a SINGLE al presionar
/// LIMPIA las marcas — gtkflowbox.c). Llamar ANTES de cualquier lógica
/// propia de selección: lo llama la celda en su pressed, y el GestureDrag de
/// la envoltura en su update y su end.
pub fn restore_grid_selection(flow: &gtk::FlowBox, backup: &Rc<std::cell::RefCell<Vec<String>>>) {
    flow.set_selection_mode(gtk::SelectionMode::Multiple);
    let saved = std::mem::take(&mut *backup.borrow_mut());
    if saved.is_empty() {
        return;
    }
    let mut next = flow.first_child();
    while let Some(c) = next {
        next = c.next_sibling();
        if let Some(child) = c.downcast_ref::<gtk::FlowBoxChild>() {
            if let Some(inner) = child.child() {
                if saved.iter().any(|p| p == inner.widget_name().as_str()) {
                    flow.select_child(child);
                }
            }
        }
    }
}

/// Igual que su equivalente en entry_row.rs (mismo motivo, mismo truco de
/// guardar la ruta en `widget_name`) pero para FlowBox/FlowBoxChild en vez
/// de ListBox/ListBoxRow — hacía FALTA esta versión: bug real reportado
/// "el arrastrar de archivos no funciona en lo absoluto" resultó ser que
/// la vista de GRILLA nunca tuvo ningún DragSource, ni siquiera para un
/// solo archivo — dragear desde ahí no hacía NADA pase lo que pase del
/// otro lado (barra lateral, otra carpeta, pantalla dividida...).
fn selected_paths_if_multi(child_box: &gtk::Widget) -> Option<String> {
    let child = child_box.parent()?; // GtkFlowBoxChild que relm4 arma solo alrededor de este Box
    let flow = child.parent()?.downcast::<gtk::FlowBox>().ok()?;
    let selected = flow.selected_children();
    if selected.len() < 2 {
        return None;
    }
    let my_name = child_box.widget_name();
    let is_mine_selected = selected.iter().any(|c| c.child().map(|w| w.widget_name() == my_name).unwrap_or(false));
    if !is_mine_selected {
        return None;
    }
    let paths: Vec<String> = selected.iter().filter_map(|c| c.child().map(|w| w.widget_name().to_string())).collect();
    Some(paths.join("\n"))
}

/// Mismo motivo que EntryRowOutput en entry_row.rs.
#[derive(Debug)]
pub enum GridEntryRowOutput {
    Refresh,
    Error(String),
    // Doble clic sobre esta celda — la activación nativa del FlowBox
    // (child_activated) está bloqueada junto con el resto del manejo
    // nativo de botón 1 (ver el EventControllerLegacy en main.rs), así
    // que la detección de doble clic la hace el GestureClick de la celda
    // (n_press >= 2) y manda su ruta; main.rs la resuelve contra
    // self.groups.
    Activated(String),
}

fn fallback_icon_file(is_dir: bool) -> Option<String> {
    let display = gtk::gdk::Display::default()?;
    let theme = gtk::IconTheme::for_display(&display);
    let name = if is_dir { "folder" } else { "text-x-generic" };
    // 128, no 48 — mismo motivo que en fs_ops::build_entry: la grilla
    // llega hasta 128px con Ctrl+rueda, y pedir un tamaño chico de acá
    // se ve pixelado al agrandar.
    let paintable = theme.lookup_icon(name, &[], 128, 1, gtk::TextDirection::None, gtk::IconLookupFlags::empty());
    paintable.file()?.path().map(|p| p.to_string_lossy().to_string())
}

#[relm4::factory(pub)]
impl FactoryComponent for GridEntryRow {
    type Init = EntryInit;
    type Input = ();
    type Output = GridEntryRowOutput;
    type CommandOutput = ();
    type ParentWidget = gtk::FlowBox;

    view! {
        #[root]
        gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 4,
            // Padding por CSS (clase "grid-entry-cell" en main.rs), NO set_margin_all —
            // BUG REAL: con margin, ese anillo de 8px alrededor del ícono quedaba FUERA
            // del área de hit de este Box (el press tenía como target el GtkFlowBoxChild,
            // y los gestos de un descendiente nunca ven eventos apuntados a su ancestro),
            // así que arrastrar desde ahí no encontraba NINGÚN DragSource y ganaba la
            // goma elástica NATIVA de GtkFlowBox (que arranca incluso desde un hijo) —
            // de ahí el "modo de selección como web" al arrastrar cerca de un archivo.
            // El padding SÍ es parte del border-box. +16 en el ancho pedido para
            // compensar los 8px de cada lado que ahora van adentro (mismo tamaño
            // total de celda que antes).
            add_css_class: "grid-entry-cell",
            set_width_request: (self.icon_size + 64).max(112),
            // Bug real reportado: "si cambio el tamaño de la ventana,
            // los íconos se van a escalar con esta hasta que ya estén
            // todos visibles a la vez, debería ser un tamaño fijo".
            // Esa corrección se hizo con halign Start — pero Start deja una
            // FRANJA MUERTA a la derecha del contenido cuando el FlowBox
            // (homogeneous) le da a la celda más ancho del que este Box
            // pide: el press ahí tiene como target el GtkFlowBoxChild, los
            // gestos de este Box (DragSource/GestureClick) nunca se enteran
            // y gana la goma elástica NATIVA de GtkFlowBox — bug real de
            // vuelta: "arrastrar cerca de un archivo sigue seleccionando
            // varios con tono azul". Fill (el default) hace que este Box
            // cubra la celda ENTERA, y el escalado de íconos que motivó
            // Start ya no existe: el ícono vive dentro de la caja de tamaño
            // fijo del Overlay de más abajo (set_child con width/height
            // request = icon_size), que no crece aunque el Box se estire.
            set_halign: gtk::Align::Fill,
            // Ídem vertical: si la fila es más alta que esta celda (otra
            // celda con nombre más largo), que este Box cubra todo el alto
            // y no quede franja muerta abajo.
            set_valign: gtk::Align::Fill,
            set_tooltip_text: self.entry.note.as_deref(),
            // Atenuado si está marcado para "Cortar", o más suave si
            // está oculto y "Mostrar ocultos" lo dejó ver — ver el mismo
            // comentario en entry_row.rs.
            set_opacity: if self.cut {
                0.45
            } else if self.entry.dotfile_hidden || self.entry.app_hidden {
                0.55
            } else {
                1.0
            },
            // Mismo truco que entry_row.rs: guardar la ruta acá permite
            // reconstruir "qué está seleccionado" en selected_paths_if_multi
            // sin tener que preguntarle nada al modelo de relm4.
            set_widget_name: &self.entry.path,

            add_controller = gtk::DragSource {
                // Ver el mismo comentario en entry_row.rs — COPY además de
                // MOVE, así un destino EXTERNO (navegador, chat, subidor
                // web) que solo pide COPY no rechaza el drag en la
                // negociación. Y el contenido también incluye una
                // GdkFileList real (además del String interno de siempre)
                // para que ese destino externo tenga algo que efectivamente
                // pueda leer — pedido real: "no puedo arrastrar archivos
                // desde el explorador a otra app".
                set_actions: gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY,
                connect_prepare[path = self.entry.path.clone(), press_selection = self.press_selection.clone()] => move |src, _, _| {
                    // Ver el comentario grande en entry_row.rs
                    // (press_selection) — usa la foto tomada en el press
                    // en vez de volver a preguntar en vivo.
                    let payload = press_selection
                        .borrow()
                        .clone()
                        .map(|s| s.to_string())
                        .or_else(|| src.widget().and_then(|w| selected_paths_if_multi(&w)))
                        .unwrap_or_else(|| path.clone());
                    // Ctrl apretado al empezar el arrastre = copiar (ver dnd.rs).
                    let ctrl = src.current_event_state().contains(gtk::gdk::ModifierType::CONTROL_MASK);
                    let internal = gtk::gdk::ContentProvider::for_value(&crate::dnd::drag_value(payload.clone(), ctrl));
                    let files: Vec<gtk::gio::File> = payload.lines().map(gtk::gio::File::for_path).collect();
                    if files.is_empty() {
                        return Some(internal);
                    }
                    let file_list = gtk::gdk::FileList::from_array(&files);
                    let external = gtk::gdk::ContentProvider::for_value(&file_list.to_value());
                    Some(gtk::gdk::ContentProvider::new_union(&[external, internal]))
                },
                // Ícono de arrastre = una copia visual EXACTA de este
                // mismo ítem tal cual se ve ahora (ícono real + texto, ya
                // al tamaño de zoom actual) — pedido real: "quiero que sea
                // una copia exacta visualmente del archivo en el estado
                // actual". gtk::WidgetPaintable pinta el widget vivo tal
                // cual está, no hace falta armar nada a mano.
                connect_drag_begin => move |src, _drag| {
                    let Some(widget) = src.widget() else { return };
                    let paintable = gtk::WidgetPaintable::new(Some(&widget));
                    src.set_icon(Some(&paintable), widget.width() / 2, widget.height() / 2);
                },
            },

            // Soltar un archivo arrastrado ENCIMA de este ítem lo mueve
            // adentro, si es una carpeta — ver el mismo DropTarget en
            // entry_row.rs.
            add_controller = gtk::DropTarget {
                // Solo MOVE — ver el comentario grande en entry_row.rs
                // (se intentó sumar COPY con Ctrl, pero GDK terminaba
                // eligiendo COPY como acción por defecto SIN Ctrl —
                // revertido hasta rastrear el modificador en vivo con un
                // mecanismo aparte).
                set_actions: gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY,
                // Ver el comentario grande en entry_row.rs — sin tipos
                // declarados, esta fila ni siquiera es candidata al
                // resaltado nativo de GTK si no es carpeta.
                set_types: if self.entry.is_dir { crate::dnd::drop_types() } else { &[] },
                // Ver el comentario grande en entry_row.rs — .drop-ok
                // (blanco fijo) se prende en el padre (GtkFlowBoxChild,
                // la "caja" entera), no en la Box de adentro.
                connect_enter => move |target, _, _| {
                    if let Some(child) = target.widget().and_then(|w| w.parent()) {
                        child.add_css_class("drop-ok");
                    }
                    gtk::gdk::DragAction::MOVE
                },
                connect_leave => move |target| {
                    if let Some(child) = target.widget().and_then(|w| w.parent()) {
                        child.remove_css_class("drop-ok");
                    }
                },
                connect_drop[sender, is_dir = self.entry.is_dir, dest = self.entry.path.clone()] => move |target, value, _, _| {
                    if let Some(child) = target.widget().and_then(|w| w.parent()) {
                        child.remove_css_class("drop-ok");
                    }
                    if !is_dir {
                        return false;
                    }
                    let external = crate::dnd::is_external(value);
                    let Some(dragged) = crate::dnd::payload_from_value(value) else { return false };
                    if crate::dnd::is_tab_payload(&dragged) {
                        return false;
                    }
                    let (paths, _) = crate::dnd::parse(&dragged);
                    if paths.iter().any(|p| p == &dest) {
                        return false;
                    }
                    // Ver el comentario grande en entry_row.rs — mismo
                    // patrón (aceptar YA, mover de verdad en un hilo
                    // aparte).
                    let s = sender.clone();
                    let dest_clone = dest.clone();
                    let dest_name = std::path::Path::new(&dest).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    crate::dnd::with_choice(target.widget(), external, dragged, &dest_name, move |dragged| {
                        let (paths, copy) = crate::dnd::parse(&dragged);
                        std::thread::spawn(move || match crate::dnd::transfer(paths, dest_clone, copy) {
                            Ok(()) => { let _ = s.output(GridEntryRowOutput::Refresh); }
                            Err(e) => { let _ = s.output(GridEntryRowOutput::Error(e)); }
                        });
                    });
                    true
                }
            },

            // Ver el mismo controlador/comentario grande en entry_row.rs
            // ("clic vs arrastre sobre una selección múltiple") — mismo
            // bug, mismo motivo, versión FlowBox/FlowBoxChild.
            //
            // Además de Ctrl/Shift/colapso, acá vive TAMBIÉN la selección
            // del clic simple y el doble clic: todo el manejo nativo de
            // botón 1 del FlowBox está BLOQUEADO (ver el
            // EventControllerLegacy en main.rs — la goma elástica nativa
            // reclamaba a los 32px sin el tope de 100ms que tiene
            // GtkDragSource, y un arrastre rápido desde el centro de un
            // ícono le ganaba la carrera saliendo la selección "web" en
            // vez de arrastrar el archivo).
            add_controller = gtk::GestureClick {
                set_button: 1,
                set_propagation_phase: gtk::PropagationPhase::Capture,
                connect_pressed[press_pos = self.press_pos.clone(), ctrl_press = self.ctrl_press.clone(), plain_press = self.plain_press.clone(), anchor = self.selection_anchor.clone(), press_selection = self.press_selection.clone(), grid_press_backup = self.grid_press_backup.clone(), sender, path = self.entry.path.clone()] => move |gesture, n_press, x, y| {
                    let Some(widget) = gesture.widget() else { return };
                    let Some(child) = widget.parent().and_then(|p| p.downcast::<gtk::FlowBoxChild>().ok()) else { return };
                    let Some(flow) = child.parent().and_then(|p| p.downcast::<gtk::FlowBox>().ok()) else { return };
                    // PRIMERO: restaurar modo+selección (el `mode_defuser` de
                    // main.rs pasó el FlowBox a SINGLE al presionar para
                    // que la goma nativa se autodeniegue; ese pase LIMPIA
                    // las marcas — se re-seleccionan desde el backup).
                    crate::grid_entry_row::restore_grid_selection(&flow, &grid_press_backup);
                    // Ver el comentario grande en entry_row.rs
                    // (press_selection) — lo primero que corre acá.
                    *press_selection.borrow_mut() = selected_paths_if_multi(&widget).map(|s| Rc::from(s.as_str()));
                    let modifiers = gesture.current_event_state();
                    let ctrl = modifiers.contains(gtk::gdk::ModifierType::CONTROL_MASK);
                    let shift = modifiers.contains(gtk::gdk::ModifierType::SHIFT_MASK);
                    let idx = child.index();
                    if n_press >= 2 && !ctrl && !shift {
                        // DOBLE CLIC — la detección es acá. RECLAMAMOS la
                        // secuencia: el gesto nativo de activación vive en
                        // el FlowBoxChild (ANCESTRO de este Box — el
                        // bloqueador Bubble de grid_widget no lo alcanza
                        // porque Bubble corre de adentro hacia afuera), y
                        // sin el claim ese gesto emitía TAMBIÉN su
                        // child_activated en el mismo doble clic: la
                        // imagen/juego/app se abría DOS veces (y con un
                        // triple clic, tres). Reclamar en nuestro handler
                        // (que corre primero, es descendiente) cancela el
                        // gesto del ancestro vía ::cancel.
                        gesture.set_state(gtk::EventSequenceState::Claimed);
                        plain_press.set(None);
                        press_pos.set(None);
                        let _ = sender.output(GridEntryRowOutput::Activated(path.clone()));
                        return;
                    }
                    // Ver el mismo comentario grande en entry_row.rs —
                    // mismo criterio, versión FlowBox/FlowBoxChild.
                    if ctrl {
                        // Alternar al SOLTAR (ver entry_row.rs): así Ctrl+arrastrar puede copiar.
                        ctrl_press.set(Some((x, y)));
                        press_pos.set(None);
                        plain_press.set(None);
                        anchor.set(Some(idx));
                        return;
                    }
                    if shift {
                        gesture.set_state(gtk::EventSequenceState::Claimed);
                        let from = anchor.get().unwrap_or(idx);
                        let (lo, hi) = if from <= idx { (from, idx) } else { (idx, from) };
                        flow.unselect_all();
                        for i in lo..=hi {
                            if let Some(c) = flow.child_at_index(i) {
                                flow.select_child(&c);
                            }
                        }
                        child.grab_focus();
                        press_pos.set(None);
                        plain_press.set(None);
                        return;
                    }
                    if child.is_selected() && flow.selected_children().len() > 1 {
                        // NO reclama el gesto — ver el comentario grande
                        // en entry_row.rs (mismo bug, mismo motivo: bug
                        // real reportado "no puedo arrastrar múltiples
                        // archivos").
                        plain_press.set(None);
                        press_pos.set(Some((x, y)));
                    } else {
                        press_pos.set(None);
                        // Clic plano seleccionable — la selección se aplica
                        // en connect_released (si no terminó siendo un
                        // arrastre), igual criterio que la nativa.
                        plain_press.set(Some((x, y)));
                        anchor.set(Some(idx));
                        // El manejo nativo también movía el FOCO de teclado
                        // al clickear (necesario para las flechas/type-ahead
                        // después) — sin él, hay que hacerlo a mano.
                        child.grab_focus();
                    }
                },
                connect_released[press_pos = self.press_pos.clone(), ctrl_press = self.ctrl_press.clone(), plain_press = self.plain_press.clone(), anchor = self.selection_anchor.clone()] => move |gesture, _, x, y| {
                    let Some(widget) = gesture.widget() else { return };
                    let Some(child) = widget.parent().and_then(|p| p.downcast::<gtk::FlowBoxChild>().ok()) else { return };
                    let Some(flow) = child.parent().and_then(|p| p.downcast::<gtk::FlowBox>().ok()) else { return };
                    if let Some((cx, cy)) = ctrl_press.take() {
                        if ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() < 4.0 {
                            gesture.set_state(gtk::EventSequenceState::Claimed);
                            if child.is_selected() {
                                flow.unselect_child(&child);
                            } else {
                                flow.select_child(&child);
                            }
                            child.grab_focus();
                            anchor.set(Some(child.index()));
                        }
                        return;
                    }
                    let moved_from = |(sx, sy): (f64, f64)| ((x - sx).powi(2) + (y - sy).powi(2)).sqrt();
                    // 1) Colapso de multi-selección: clic sin arrastre sobre
                    // una celda ya seleccionada dentro de una selección
                    // múltiple colapsa a esa sola.
                    if let Some((sx, sy)) = press_pos.get() {
                        press_pos.set(None);
                        if moved_from((sx, sy)) < 4.0 {
                            // Reclamar la secuencia ANTES de colapsar (a esta altura hubo clic, no
                            // drag: 4px < umbral del DragSource, no se le niega nada que importe).
                            gesture.set_state(gtk::EventSequenceState::Claimed);
                            flow.unselect_all();
                            flow.select_child(&child);
                            anchor.set(Some(child.index()));
                        }
                        return;
                    }
                    // 2) Clic PLANO — la selección la hace acá la celda (la
                    // nativa está bloqueada, ver el EventControllerLegacy en
                    // main.rs). Mismas semánticas que tenía GTK:
                    // soltar-sin-arrastre sobre una celda no seleccionada la
                    // selecciona sola (deseleccionando el resto), y sobre la
                    // ÚNICA seleccionada la deselecciona (toggle).
                    let Some((sx, sy)) = plain_press.get() else { return };
                    plain_press.set(None);
                    if moved_from((sx, sy)) >= 4.0 {
                        return; // fue un arrastre (el DragSource se encarga)
                    }
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                    // Un clic plano sobre la única celda seleccionada la DEJA
                    // seleccionada (como Dolphin/Nautilus): antes la apagaba, y se
                    // sentía como un clic "cancelado".
                    if !(child.is_selected() && flow.selected_children().len() == 1) {
                        flow.unselect_all();
                        flow.select_child(&child);
                    }
                    anchor.set(Some(child.index()));
                },
            },

            gtk::Box {
                // Ver el comentario grande en entry_row.rs: la clase de
                // color va en un Box normal, NO en el Overlay — GtkOverlay
                // no pinta fondo CSS propio (confirmado por captura de
                // pantalla, dos veces seguidas sin ningún cambio visible
                // pese a subir alpha/margen).
                add_css_class: self.icon_chip_class,
                set_width_request: self.icon_size,
                set_height_request: self.icon_size,
                set_halign: gtk::Align::Center,
                set_valign: gtk::Align::Center,

                gtk::Overlay {
                    // Fill, no Center — mismo arreglo que entry_row.rs:
                    // la Picture de adentro ya pedía Fill, pero este
                    // Overlay que la envuelve seguía en Center y se
                    // dimensionaba según el contenido de la Picture en
                    // vez de ocupar la caja fija de afuera entera.
                    set_halign: gtk::Align::Fill,
                    set_valign: gtk::Align::Fill,
                    // Bug real reportado (con captura): "las carpetas
                    // siguen siendo mucho más grandes... en modo grilla
                    // por el tamaño parecen desalineadas... corre el
                    // nombre más abajo". Causa real, confirmada con
                    // medidas reales: width_request/height_request en la
                    // Picture (ver más abajo) SOLO suben su MÍNIMO, GTK
                    // nunca los usa para TOPAR su NATURAL hacia abajo —
                    // el ícono de una carpeta (SVG escalable de Breeze)
                    // mide su tamaño NATURAL bien distinto al de un
                    // archivo (icono de mimetype, a veces solo
                    // disponible en un tamaño fijo más chico), y como
                    // nada topaba eso, GTK le daba a la Picture su
                    // tamaño natural COMPLETO — carpetas y archivos
                    // terminaban con celdas de tamaño distinto de
                    // verdad, no solo un problema visual.
                    //
                    // La Picture ahora es un hijo AGREGADO (add_overlay),
                    // no el 'set_child' principal del Overlay — un hijo
                    // agregado de gtk::Overlay NO participa en el
                    // cálculo de tamaño natural del Overlay (mismo
                    // mecanismo que ya usa esta app para el rectángulo de
                    // la goma elástica: por más grande/chico que sea, no
                    // le cambia el tamaño a nada de alrededor). El nuevo
                    // 'set_child' es una Box vacía con el tamaño fijo de
                    // verdad (icon_size) — sin contenido que la infle,
                    // ese es el único número que decide el tamaño real de
                    // la celda, sin importar la resolución real de cada
                    // ícono.
                    #[wrap(Some)]
                    set_child = &gtk::Box {
                        set_width_request: self.icon_size,
                        set_height_request: self.icon_size,
                    },
                    // Raíz del bug real de escalado (ver entry_row.rs
                    // para el detalle completo, con la doc de GTK4
                    // citada): Image::set_pixel_size no afecta íconos
                    // cargados por archivo, solo íconos por NOMBRE — el
                    // ícono nunca se achicaba de verdad. gtk::Picture con
                    // content-fit/can-shrink sí lo achica en serio a la
                    // hora de PINTAR — el problema de arriba era de
                    // LAYOUT, no de pintado, por eso hacían falta las dos
                    // correcciones juntas.
                    add_overlay = &gtk::Picture {
                        // Fill, no Center — mismo bug/arreglo que
                        // entry_row.rs: con Center el tamaño real
                        // dependía del contenido de cada imagen (pedido
                        // real: "las previews... inconsistentes en
                        // tamaño según su resolución").
                        set_halign: gtk::Align::Fill,
                        set_valign: gtk::Align::Fill,
                        // Mismo criterio que entry_row.rs — margen -10 en vez
                        // de -8, para que el chip de color de fondo se note.
                        set_width_request: (self.icon_size - 10).max(12),
                        set_height_request: (self.icon_size - 10).max(12),
                        set_content_fit: gtk::ContentFit::Contain,
                        set_can_shrink: true,
                        set_filename: self.icon_file.as_deref(),
                    },
                    // Mismo triangulito de "play" que entry_row.rs — ver
                    // el comentario grande ahí.
                    add_overlay = &gtk::Box {
                        add_css_class: "video-play-badge",
                        set_halign: gtk::Align::Center,
                        set_valign: gtk::Align::Center,
                        set_visible: self.entry.mime.as_deref().is_some_and(|m| m.starts_with("video/"))
                            && self.icon_file.as_deref().is_some_and(|p| p.contains("/thumbnails/")),

                        gtk::Image {
                            set_icon_name: Some("media-playback-start-symbolic"),
                            set_pixel_size: (self.icon_size / 3).max(12),
                        },
                    },
                    add_overlay = &gtk::Label {
                        set_label: &self.secondary_count.to_string(),
                        set_visible: self.secondary_count > 0,
                        set_halign: gtk::Align::End,
                        set_valign: gtk::Align::End,
                        add_css_class: "relation-badge",
                        // Bug real reportado: "el círculo de relación en
                        // grilla se ve demasiado grande, tapa mucho
                        // contenido" — 2/3 del icon_size (mismo factor que
                        // list, heredado sin pensar la proporción) daba
                        // una medalla casi tan ancha como el ícono mismo
                        // en la grilla (48px de icon_size por default =
                        // 32px de medalla). 1/3 la deja mucho más chica y
                        // de verdad "en la esquina", sin escalar tan
                        // agresivo con el zoom.
                        set_width_request: (self.icon_size / 3).max(10),
                        set_height_request: (self.icon_size / 3).max(10),
                    },
                    // Mismo ícono propio de la carpeta que entry_row.rs —
                    // ver el comentario grande ahí (inner_icon_path).
                    add_overlay = &gtk::Picture {
                        set_halign: gtk::Align::Center,
                        set_valign: gtk::Align::Center,
                        set_width_request: (self.icon_size / 2).max(10),
                        set_height_request: (self.icon_size / 2).max(10),
                        set_content_fit: gtk::ContentFit::Contain,
                        set_can_shrink: true,
                        set_visible: self.entry.is_dir && self.entry.inner_icon_path.is_some(),
                        set_filename: self.entry.inner_icon_path.as_deref(),
                    },
                    // Candadito abajo a la derecha en carpetas a las que el usuario
                    // no puede entrar (pedido real) — emblema de Breeze.
                    add_overlay = &gtk::Image {
                        set_icon_name: Some("emblem-locked"),
                        set_halign: gtk::Align::End,
                        set_valign: gtk::Align::End,
                        set_pixel_size: (self.icon_size / 2).clamp(10, 32),
                        set_visible: self.entry.is_dir && !self.entry.accessible,
                    },
                },
            },

            #[name(name_label)]
            gtk::Label {
                set_label: self.entry.name.strip_suffix(".desktop").unwrap_or(&self.entry.name),
                set_ellipsize: gtk::pango::EllipsizeMode::End,
                // Bug real reportado (2ª pasada): "al cambiar el tamaño de
                // la ventana también cambia cuánto del nombre se ve de
                // cada archivo". Causa: el label sin ancho propio pedía
                // hasta 14 caracteres (max_width_chars) pero AL ALOCAR se
                // estiraba al ancho de la celda, y la celda se estira con
                // la ventana (FlowBox homogéneo reparte el sobrante) —
                // más ventana = más caracteres visibles. `width_chars`
                // fija el ancho PEDIDO EXACTO en caracteres: el label ya
                // no depende de cuánto le sobre a la celda.
                //
                // Pedido real: "que se limite a 3 renglones si el nombre
                // da para 3 renglones". wrap + set_lines(3): corta por
                // palabra (WordChar para nombres sin espacios) hasta 3
                // líneas; lo que sobre, elipsis en la 3ª. El nombre
                // completo sigue en el tooltip. OJO: esto es seguro
                // contra el viejo bug de "una sola columna" (label con
                // wrap + FlowBox homogéneo no resolvía height-for-width)
                // porque ahora el ancho del label está FIJADO por
                // width_chars — ya no hay ancho por negociar.
                set_wrap: true,
                set_wrap_mode: gtk::pango::WrapMode::WordChar,
                set_lines: 3,
                // LOS DOS a la vez: width_chars fija el PISO (mínimo) y
                // max_width_chars el TOPE del pedido — sin el tope, el
                // NATURAL de un label con wrap sigue siendo el texto
                // COMPLETO sin envolver, así que un archivo con nombre
                // largo inflaba SU celda y, siendo el FlowBox homogéneo,
                // TODAS las celdas (bug real: "íconos diminutos, caben
                // solo 6 por fila en pantalla completa"). Con min = tope
                // = 14 caracteres, el bloque de texto es siempre de ese
                // ancho y el alto queda determinado por el wrap a ese
                // ancho — nada depende del contenido ni del tamaño de la
                // ventana.
                set_width_chars: GRID_NAME_CHARS,
                set_max_width_chars: GRID_NAME_CHARS,
                // Centrado: el bloque de texto mantiene su ancho fijo
                // aunque la celda se estire (Fill lo pegaría al ancho
                // variable de la celda); valign Start alinea los nombres
                // justo debajo del ícono aunque una celda tenga 3
                // renglones y otra 1 (el alto de celda es el del más alto).
                set_halign: gtk::Align::Center,
                set_valign: gtk::Align::Start,
                set_justify: gtk::Justification::Center,
                set_tooltip_text: Some(&self.entry.name),
                // Ver el mismo comentario en entry_row.rs.
                add_css_class: "grid-name-label",
            },
        }
    }

    fn post_view(&self) {
        // Carpetas en seminegrita — mismo criterio que entry_row.rs (A5).
        if self.entry.is_dir {
            name_label.add_css_class("row-name-dir");
        }
    }

    fn init_model(init: Self::Init, _index: &DynamicIndex, _sender: FactorySender<Self>) -> Self {
        let EntryInit { entry, secondary_count, icon_size, cut, selection_anchor, grid_press_backup, .. } = init;
        let icon_file = entry.icon_path.clone().or_else(|| fallback_icon_file(entry.is_dir));
        let icon_chip_class = crate::entry_row::icon_chip_class(&entry);
        Self { entry, icon_file, secondary_count, icon_size, press_pos: Rc::new(Cell::new(None)), ctrl_press: Rc::new(Cell::new(None)), plain_press: Rc::new(Cell::new(None)), grid_press_backup, cut, icon_chip_class, selection_anchor, press_selection: Rc::new(std::cell::RefCell::new(None)) }
    }
}

/// Configura un FlowBox de grilla para que se comporte como el del panel
/// principal (ver main.rs: bloqueo del clic nativo, desarme de la goma
/// elástica nativa y cálculo manual de columnas). Lo usa el panel dividido.
/// Las razones de cada pieza están explicadas en main.rs, en
/// `block_native_button1` y `mode_defuser`; acá se repiten tal cual, sin la
/// goma elástica propia (el panel dividido no la tiene: se selecciona con
/// clic, Ctrl y Shift).
pub fn setup_grid_flowbox(flow: &gtk::FlowBox, backup: Rc<std::cell::RefCell<Vec<String>>>, spacing: i32, margin_sides: i32) {
    flow.set_valign(gtk::Align::Start);
    flow.set_halign(gtk::Align::Fill);
    flow.set_selection_mode(gtk::SelectionMode::Multiple);
    flow.set_activate_on_single_click(false);
    flow.set_homogeneous(false);
    flow.set_min_children_per_line(1);
    flow.set_max_children_per_line(64);
    flow.set_row_spacing(spacing as u32);
    flow.set_column_spacing(spacing as u32);
    flow.set_margin_start(margin_sides);
    flow.set_margin_end(margin_sides);
    flow.set_margin_top(8);
    flow.set_margin_bottom(12);

    // Que los gestos nativos nunca vean un press de botón 1.
    let block = gtk::EventControllerLegacy::new();
    block.connect_event(move |_, event| {
        if let Some(btn) = event.downcast_ref::<gtk::gdk::ButtonEvent>() {
            if btn.button() == 1 {
                return gtk::glib::Propagation::Stop;
            }
        }
        gtk::glib::Propagation::Proceed
    });
    flow.add_controller(block);

    // Desarma la goma elástica nativa (pasa a SINGLE al presionar; la celda
    // restaura el modo y la selección con restore_grid_selection).
    let defuser = gtk::EventControllerLegacy::new();
    defuser.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let grid = flow.clone();
        defuser.connect_event(move |_, event| {
            if let Some(btn) = event.downcast_ref::<gtk::gdk::ButtonEvent>() {
                if btn.button() == 1 && event.event_type() == gtk::gdk::EventType::ButtonPress {
                    let mut saved = Vec::new();
                    let mut next = grid.first_child();
                    while let Some(c) = next {
                        next = c.next_sibling();
                        if let Some(child) = c.downcast_ref::<gtk::FlowBoxChild>() {
                            if child.is_selected() {
                                if let Some(inner) = child.child() {
                                    saved.push(inner.widget_name().to_string());
                                }
                            }
                        }
                    }
                    *backup.borrow_mut() = saved;
                    grid.set_selection_mode(gtk::SelectionMode::Single);
                }
            }
            gtk::glib::Propagation::Proceed
        });
    }
    flow.add_controller(defuser);

    // Columnas: cuántas celdas entran en el ancho disponible.
    let last_cols = Rc::new(Cell::new(0u32));
    flow.add_tick_callback(move |flow, _| {
        let avail = flow.width();
        if avail <= 0 {
            return gtk::glib::ControlFlow::Continue;
        }
        let Some(first) = flow.first_child() else { return gtk::glib::ControlFlow::Continue };
        let (_, nat, _, _) = first.measure(gtk::Orientation::Horizontal, -1);
        if nat <= 0 {
            return gtk::glib::ControlFlow::Continue;
        }
        let avail_inner = (avail - 2 * margin_sides).max(0);
        let cols = ((avail_inner + spacing) / (nat + spacing)).max(1) as u32;
        if cols != last_cols.get() {
            last_cols.set(cols);
            flow.set_max_children_per_line(cols);
        }
        gtk::glib::ControlFlow::Continue
    });
}
