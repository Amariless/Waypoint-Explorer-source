//! Atajos de teclado personalizables. `ACTIONS` es la única lista: de ella salen el teclado de la
//! ventana (y del panel dividido), la paleta de comandos, la ventana de F1, los recuadros de los
//! botones y la página «Atajos» de Preferencias. Lo cambiado por el usuario se guarda en
//! `AppPrefs::shortcuts` (solo las acciones que difieren de fábrica).
use super::*;
use gtk::gdk::{Key, ModifierType};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

/// Acción → sus combinaciones (lista vacía = sin atajo).
pub(crate) type Overrides = BTreeMap<String, Vec<String>>;

pub(crate) struct Action {
    pub id: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    /// De fábrica, en la forma canónica de `canonical`.
    pub defaults: &'static [&'static str],
}

const fn a(id: &'static str, group: &'static str, label: &'static str, defaults: &'static [&'static str]) -> Action {
    Action { id, group, label, defaults }
}

const NAV: &str = "Navegación";
const TABS: &str = "Pestañas";
const FILES: &str = "Archivos";
const VIEW: &str = "Vista";

pub(crate) const ACTIONS: &[Action] = &[
    a("up", NAV, "Subir un nivel", &["BackSpace", "<Alt>Up"]),
    a("home", NAV, "Ir a la carpeta personal", &["<Alt>Home"]),
    a("back", NAV, "Atrás", &["<Alt>Left"]),
    a("forward", NAV, "Adelante", &["<Alt>Right"]),
    a("edit_path", NAV, "Editar la ruta a mano", &["<Control>l", "F6"]),
    a("search", NAV, "Buscar", &["<Control>f"]),
    a("quick_go", NAV, "Ir a carpeta", &["<Control>p"]),
    a("palette", NAV, "Paleta de comandos", &["<Control><Shift>p"]),
    a("refresh", NAV, "Refrescar", &["F5", "<Control>r"]),
    a("split", NAV, "Dividir / juntar la pantalla", &["F3"]),
    a("terminal", NAV, "Abrir una terminal aquí", &["F4"]),
    a("help", NAV, "Atajos de teclado", &["F1"]),
    a("new_tab", TABS, "Nueva pestaña", &["<Control>t"]),
    a("dup_tab", TABS, "Duplicar la pestaña actual", &["<Control>d"]),
    a("close_tab", TABS, "Cerrar pestaña", &["<Control>w"]),
    a("reopen_tab", TABS, "Reabrir la última pestaña cerrada", &["<Control><Shift>t"]),
    a("next_tab", TABS, "Siguiente pestaña", &["<Control>Tab"]),
    a("prev_tab", TABS, "Pestaña anterior", &["<Control><Shift>Tab"]),
    a("new_window", TABS, "Ventana nueva", &["<Control>n"]),
    a("copy", FILES, "Copiar", &["<Control>c"]),
    a("cut", FILES, "Cortar", &["<Control>x"]),
    a("paste", FILES, "Pegar", &["<Control>v"]),
    a("rename", FILES, "Renombrar", &["F2"]),
    a("delete", FILES, "Eliminar (a la papelera)", &["Delete"]),
    a("delete_forever", FILES, "Eliminar para siempre", &["<Shift>Delete"]),
    a("new_folder", FILES, "Nueva carpeta", &["<Control><Shift>n"]),
    a("new_file", FILES, "Nuevo archivo", &[]),
    a("gather", FILES, "Nueva carpeta con lo seleccionado", &[]),
    a("copy_other", FILES, "Copiar al otro panel", &[]),
    a("move_other", FILES, "Mover al otro panel", &[]),
    a("compress", FILES, "Comprimir", &[]),
    a("extract", FILES, "Extraer aquí", &[]),
    a("copy_path", FILES, "Copiar ruta", &["<Control><Shift>c"]),
    a("properties", FILES, "Propiedades", &["<Alt>Return"]),
    a("preview", FILES, "Vista previa", &["space"]),
    a("context_menu", FILES, "Menú contextual", &["Menu", "<Shift>F10"]),
    a("undo", FILES, "Deshacer", &["<Control>z"]),
    a("redo", FILES, "Rehacer", &["<Control><Shift>z", "<Control>y"]),
    a("select_all", FILES, "Seleccionar todo", &["<Control>a"]),
    a("invert", FILES, "Invertir selección", &["<Control><Shift>a"]),
    a("pattern", FILES, "Seleccionar por patrón…", &["<Control>s"]),
    a("hidden", VIEW, "Mostrar u ocultar archivos ocultos", &["<Control>h"]),
    a("view_mode", VIEW, "Cambiar entre lista y cuadrícula", &[]),
    a("info_panel", VIEW, "Panel de información", &["F11"]),
    a("tree_panel", VIEW, "Árbol de carpetas", &["F7"]),
    a("zoom_in", VIEW, "Íconos más grandes", &["<Control>plus", "<Control>equal", "<Control>KP_Add"]),
    a("zoom_out", VIEW, "Íconos más chicos", &["<Control>minus", "<Control>KP_Subtract"]),
    a("zoom_reset", VIEW, "Tamaño de íconos por defecto", &["<Control>0", "<Control>KP_0"]),
];

pub(crate) fn message(id: &str) -> Option<AppMsg> {
    Some(match id {
        "up" => AppMsg::GoUp,
        "home" => AppMsg::GoHome,
        "back" => AppMsg::GoBack,
        "forward" => AppMsg::GoForward,
        "edit_path" => AppMsg::EnterPathEditMode,
        "search" => AppMsg::FocusSearch,
        "quick_go" => AppMsg::QuickGo,
        "palette" => AppMsg::OpenPalette,
        "refresh" => AppMsg::Refresh,
        "split" => AppMsg::ToggleSplitView,
        "terminal" => AppMsg::BackgroundOpenTerminal,
        "help" => AppMsg::OpenShortcuts,
        "new_tab" => AppMsg::NewTab,
        "dup_tab" => AppMsg::DuplicateTab(usize::MAX),
        "close_tab" => AppMsg::CloseActiveTab,
        "reopen_tab" => AppMsg::ReopenClosedTab,
        "next_tab" => AppMsg::NextTab,
        "prev_tab" => AppMsg::PrevTab,
        "new_window" => AppMsg::NewWindow,
        "copy" => AppMsg::CopySelected,
        "cut" => AppMsg::CutSelected,
        "paste" => AppMsg::Paste,
        "rename" => AppMsg::RenameSelected,
        "delete" => AppMsg::DeleteSelected,
        "delete_forever" => AppMsg::DeleteSelectedPermanent,
        "new_folder" => AppMsg::NewFolder,
        "new_file" => AppMsg::NewFile,
        "gather" => AppMsg::NewFolderFromSelection,
        "copy_other" => AppMsg::ToOtherPane(true),
        "move_other" => AppMsg::ToOtherPane(false),
        "compress" => AppMsg::CompressSelected,
        "extract" => AppMsg::ExtractSelected,
        "copy_path" => AppMsg::CopyPath,
        "properties" => AppMsg::PropertiesSelected,
        "preview" => AppMsg::TogglePreview,
        "context_menu" => AppMsg::KeyboardMenu,
        "undo" => AppMsg::Undo,
        "redo" => AppMsg::Redo,
        "select_all" => AppMsg::SelectAll,
        "invert" => AppMsg::InvertSelection,
        "pattern" => AppMsg::SelectByPatternPrompt,
        "hidden" => AppMsg::ToggleHidden,
        "view_mode" => AppMsg::ToggleViewMode,
        "info_panel" => AppMsg::ToggleInfoPanel,
        "tree_panel" => AppMsg::ToggleTreePanel,
        "zoom_in" => AppMsg::ZoomStep(1.0),
        "zoom_out" => AppMsg::ZoomStep(-1.0),
        "zoom_reset" => AppMsg::ZoomReset,
        _ => return None,
    })
}

thread_local! {
    static OVERRIDES: RefCell<Overrides> = const { RefCell::new(Overrides::new()) };
    static KEYS: RefCell<HashMap<(Key, ModifierType), &'static str>> = RefCell::new(HashMap::new());
    /// Botones cuyo recuadro nombra un atajo: se reescriben cuando cambia.
    static HINTED: RefCell<Vec<(gtk::glib::WeakRef<gtk::Widget>, &'static str, &'static str)>> = const { RefCell::new(Vec::new()) };
}

// ---------- combinaciones como texto (no necesitan GTK) ----------

const MODIFIERS: [(&str, &str); 4] = [("<Control>", "Ctrl"), ("<Shift>", "Shift"), ("<Alt>", "Alt"), ("<Super>", "Meta")];

/// Qué modificadores lleva una combinación y cuál es la tecla.
fn split(accel: &str) -> ([bool; 4], &str) {
    let mut found = [false; 4];
    let mut rest = accel;
    while rest.starts_with('<') {
        let Some(end) = rest.find('>') else { break };
        let name = &rest[..=end];
        match MODIFIERS.iter().position(|(m, _)| m.eq_ignore_ascii_case(name)) {
            Some(i) => found[i] = true,
            None if name.eq_ignore_ascii_case("<Primary>") || name.eq_ignore_ascii_case("<Ctrl>") => found[0] = true,
            None => {}
        }
        rest = &rest[end + 1..];
    }
    (found, rest)
}

/// La misma combinación escrita siempre igual, para poder compararlas.
pub(crate) fn canonical(accel: &str) -> String {
    let (mods, key) = split(accel);
    let mut out: String = MODIFIERS.iter().zip(mods).filter(|(_, on)| *on).map(|((m, _), _)| *m).collect();
    if key.chars().count() == 1 {
        out.push_str(&key.to_lowercase());
    } else {
        out.push_str(key);
    }
    out
}

/// «Ctrl», «Shift», «P»: las partes de una combinación como se le muestran a una persona.
fn parts(accel: &str) -> Vec<String> {
    let (mods, key) = split(accel);
    let mut out: Vec<String> = MODIFIERS.iter().zip(mods).filter(|(_, on)| *on).map(|((_, shown), _)| shown.to_string()).collect();
    out.push(match key {
        "Delete" => i18n::tr("Supr").to_string(),
        "BackSpace" => i18n::tr("Retroceso").to_string(),
        "space" => i18n::tr("Espacio").to_string(),
        "Home" => i18n::tr("Inicio").to_string(),
        "End" => i18n::tr("Fin").to_string(),
        "Menu" => i18n::tr("Menú").to_string(),
        "Return" => "Enter".to_string(),
        "Up" => "↑".to_string(),
        "Down" => "↓".to_string(),
        "Left" => "←".to_string(),
        "Right" => "→".to_string(),
        "plus" => "+".to_string(),
        "minus" => "-".to_string(),
        "comma" => ",".to_string(),
        "period" => ".".to_string(),
        k if k.chars().count() == 1 => k.to_uppercase(),
        k => k.to_string(),
    });
    out
}

/// «Ctrl + Shift + P».
pub(crate) fn pretty(accel: &str) -> String {
    parts(accel).join(" + ")
}

pub(crate) fn bindings(overrides: &Overrides, action: &Action) -> Vec<String> {
    match overrides.get(action.id) {
        Some(own) => own.clone(),
        None => action.defaults.iter().map(|d| d.to_string()).collect(),
    }
}

fn action(id: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|a| a.id == id)
}

/// Deja anotada la lista de una acción, o la olvida si es la de fábrica.
fn store(overrides: &mut Overrides, action: &Action, list: Vec<String>) {
    if list.iter().map(String::as_str).eq(action.defaults.iter().copied()) {
        overrides.remove(action.id);
    } else {
        overrides.insert(action.id.to_string(), list);
    }
}

/// Quita `accel` de todas las acciones menos `keep`. Devuelve el nombre de la que lo tenía.
fn release(overrides: &mut Overrides, accel: &str, keep: &str) -> Option<&'static str> {
    let mut had = None;
    for other in ACTIONS.iter().filter(|a| a.id != keep) {
        let mut list = bindings(overrides, other);
        if list.iter().any(|b| b == accel) {
            list.retain(|b| b != accel);
            store(overrides, other, list);
            had = Some(other.label);
        }
    }
    had
}

/// Le da `accel` a una acción (reemplaza las suyas). Devuelve a quién se le quitó.
pub(crate) fn assign(overrides: &mut Overrides, id: &str, accel: &str) -> Option<&'static str> {
    let accel = canonical(accel);
    let had = release(overrides, &accel, id);
    if let Some(action) = action(id) {
        store(overrides, action, vec![accel]);
    }
    had
}

/// Vuelve una acción a sus atajos de fábrica (quitándoselos a quien los tenga).
pub(crate) fn restore(overrides: &mut Overrides, id: &str) {
    let Some(action) = action(id) else { return };
    for d in action.defaults {
        release(overrides, d, id);
    }
    overrides.remove(id);
}

pub(crate) fn remove(overrides: &mut Overrides, id: &str) {
    if let Some(action) = action(id) {
        store(overrides, action, Vec::new());
    }
}

/// Las combinaciones vigentes de una acción, para mostrar («F5  /  Ctrl + R»).
pub(crate) fn keys_of(id: &str) -> String {
    let Some(action) = action(id) else { return String::new() };
    OVERRIDES.with(|o| bindings(&o.borrow(), action)).iter().map(|b| pretty(b)).collect::<Vec<_>>().join("  /  ")
}

/// La primera combinación, compacta («Ctrl+X»); vacío si no tiene.
pub(crate) fn short(id: &str) -> String {
    let Some(action) = action(id) else { return String::new() };
    OVERRIDES.with(|o| bindings(&o.borrow(), action)).first().map(|b| parts(b).join("+")).unwrap_or_default()
}

/// «Cortar  Ctrl+X» (solo el nombre si no tiene atajo).
pub(crate) fn with_hint(label: &str, id: &str) -> String {
    let label = i18n::tr_dyn(label);
    match short(id) {
        keys if keys.is_empty() => label,
        keys => format!("{label}  {keys}"),
    }
}

/// Pone el recuadro de un botón con su atajo y lo mantiene al día.
pub(crate) fn tooltip(widget: &impl IsA<gtk::Widget>, label: &'static str, id: &'static str) {
    let widget: &gtk::Widget = widget.upcast_ref();
    widget.set_tooltip_text(Some(&with_hint(label, id)));
    HINTED.with(|h| h.borrow_mut().push((widget.downgrade(), label, id)));
}

// ---------- teclado ----------

/// La tecla y los modificadores tal como se comparan.
fn normalize(key: Key, state: ModifierType) -> (Key, ModifierType) {
    let mut mods = state & (ModifierType::CONTROL_MASK | ModifierType::SHIFT_MASK | ModifierType::ALT_MASK | ModifierType::SUPER_MASK);
    let key = match key {
        // Shift+Tab llega como otra tecla.
        Key::ISO_Left_Tab => {
            mods |= ModifierType::SHIFT_MASK;
            Key::Tab
        }
        Key::KP_Enter => Key::Return,
        // Con Shift la letra llega en mayúscula.
        other => other.to_lower(),
    };
    (key, mods)
}

/// Aplica los atajos guardados (al arrancar y cada vez que se cambian).
pub(crate) fn reload(overrides: &Overrides) {
    OVERRIDES.with(|o| *o.borrow_mut() = overrides.clone());
    let mut map = HashMap::new();
    for action in ACTIONS {
        for accel in bindings(overrides, action) {
            if let Some((key, mods)) = gtk::accelerator_parse(accel.as_str()) {
                map.insert(normalize(key, mods), action.id);
            }
        }
    }
    KEYS.with(|k| *k.borrow_mut() = map);
    HINTED.with(|h| {
        h.borrow_mut().retain(|(weak, label, id)| match weak.upgrade() {
            Some(widget) => {
                widget.set_tooltip_text(Some(&with_hint(label, id)));
                true
            }
            None => false,
        })
    });
}

pub(crate) fn action_for(key: Key, state: ModifierType) -> Option<&'static str> {
    let wanted = normalize(key, state);
    KEYS.with(|k| {
        let keys = k.borrow();
        if let Some(id) = keys.get(&wanted) {
            return Some(*id);
        }
        // Ctrl++ en un teclado donde el + se escribe con Shift (Ctrl+Shift+=) llega con Shift puesto.
        if wanted.1.contains(ModifierType::SHIFT_MASK) && matches!(wanted.0, Key::plus | Key::equal | Key::minus | Key::KP_Add | Key::KP_Subtract) {
            return keys.get(&(wanted.0, wanted.1 - ModifierType::SHIFT_MASK)).copied();
        }
        None
    })
}

/// La combinación recién pulsada, si se puede usar como atajo para `id`.
fn captured(key: Key, state: ModifierType, id: &str) -> Result<String, &'static str> {
    let (key, mods) = normalize(key, state);
    let strong = mods.intersects(ModifierType::CONTROL_MASK | ModifierType::ALT_MASK | ModifierType::SUPER_MASK);
    let name = key.name().map(|n| n.to_string()).unwrap_or_default();
    if mods == ModifierType::CONTROL_MASK && matches!(name.as_str(), "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9") {
        return Err("Ctrl + 1 … 9 ya cambian de pestaña");
    }
    let function = name.len() > 1 && name.starts_with('F') && name[1..].parse::<u8>().is_ok();
    let alone = function || matches!(name.as_str(), "Delete" | "BackSpace" | "Insert" | "Menu") || (name == "space" && mods.is_empty() && id == "preview");
    if name.is_empty() || !(strong || alone) {
        return Err("Esa tecla sola sirve para escribir o moverse: combínala con Ctrl o Alt");
    }
    Ok(canonical(&gtk::accelerator_name(key, mods)))
}

// ---------- página de Preferencias ----------

fn is_modifier(key: Key) -> bool {
    matches!(
        key,
        Key::Control_L | Key::Control_R | Key::Shift_L | Key::Shift_R | Key::Alt_L | Key::Alt_R | Key::Super_L | Key::Super_R | Key::Meta_L | Key::Meta_R | Key::ISO_Level3_Shift | Key::Caps_Lock
    )
}

struct Row {
    action: &'static Action,
    row: gtk::Box,
    keys: gtk::Button,
    remove: gtk::Button,
    restore: gtk::Button,
}

/// La página «Atajos»: se hace clic en la combinación de una acción y se pulsan las teclas nuevas.
pub(crate) fn editor(window: &gtk::Window, notify: Rc<dyn Fn()>) -> gtk::Box {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let help = gtk::Label::new(Some(i18n::tr("Haz clic en un atajo y pulsa las teclas nuevas. Esc cancela.")));
    help.set_xalign(0.0);
    help.set_wrap(true);
    help.add_css_class("dim-label");
    page.append(&help);
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some(i18n::tr("Buscar un atajo")));
    page.append(&search);
    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.set_wrap(true);
    status.set_visible(false);
    page.append(&status);

    let mut rows: Vec<Row> = Vec::new();
    let mut headings: Vec<(gtk::Label, gtk::Box, &'static str)> = Vec::new();
    for group in [NAV, TABS, FILES, VIEW] {
        let heading = gtk::Label::new(Some(i18n::tr_dyn(group).as_str()));
        heading.set_xalign(0.0);
        heading.add_css_class("prefs-seg-label");
        page.append(&heading);
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("prefs-group");
        for action in ACTIONS.iter().filter(|a| a.group == group) {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            row.add_css_class("prefs-row");
            let name = gtk::Label::new(Some(i18n::tr_dyn(action.label).as_str()));
            name.set_xalign(0.0);
            name.set_hexpand(true);
            name.set_wrap(true);
            row.append(&name);
            let keys = gtk::Button::new();
            keys.add_css_class("tabular-data");
            keys.set_valign(gtk::Align::Center);
            row.append(&keys);
            let small = |icon: &str, tip: &'static str| {
                let b = gtk::Button::from_icon_name(icon);
                b.add_css_class("flat");
                b.set_valign(gtk::Align::Center);
                b.set_tooltip_text(Some(i18n::tr(tip)));
                row.append(&b);
                b
            };
            let remove = small("edit-clear-symbolic", "Quitar el atajo");
            let restore = small("edit-undo-symbolic", "Restablecer");
            card.append(&row);
            rows.push(Row { action, row, keys, remove, restore });
        }
        page.append(&card);
        headings.push((heading, card, group));
    }
    let reset_all = gtk::Button::with_label(i18n::tr("Restablecer todos los atajos"));
    reset_all.set_halign(gtk::Align::Start);
    page.append(&reset_all);

    let rows = Rc::new(rows);
    let capturing: Rc<std::cell::Cell<Option<usize>>> = Rc::default();
    let refresh: Rc<dyn Fn()> = {
        let (rows, capturing) = (rows.clone(), capturing.clone());
        Rc::new(move || {
            let overrides = preferences::load().shortcuts;
            for (i, r) in rows.iter().enumerate() {
                let list = bindings(&overrides, r.action);
                let text = if capturing.get() == Some(i) {
                    i18n::tr("Pulsa las teclas…").to_string()
                } else if list.is_empty() {
                    i18n::tr("Sin atajo").to_string()
                } else {
                    list.iter().map(|b| pretty(b)).collect::<Vec<_>>().join("  /  ")
                };
                r.keys.set_label(&text);
                // Los botones que no aplican quedan invisibles pero ocupan su lugar.
                for (button, on) in [(&r.remove, !list.is_empty()), (&r.restore, overrides.contains_key(r.action.id))] {
                    button.set_opacity(if on { 1.0 } else { 0.0 });
                    button.set_sensitive(on);
                }
            }
        })
    };
    // Cambia los atajos guardados, los aplica y repinta.
    let change: Rc<dyn Fn(&dyn Fn(&mut Overrides))> = {
        let refresh = refresh.clone();
        Rc::new(move |edit| {
            let mut prefs = preferences::load();
            edit(&mut prefs.shortcuts);
            preferences::save(&prefs);
            reload(&prefs.shortcuts);
            notify();
            refresh();
        })
    };
    let say = {
        let status = status.clone();
        Rc::new(move |text: String| {
            status.set_visible(!text.is_empty());
            status.set_label(&text);
        })
    };
    for (i, r) in rows.iter().enumerate() {
        {
            let (capturing, refresh, say) = (capturing.clone(), refresh.clone(), say.clone());
            r.keys.connect_clicked(move |_| {
                capturing.set(Some(i));
                say(String::new());
                refresh();
            });
        }
        let id = r.action.id;
        {
            let (change, say) = (change.clone(), say.clone());
            r.remove.connect_clicked(move |_| {
                say(String::new());
                change(&|o| remove(o, id));
            });
        }
        {
            let (change, say) = (change.clone(), say.clone());
            r.restore.connect_clicked(move |_| {
                say(String::new());
                change(&|o| restore(o, id));
            });
        }
    }
    {
        let (change, say) = (change.clone(), say.clone());
        reset_all.connect_clicked(move |_| {
            say(String::new());
            change(&|o| o.clear());
        });
    }

    // En fase de captura: mientras se espera una combinación, ningún otro control la recibe.
    let keyboard = gtk::EventControllerKey::new();
    keyboard.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let (rows, capturing, refresh, change, say) = (rows.clone(), capturing.clone(), refresh.clone(), change.clone(), say.clone());
        keyboard.connect_key_pressed(move |_, key, _, state| {
            let Some(i) = capturing.get() else { return gtk::glib::Propagation::Proceed };
            if is_modifier(key) {
                return gtk::glib::Propagation::Proceed;
            }
            let id = rows[i].action.id;
            if key == Key::Escape {
                capturing.set(None);
                say(String::new());
                refresh();
                return gtk::glib::Propagation::Stop;
            }
            match captured(key, state, id) {
                Ok(accel) => {
                    capturing.set(None);
                    let had = RefCell::new(None);
                    change(&|o| *had.borrow_mut() = assign(o, id, &accel));
                    say(match had.into_inner() {
                        Some(other) => i18n::trf("{} lo tenía «{}»; ahora es de «{}».", &[&pretty(&accel), &i18n::tr_dyn(other), &i18n::tr_dyn(rows[i].action.label)]),
                        None => String::new(),
                    });
                }
                Err(why) => say(i18n::tr(why).to_string()),
            }
            gtk::glib::Propagation::Stop
        });
    }
    window.add_controller(keyboard);

    search.connect_search_changed({
        let rows = rows.clone();
        move |entry| {
            let wanted = waypoint_core::fs_ops::fold_search(entry.text().trim());
            let mut shown: HashMap<&str, bool> = HashMap::new();
            for r in rows.iter() {
                // El nombre y las teclas por separado: «nueva c» no debe juntar «nueva» con «Ctrl».
                let has = |text: &str| waypoint_core::fs_ops::fold_search(text).contains(&wanted);
                let hit = has(&i18n::tr_dyn(r.action.label)) || has(&r.keys.label().unwrap_or_default());
                r.row.set_visible(hit);
                *shown.entry(r.action.group).or_default() |= hit;
            }
            for (heading, card, group) in &headings {
                let any = shown.get(group).copied().unwrap_or(false);
                heading.set_visible(any);
                card.set_visible(any);
            }
        }
    });
    refresh();
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn de_fabrica_no_hay_dos_acciones_con_la_misma_combinacion() {
        let mut seen = std::collections::HashSet::new();
        for action in ACTIONS {
            for d in action.defaults {
                assert_eq!(canonical(d), *d, "{d} no está en forma canónica");
                assert!(seen.insert(*d), "{d} repetido");
            }
        }
    }

    #[test]
    fn asignar_quita_la_combinacion_a_quien_la_tenia_y_restablecer_la_devuelve() {
        let mut o = Overrides::new();
        assert_eq!(assign(&mut o, "new_file", "<Control>x"), Some("Cortar"));
        assert!(bindings(&o, action("cut").unwrap()).is_empty());
        assert_eq!(bindings(&o, action("new_file").unwrap()), ["<Control>x"]);
        restore(&mut o, "cut");
        assert_eq!(bindings(&o, action("cut").unwrap()), ["<Control>x"]);
        assert!(bindings(&o, action("new_file").unwrap()).is_empty());
        assert!(o.is_empty(), "lo que vuelve a ser de fábrica no se guarda: {o:?}");
    }

    #[test]
    fn el_orden_de_los_modificadores_no_importa() {
        assert_eq!(canonical("<Shift><Primary>P"), "<Control><Shift>p");
    }

    #[test]
    fn todas_las_acciones_hacen_algo() {
        assert!(ACTIONS.iter().all(|a| message(a.id).is_some()));
    }
}

#[cfg(test)]
mod zoom_tests {
    use super::*;

    #[test]
    fn el_zoom_responde_a_todas_las_formas_de_pulsarlo() {
        // `reload` necesita GTK iniciado (accelerator_parse): se arma la tabla a mano con las combinaciones de fábrica.
        let ctrl = ModifierType::CONTROL_MASK;
        let con_shift = ctrl | ModifierType::SHIFT_MASK;
        let mut map = HashMap::new();
        for (id, keys) in [("zoom_in", [Key::plus, Key::equal, Key::KP_Add]), ("zoom_out", [Key::minus, Key::KP_Subtract, Key::minus]), ("zoom_reset", [Key::_0, Key::KP_0, Key::_0])] {
            for key in keys {
                map.insert(normalize(key, ctrl), id);
            }
        }
        KEYS.with(|k| *k.borrow_mut() = map);
        for id in ["zoom_in", "zoom_out", "zoom_reset"] {
            let defaults = action(id).unwrap().defaults;
            assert!(!defaults.is_empty());
        }
        // Ctrl++ (con Shift en un teclado US), Ctrl+= , teclado numérico.
        assert_eq!(action_for(Key::plus, ctrl), Some("zoom_in"));
        assert_eq!(action_for(Key::plus, con_shift), Some("zoom_in"));
        assert_eq!(action_for(Key::equal, ctrl), Some("zoom_in"));
        assert_eq!(action_for(Key::KP_Add, ctrl), Some("zoom_in"));
        assert_eq!(action_for(Key::minus, ctrl), Some("zoom_out"));
        assert_eq!(action_for(Key::KP_Subtract, ctrl), Some("zoom_out"));
        assert_eq!(action_for(Key::_0, ctrl), Some("zoom_reset"));
        assert_eq!(action_for(Key::KP_0, ctrl), Some("zoom_reset"));
        // Sin Ctrl no hace nada (escribir en la búsqueda).
        assert_eq!(action_for(Key::plus, ModifierType::empty()), None);
        for id in ["zoom_in", "zoom_out", "zoom_reset"] {
            assert!(message(id).is_some());
        }
    }
}
