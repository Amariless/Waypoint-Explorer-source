// Preferencias propias de la app. Por ahora solo claro/oscuro/sistema,
// guardado vía el mismo sidecar de siempre pero en un archivo aparte.
use waypoint_core::sidecar;
use gtk::prelude::*;
use relm4::RelmWidgetExt;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const FILE: &str = "gtk_app_prefs.json";

/// Opciones del menú contextual que se pueden reordenar, en su orden de fábrica.
pub const CONTEXT_ORDERABLE: [&str; 8] = ["compress", "compressopts", "favorite", "bookmark", "shortcut", "tags", "sendto", "share"];

/// Orden efectivo: lo guardado (sin repetidos ni desconocidos) y al final lo que falte.
pub fn context_order(saved: &[String]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for s in saved {
        if let Some(id) = CONTEXT_ORDERABLE.iter().find(|c| **c == s.as_str()) {
            if !out.contains(id) {
                out.push(id);
            }
        }
    }
    for id in CONTEXT_ORDERABLE {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct AppPrefs {
    /// Atajos cambiados por el usuario (ver `shortcuts`).
    pub shortcuts: crate::shortcuts::Overrides,
    /// "system" | "light" | "dark"
    pub theme: String,
    /// "system" | "custom" — pedido real: los botones de minimizar/
    /// maximizar/cerrar de la barra de título se puedan sobreescribir en
    /// vez de seguir siempre lo que traiga el tema de ventana de KDE.
    #[serde(default)]
    pub window_buttons: String,
    /// Pedido real: "la app debería poder recordar si tengo la vista
    /// simple activa o no, además de otras configs" — antes show_hidden/
    /// simple_mode/view_mode vivían SOLO en memoria del AppModel, se
    /// reseteaban a sus valores por default en cada arranque.
    #[serde(default)]
    pub show_hidden: bool,
    #[serde(default)]
    pub simple_mode: bool,
    /// Lista de "Apps y juegos instalados" visible en Descargas SIN
    /// necesitar la vista simple — pedido real: "haz que la lista de apps
    /// esté de predeterminado (configurable en configs)". ON por default.
    #[serde(default = "default_true")]
    pub show_installed_apps: bool,
    /// Mostrar la sección "Recientes" en la barra lateral.
    #[serde(default = "default_true")]
    pub show_recents: bool,
    /// Secciones plegadas de la barra lateral ("Marcadores", "Recientes", "Unidades").
    #[serde(default)]
    pub collapsed_sections: Vec<String>,
    /// "list" | "grid"
    #[serde(default)]
    pub view_mode: String,
    /// Carpeta donde arranca la app cuando se abre SIN pasarle una ruta
    /// puntual (desde el menú de aplicaciones, Meta+E, el buscador de
    /// KDE...) — pedido real: "permite en config elegir en qué carpeta
    /// uno quiere que se abra el explorador de predeterminado". Vacío =
    /// Inicio (el comportamiento de siempre, ver main.rs).
    #[serde(default)]
    pub startup_folder: String,
    /// Pedido real (revisión a fondo de UX/comodidad): "el orden no se
    /// recuerda al reiniciar" — antes sort_field/sort_ascending vivían
    /// solo en el AppModel, se reseteaban a Nombre/ascendente en cada
    /// arranque igual que view_mode antes de que ESE se guardara.
    /// "name" | "modified" | "kind" | "size".
    #[serde(default = "default_sort_field")]
    pub sort_field: String,
    #[serde(default = "default_true")]
    pub sort_ascending: bool,
    /// Tamaño de ícono elegido a mano con Ctrl+rueda — 0 = todavía no se
    /// tocó, usar el tamaño prolijo de cada view_mode (ver
    /// AppModel::icon_size en main.rs). Un cambio de vista explícito
    /// (botón Lista/Grilla) sigue reseteando esto a su tamaño prolijo de
    /// siempre — solo el ARRANQUE lee este valor.
    #[serde(default)]
    pub icon_size: i32,
    #[serde(default = "default_true")]
    pub col_modified_visible: bool,
    #[serde(default = "default_true")]
    pub col_kind_visible: bool,
    #[serde(default = "default_true")]
    pub col_size_visible: bool,
    /// Tamaño/estado de la ventana — pedido real: "el tamaño de la
    /// ventana no se recuerda al reiniciar". Se guardan al cerrar (ver
    /// connect_close_request en main.rs), no en cada resize (barato así,
    /// nadie necesita esto guardado a mitad de un arrastre de esquina).
    #[serde(default = "default_window_width")]
    pub window_width: i32,
    #[serde(default = "default_window_height")]
    pub window_height: i32,
    #[serde(default)]
    pub window_maximized: bool,
    /// Pestañas abiertas al cerrar — pedido real: "las pestañas abiertas
    /// no se restauran entre sesiones", antes solo volvía a abrir
    /// `startup_folder` (una sola carpeta fija, no el set real de
    /// pestañas que el usuario tenía). Vacío = comportamiento de
    /// siempre (arrancar en startup_folder/Inicio). Solo las rutas —
    /// nada de historial atrás/adelante por pestaña, no vale la pena la
    /// complejidad para algo que se reconstruye solo navegando.
    #[serde(default)]
    pub open_tabs: Vec<String>,
    #[serde(default)]
    pub active_tab_index: usize,
    /// Confirmar antes de borrar carpetas que tengan archivos adentro
    /// (las que solo tienen carpetas vacías nunca piden confirmación).
    #[serde(default = "default_true")]
    pub confirm_delete_folders: bool,
    /// Cuándo pedir confirmación al mandar a la papelera: "smart" (solo si es mucho o
    /// pesado), "never" o "always". Lo que se puede recuperar de la papelera no frena
    /// el flujo; borrados sin papelera siempre preguntan.
    #[serde(default = "default_confirm_mode")]
    pub confirm_delete_mode: String,
    /// Ya se pasó el antiguo valor de fábrica («según el caso») a no preguntar.
    #[serde(default)]
    pub trash_confirm_migrated: bool,
    /// Confirmar antes de borrar algo de ADENTRO de un comprimido (ahí no
    /// hay papelera, no se puede deshacer).
    #[serde(default = "default_true")]
    pub confirm_delete_in_archives: bool,
    /// Extensiones (sin punto, minúsculas) que SIEMPRE piden confirmación
    /// al borrarse, además de lo anterior. Las agrega el usuario.
    #[serde(default)]
    pub confirm_delete_extensions: Vec<String>,
    /// Volver a abrir las pestañas de la sesión anterior.
    #[serde(default = "default_true")]
    pub restore_tabs: bool,
    /// Abrir carpetas y archivos con UN clic (el valor por defecto de KDE).
    /// Apagado: doble clic.
    #[serde(default)]
    pub single_click_open: bool,
    /// Secciones del panel lateral que no se muestran (por su nombre: Unidades, Etiquetas, Búsquedas, Red).
    #[serde(default)]
    pub sidebar_hidden: Vec<String>,
    /// Orden de las secciones del panel lateral (nombres); las que falten van al final en el orden de siempre.
    #[serde(default)]
    pub sidebar_order: Vec<String>,
    /// Opciones del menú contextual de archivos que el usuario escondió (ids: openwith, bookmark, shortcut, compress, compressopts, tags, share).
    #[serde(default)]
    pub context_hidden: Vec<String>,
    /// Orden elegido para las opciones secundarias del menú contextual (ver CONTEXT_ORDERABLE).
    #[serde(default)]
    pub context_order: Vec<String>,
    /// Apps usadas hace poco desde "Abrir con" (nombre, comando), la más nueva primero.
    #[serde(default)]
    pub recent_apps: Vec<(String, String)>,
    /// Miniaturas apagadas (se ven solo los íconos por tipo).
    #[serde(default)]
    pub thumbnails_off: bool,
    /// No generar miniaturas de archivos que pesen más que esto (MB); 0 = sin límite.
    #[serde(default)]
    pub thumb_max_mb: u32,
    /// Alto de las filas de la lista: "" (normal), compact o roomy.
    #[serde(default)]
    pub density: String,
    /// Formato de fecha: "" (día/mes/año), iso, mdy o rel.
    #[serde(default)]
    pub date_format: String,
    /// Qué muestra la columna extra de la lista: "", created, permissions, owner, path o dimensions.
    #[serde(default)]
    pub extra_column: String,
    /// Agrupar el listado: none, kind, modified o size.
    #[serde(default)]
    pub group_by: String,
    /// Grilla compacta: el nombre al lado del ícono.
    #[serde(default)]
    pub compact_grid: bool,
    /// Comparar con una suma SHA-256 cada archivo copiado contra el original al terminar.
    #[serde(default)]
    pub verify_copies: bool,
    /// No mostrar el estado de Git en la lista ni en la barra inferior.
    #[serde(default)]
    pub git_off: bool,
    /// Vaciar solo lo que lleva en la papelera más de N días (0 = nunca).
    #[serde(default)]
    pub trash_auto_empty_days: u32,
    /// Cada carpeta recuerda su propia vista (lista/grilla), orden y zoom.
    #[serde(default = "default_true")]
    pub remember_folder_view: bool,
    /// Al soltar archivos que vienen de OTRA app (escritorio, navegador...),
    /// preguntar si mover o copiar. Con Ctrl apretado nunca pregunta (copia).
    #[serde(default = "default_true")]
    pub ask_on_external_drop: bool,
    /// Avisar cuando haya una versión nueva publicada (consulta GitHub al abrir la app).
    #[serde(default = "default_true")]
    pub update_notices: bool,
    /// Accesibilidad: apaga las animaciones de la app (además de respetar el ajuste del sistema).
    #[serde(default)]
    pub reduce_motion: bool,
    /// Accesibilidad: textos atenuados y líneas separadoras con más contraste.
    #[serde(default)]
    pub high_contrast: bool,
    /// Carpetas antes que archivos al ordenar.
    #[serde(default = "default_true")]
    pub folders_first: bool,
    /// Valores iniciales de los interruptores de la barra de búsqueda.
    #[serde(default = "default_true")]
    pub search_recursive_default: bool,
    #[serde(default)]
    pub search_content_default: bool,
    /// "auto" (idioma del sistema) o un código de i18n::LANGUAGES.
    #[serde(default)]
    pub language: String,
    /// ¿Ya se mostró la bienvenida? `None` = archivo de una versión anterior: se trata como vista
    /// (quien ya usa la app no la ve), solo un primer arranque de verdad la muestra.
    #[serde(default)]
    pub welcome_seen: Option<bool>,
    /// Última versión de la que se avisó que había novedades (ver news.rs).
    #[serde(default)]
    pub news_seen: String,
    /// Ya se ofreció «Añadir al menú de aplicaciones» (solo se ofrece una vez, y solo en un AppImage).
    #[serde(default)]
    pub appimage_menu_asked: bool,
    /// Letra de la interfaz: "system" (la del sistema, de fábrica) o "archivo" (la que trae la app).
    #[serde(default)]
    pub ui_font: String,
    /// Íconos de carpetas y de archivos por separado: "system" (de fábrica), "waypoint" o el nombre
    /// de un tema instalado (Papirus, uno importado).
    #[serde(default)]
    pub folder_icons: String,
    #[serde(default)]
    pub file_icons: String,
    /// Diseño de dos filas (barra de dirección + barra de comandos). Apagado:
    /// una sola barra con todo junto, como antes.
    #[serde(default = "default_true")]
    pub two_row_layout: bool,
    /// Elementos de la barra de comandos que el usuario escondió.
    #[serde(default)]
    pub command_bar_hidden: Vec<String>,
    /// Cómo se marca lo seleccionado y el botón Nuevo: "neutral" (vacío = igual), "soft",
    /// "outline" o "accent". Ver `apply_highlight_style`.
    #[serde(default)]
    pub highlight_style: String,
    /// Panel de información (F11) abierto.
    #[serde(default)]
    pub info_panel: bool,
    /// Panel de carpetas (F7) abierto.
    #[serde(default)]
    pub tree_panel: bool,
}

fn default_true() -> bool {
    true
}
fn default_confirm_mode() -> String {
    "never".to_string()
}
fn default_sort_field() -> String {
    "name".to_string()
}
fn default_window_width() -> i32 {
    1000
}
fn default_window_height() -> i32 {
    640
}

pub fn load() -> AppPrefs {
    // `sidecar::load` cae en `AppPrefs::default()` (todo en 0/false/"")
    // tanto si el archivo no existe TODAVÍA (primer arranque de
    // siempre) como si existe pero no parsea — los `#[serde(default =
    // ...)]` de arriba solo cubren "el archivo existe pero le falta
    // ESTA clave puntual" (alguien actualizando desde una versión más
    // vieja de este mismo archivo), no el caso "no hay archivo". Sin
    // este chequeo, un usuario nuevo arrancaría con orden descendente,
    // columnas ocultas y una ventana de 0x0 la primera vez.
    // Un archivo que existe pero está roto también se trata como primer arranque: con todo en
    // 0/false la ventana salía sin columnas y sin tamaño.
    let is_first_run = std::fs::read_to_string(sidecar::data_dir().join(FILE)).map(|t| serde_json::from_str::<AppPrefs>(&t).is_err()).unwrap_or(true);
    let mut p: AppPrefs = sidecar::load(FILE);
    // Una sola vez: lo que va a la papelera se recupera, así que de fábrica no se pregunta. Quien
    // quiera la pregunta la vuelve a elegir en Preferencias y ya no se toca.
    if !p.trash_confirm_migrated {
        if p.confirm_delete_mode == "smart" {
            p.confirm_delete_mode = default_confirm_mode();
        }
        p.trash_confirm_migrated = true;
    }
    if p.theme.is_empty() {
        p.theme = "system".to_string();
    }
    if p.ui_font.is_empty() {
        p.ui_font = "system".to_string();
    }
    if p.welcome_seen.is_none() {
        p.welcome_seen = Some(!is_first_run);
    }
    if p.window_buttons.is_empty() {
        p.window_buttons = "system".to_string();
    }
    if is_first_run {
        p.news_seen = crate::updater::VERSION.to_string();
        p.sort_field = default_sort_field();
        p.sort_ascending = true;
        p.col_modified_visible = true;
        p.col_kind_visible = true;
        p.col_size_visible = true;
        p.show_installed_apps = true;
        p.show_recents = true;
        p.confirm_delete_folders = true;
        p.confirm_delete_in_archives = true;
        p.restore_tabs = true;
        p.folders_first = true;
        p.update_notices = true;
        p.ask_on_external_drop = true;
        p.search_recursive_default = true;
        p.two_row_layout = true;
        p.confirm_delete_mode = default_confirm_mode();
        p.window_width = default_window_width();
        p.window_height = default_window_height();
    }
    p
}

/// Prende/apaga el estilo "Personalizado" de los tres botones de ventana
/// (ver las clases winbtn-close/maximize/minimize + el CSS en main.rs) —
/// un solo toggle de clase en el headerbar, nada más. Se llama al
/// arrancar (con lo que ya estaba guardado) y en vivo cuando el usuario
/// cambia la opción en Apariencia.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WinBtn {
    Minimize,
    Maximize,
    Close,
}

/// Parte una cadena de KDE (`ButtonsOnLeft=MS`, letras I minimizar, A maximizar, X cerrar).
fn kde_buttons(letters: &str) -> Vec<WinBtn> {
    letters
        .chars()
        .filter_map(|c| match c {
            'I' => Some(WinBtn::Minimize),
            'A' => Some(WinBtn::Maximize),
            'X' => Some(WinBtn::Close),
            _ => None,
        })
        .collect()
}

/// Parte `gtk-decoration-layout` (`menu:minimize,maximize,close`): lo anterior a `:` va a la izquierda.
fn gtk_buttons(side: &str) -> Vec<WinBtn> {
    side.split(',')
        .filter_map(|n| match n.trim() {
            "minimize" => Some(WinBtn::Minimize),
            "maximize" => Some(WinBtn::Maximize),
            "close" => Some(WinBtn::Close),
            _ => None,
        })
        .collect()
}

/// Botones de ventana que el sistema quiere, a la izquierda y a la derecha. KDE: el orden de la
/// decoración de KWin (`kwinrc`); el resto: `gtk-decoration-layout` (GNOME, Cinnamon, XFCE...).
pub fn window_button_layout() -> (Vec<WinBtn>, Vec<WinBtn>) {
    let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.to_uppercase().contains("KDE"));
    if kde {
        let cfg = std::env::var("XDG_CONFIG_HOME").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| format!("{}/.config", std::env::var("HOME").unwrap_or_default()));
        let text = std::fs::read_to_string(format!("{cfg}/kwinrc")).unwrap_or_default();
        let mut in_section = false;
        let (mut left, mut right) = ("MS".to_string(), "HIAX".to_string());
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                in_section = line == "[org.kde.kdecoration2]";
            } else if in_section {
                if let Some(v) = line.strip_prefix("ButtonsOnLeft=") {
                    left = v.to_string();
                } else if let Some(v) = line.strip_prefix("ButtonsOnRight=") {
                    right = v.to_string();
                }
            }
        }
        return (kde_buttons(&left), kde_buttons(&right));
    }
    let layout = gtk::Settings::default().and_then(|s| s.gtk_decoration_layout()).map(|s| s.to_string()).unwrap_or_default();
    match layout.split_once(':') {
        Some((l, r)) => {
            let (l, r) = (gtk_buttons(l), gtk_buttons(r));
            if l.is_empty() && r.is_empty() { (vec![], vec![WinBtn::Minimize, WinBtn::Maximize, WinBtn::Close]) } else { (l, r) }
        }
        None => (vec![], vec![WinBtn::Minimize, WinBtn::Maximize, WinBtn::Close]),
    }
}

/// Coloca los tres botones de la barra de título del lado y en el orden del sistema; los que el
/// sistema no muestra se esconden.
pub fn apply_window_layout(left_box: &gtk::Box, right_box: &gtk::Box, buttons: [(&gtk::Button, WinBtn); 3]) {
    let (left, right) = window_button_layout();
    for (b, _) in &buttons {
        if let Some(parent) = b.parent().and_then(|p| p.downcast::<gtk::Box>().ok()) {
            parent.remove(*b);
        }
    }
    let find = |kind: WinBtn| buttons.iter().find(|(_, k)| *k == kind).map(|(b, _)| (*b).clone());
    for (target, list) in [(left_box, &left), (right_box, &right)] {
        for kind in list {
            if let Some(b) = find(*kind) {
                target.append(&b);
            }
        }
        target.set_visible(!list.is_empty());
    }
}

pub fn apply_window_buttons(headerbar: &gtk::Box, style: &str) {
    if style == "custom" {
        headerbar.add_css_class("custom-winbtns");
    } else {
        headerbar.remove_css_class("custom-winbtns");
    }
}

pub fn save(prefs: &AppPrefs) {
    let _ = sidecar::save(FILE, prefs);
}

/// ¿Existe una variante instalada de este tema? Busca la carpeta
/// gtk-4.0 correspondiente en los mismos sitios donde GTK busca temas.
fn theme_variant_exists(name: &str) -> bool {
    theme_has(name, "gtk-4.0")
}

/// El tema trae su propia hoja oscura. Si no la trae y se le pide «preferir oscuro», GTK no usa
/// la hoja normal: carga su tema genérico (pasaba con Breeze-Dark y la app dejaba de verse Breeze).
fn theme_has_dark_css(name: &str) -> bool {
    theme_has(name, "gtk-4.0/gtk-dark.css")
}

/// Cómo pedirle a GTK la versión oscura de `base`: (nombre del tema, preferir oscuro).
fn dark_request(base: &str, has_dark_css: impl Fn(&str) -> bool, exists: impl Fn(&str) -> bool) -> (String, bool) {
    if has_dark_css(base) {
        return (base.to_string(), true);
    }
    match [format!("{base}-dark"), format!("{base}-Dark")].into_iter().find(|c| exists(c)) {
        Some(variant) => {
            let prefer = has_dark_css(&variant);
            (variant, prefer)
        }
        None => (base.to_string(), true),
    }
}

fn theme_has(name: &str, file: &str) -> bool {
    let mut dirs = vec!["/usr/share/themes".to_string(), "/usr/local/share/themes".to_string()];
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(format!("{home}/.themes"));
        dirs.push(format!("{home}/.local/share/themes"));
    }
    dirs.iter().any(|d| std::path::Path::new(d).join(name).join(file).exists())
}

/// Aplica el tema elegido. Sin libadwaita de por medio, así que no
/// alcanza con pedirle al tema activo su variante oscura vía
/// "prefer-dark-theme" — bajo KDE el tema GTK real (Breeze) no siempre
/// reacciona solo a esa propiedad (bug real reportado: "los temas en
/// apariencia no parecen cambiar nada"; KDE mismo resuelve esto
/// cambiando el NOMBRE del tema entre "Breeze"/"Breeze-Dark" vía
/// kde-gtk-config, no solo la propiedad). Mismo criterio acá: si existe
/// una variante -dark/-Dark instalada del tema base actual, se cambia el
/// nombre del tema directo. "system" no toca nada: se queda con lo que
/// ya esté configurado.
pub fn apply_theme(theme: &str) {
    let Some(settings) = gtk::Settings::default() else { return };
    let current = settings.gtk_theme_name().map(|s| s.to_string()).unwrap_or_default();
    let base = current.strip_suffix("-dark").or_else(|| current.strip_suffix("-Dark")).unwrap_or(&current).to_string();
    thread_local! {
        // Lo que el sistema tenía antes de que la app tocara nada: se vuelve a eso con «Sistema».
        static ORIGINAL_SCHEME: RefCell<Option<(bool, Option<gtk::glib::Value>, String)>> = const { RefCell::new(None) };
    }
    ORIGINAL_ICONS.with(|o| {
        if o.borrow().is_none() {
            *o.borrow_mut() = settings.gtk_icon_theme_name().map(|s| s.to_string());
        }
    });
    ORIGINAL_SCHEME.with(|o| {
        if o.borrow().is_none() {
            *o.borrow_mut() = Some((settings.is_gtk_application_prefer_dark_theme(), settings.find_property(COLOR_SCHEME).map(|_| settings.property_value(COLOR_SCHEME)), current.clone()));
        }
    });
    let original_icons = ORIGINAL_ICONS.with(|o| o.borrow().clone());
    match theme {
        "dark" => {
            let (name, prefer) = dark_request(&base, theme_has_dark_css, theme_variant_exists);
            settings.set_gtk_application_prefer_dark_theme(prefer);
            set_color_scheme(&settings, "dark");
            settings.set_gtk_theme_name(Some(&name));
            set_palette_override(Some(false));
            set_icon_variant(&settings, original_icons.as_deref(), Some(false));
            gtk::glib::idle_add_local_once(refresh_after_theme_change);
        }
        "light" => {
            settings.set_gtk_application_prefer_dark_theme(false);
            set_color_scheme(&settings, "light");
            if theme_variant_exists(&base) {
                settings.set_gtk_theme_name(Some(&base));
            }
            set_palette_override(Some(true));
            set_icon_variant(&settings, original_icons.as_deref(), Some(true));
            gtk::glib::idle_add_local_once(refresh_after_theme_change);
        }
        _ => {
            // Sistema: se devuelve todo a como estaba al abrir (si antes se eligió claro/oscuro).
            if let Some((prefer_dark, scheme, name)) = ORIGINAL_SCHEME.with(|o| o.borrow().clone()) {
                settings.set_gtk_application_prefer_dark_theme(prefer_dark);
                if let Some(v) = scheme {
                    settings.set_property_from_value(COLOR_SCHEME, &v);
                }
                if settings.gtk_theme_name().is_some_and(|n| n.as_str() != name) {
                    settings.set_gtk_theme_name(Some(&name));
                }
                // El sistema puede venir ya con esa combinación que GTK no sabe cargar.
                let is_dark_variant = name.ends_with("-dark") || name.ends_with("-Dark");
                if prefer_dark && is_dark_variant && theme_variant_exists(&name) && !theme_has_dark_css(&name) {
                    settings.set_gtk_application_prefer_dark_theme(false);
                }
            }
            set_palette_override(None);
            sync_icons_with_theme();
        }
    }
}

thread_local! {
    static ORIGINAL_ICONS: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Con «Sistema» los íconos siguen al tema que de verdad se dibuja: un tema de íconos oscuro
/// (breeze-dark, con trazos blancos) sobre una interfaz clara no se ve, y al revés.
pub fn sync_icons_with_theme() {
    let Some(settings) = gtk::Settings::default() else { return };
    let original = ORIGINAL_ICONS.with(|o| o.borrow().clone());
    set_icon_variant(&settings, original.as_deref(), Some(!theme_is_dark()));
}

/// Propiedad de GTK 4.20 o más nuevo que dice si la interfaz es clara u oscura. Con GTK más viejo
/// no existe y alcanza con `prefer-dark-theme`.
const COLOR_SCHEME: &str = "gtk-interface-color-scheme";

fn set_color_scheme(settings: &gtk::Settings, nick: &str) {
    let Some(pspec) = settings.find_property(COLOR_SCHEME) else { return };
    let Some(class) = gtk::glib::EnumClass::with_type(pspec.value_type()) else { return };
    if let Some(v) = class.to_value_by_nick(nick) {
        settings.set_property_from_value(COLOR_SCHEME, &v);
    }
}

/// ¿El tema que GTK está dibujando de verdad es oscuro? Se mira el color de texto que resuelve
/// (texto claro = tema oscuro) y no ninguna bandera: `prefer-dark-theme` puede decir una cosa y
/// el tema (Mint-Y-Dark con la bandera apagada, Adwaita con GTK 4.20+ que la ignora, un tema sin
/// variante oscura) otra, y con la paleta propia eligiendo por la bandera quedaba fondo oscuro
/// con texto oscuro. Fondo y texto tienen que salir de la misma fuente: el color de texto del tema.
pub fn theme_is_dark() -> bool {
    // Un widget suelto (sin ventana) devuelve blanco por defecto: se mira una ventana de verdad.
    let probe = gtk::Window::list_toplevels().into_iter().find_map(|w| w.downcast::<gtk::Window>().ok());
    let Some(window) = probe else {
        return gtk::Settings::default().is_some_and(|s| s.is_gtk_application_prefer_dark_theme());
    };
    let c = window.color();
    0.299 * c.red() + 0.587 * c.green() + 0.114 * c.blue() > 0.5
}

thread_local! {
    static PALETTE: RefCell<Option<(gtk::CssProvider, bool)>> = const { RefCell::new(None) };
}

/// Vuelve a pintar la paleta propia y los íconos cada vez que cambia algo que decide el aspecto
/// del tema (claro/oscuro del sistema, tema elegido, la opción de la app).
pub fn follow_theme_changes(css: &gtk::CssProvider) {
    // Cambios de colores en KDE: se avisa el archivo, sin sondeos.
    thread_local! {
        static MONITOR: RefCell<Option<gtk::gio::FileMonitor>> = const { RefCell::new(None) };
    }
    if let Ok(m) = gtk::gio::File::for_path(crate::syscolors::kdeglobals_path()).monitor_file(gtk::gio::FileMonitorFlags::NONE, gtk::gio::Cancellable::NONE) {
        m.connect_changed(|_, _, _, _| {
            gtk::glib::idle_add_local_once(refresh_after_theme_change);
        });
        MONITOR.with(|c| *c.borrow_mut() = Some(m));
    }
    PALETTE.with(|p| *p.borrow_mut() = Some((css.clone(), theme_is_dark())));
    let Some(settings) = gtk::Settings::default() else { return };
    let mut props = vec!["gtk-application-prefer-dark-theme", "gtk-theme-name"];
    if settings.find_property(COLOR_SCHEME).is_some() {
        props.push(COLOR_SCHEME);
    }
    for prop in props {
        // GTK recarga el tema en este mismo aviso; se mira en el cuadro siguiente por si acaso.
        settings.connect_notify_local(Some(prop), |_, _| {
            gtk::glib::idle_add_local_once(refresh_after_theme_change);
        });
    }
}

/// Aplica la elección de íconos de carpetas y archivos de las preferencias.
pub fn apply_icon_choices() {
    let p = load();
    let to_opt = |v: &str| (!v.is_empty() && v != "system").then(|| v.to_string());
    waypoint_core::icon_resolve::set_kind_choices(to_opt(&p.folder_icons), to_opt(&p.file_icons));
}

/// Paleta del tema «Colores del sistema» para el modo claro/oscuro actual (None si no sirve).
pub fn system_palette(dark: bool) -> Option<crate::syscolors::Palette> {
    let probe = gtk::Window::list_toplevels().into_iter().find_map(|w| w.downcast::<gtk::Window>().ok())?;
    let c = probe.color();
    let to8 = |x: f32| (x * 255.0).round() as u8;
    crate::syscolors::palette(&crate::syscolors::read(), (to8(c.red()), to8(c.green()), to8(c.blue())), dark)
}

/// Vuelve a generar el CSS con las preferencias actuales (letra, colores) sin cambiar de tema.
pub fn reload_css() {
    let css = PALETTE.with(|p| p.borrow().as_ref().map(|(css, _)| css.clone()));
    if let Some(css) = css {
        css.load_from_data(&crate::css::full_css(theme_is_dark()));
    }
}

fn refresh_after_theme_change() {
    let dark = theme_is_dark();
    // Con «Colores del sistema» cualquier cambio de colores del escritorio se vuelve a aplicar.
    let force = load().theme == "colors";
    let css = PALETTE.with(|p| {
        let mut p = p.borrow_mut();
        match p.as_mut() {
            Some((css, last)) if *last != dark || force => {
                *last = dark;
                Some(css.clone())
            }
            _ => None,
        }
    });
    if let Some(css) = css {
        css.load_from_data(&crate::css::full_css(dark));
    }
    // Los íconos siempre acordes a lo que se ve, aunque el tema pedido no haya podido cambiar.
    sync_icons_with_theme();
}

/// Menos animación: apaga las de GTK (transiciones de CSS, Revealer, Stack) para toda la app.
/// Si el sistema ya las tiene apagadas se queda así aunque el ajuste de la app esté en no.
pub fn apply_reduce_motion(reduce: bool) {
    thread_local! {
        static SYSTEM_VALUE: Cell<Option<bool>> = const { Cell::new(None) };
    }
    let Some(settings) = gtk::Settings::default() else { return };
    let system = SYSTEM_VALUE.with(|c| match c.get() {
        Some(v) => v,
        None => {
            let v = settings.is_gtk_enable_animations();
            c.set(Some(v));
            v
        }
    });
    settings.set_gtk_enable_animations(system && !reduce);
}

/// Más contraste: sube lo atenuado y marca más las líneas. También se activa solo si el tema
/// del sistema es uno de alto contraste.
pub fn apply_high_contrast(on: bool) {
    thread_local! {
        static PROVIDER: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
    }
    let Some(display) = gtk::gdk::Display::default() else { return };
    let system = gtk::Settings::default()
        .and_then(|s| s.gtk_theme_name())
        .is_some_and(|n| n.to_lowercase().contains("highcontrast"));
    let css = if on || system {
        ".dim-label, .tab-pill label, .group-header, .similar-note { opacity: 0.92; }
         .tab-pill label:backdrop { opacity: 0.75; }
         .command-bar > button:disabled, .command-bar > menubutton > button:disabled, .trash-actions button:disabled { color: alpha(currentColor, 0.65); }
         .command-bar-host, .tree-panel-host, .info-panel-host, .trash-actions, .trash-note { border-color: alpha(currentColor, 0.45); }
         .sidebar-paned > separator { background-color: alpha(currentColor, 0.45); }
                .kbd-nav button:focus, .kbd-nav menubutton > button:focus, .kbd-nav togglebutton:focus, .kbd-nav .flat:focus { outline-width: 3px; }"
    } else {
        ""
    };
    PROVIDER.with(|p| {
        let mut p = p.borrow_mut();
        let provider = p.get_or_insert_with(|| {
            let provider = gtk::CssProvider::new();
            gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
            provider
        });
        provider.load_from_data(css);
    });
}

/// Estilo del resaltado (archivo seleccionado, carpeta activa de la barra lateral, botón
/// Nuevo). Se carga como un proveedor de CSS aparte, después del CSS principal, así que solo
/// pisa lo necesario; "accent" no pisa nada (el azul de siempre).
pub fn apply_highlight_style(style: &str) {
    thread_local! {
        static PROVIDER: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
    }
    let Some(display) = gtk::gdk::Display::default() else { return };
    let files = "row:selected, flowboxchild:selected, gridview > child:selected";
    let files_hover = "row:selected:hover, flowboxchild:selected:hover, gridview > child:selected:hover";
    let hover = "row:hover:not(:selected):not(.vlist-footer), flowboxchild:hover:not(:selected), gridview > child:hover:not(:selected)";
    let nuevo = ".command-bar > menubutton.cmd-primary > button";
    let css = match style {
        "accent" => String::new(),
        "soft" => format!(
            "{files} {{ background-color: alpha(@waypoint_accent, 0.14); }}
             {files_hover} {{ background-color: alpha(@waypoint_accent, 0.2); }}
             {hover} {{ background-color: alpha(@waypoint_accent, 0.07); }}
             .sidebar-row-active {{ background-color: alpha(@waypoint_accent, 0.14); }}
             .sidebar-row-active:hover {{ background-color: alpha(@waypoint_accent, 0.2); }}
             .sidebar-row:hover:not(.sidebar-row-active) {{ background-color: alpha(@waypoint_accent, 0.07); }}
             {nuevo} {{ background-color: alpha(@waypoint_accent, 0.14); }}
             {nuevo}:hover {{ background-color: alpha(@waypoint_accent, 0.22); }}"
        ),
        "outline" => format!(
            "{files} {{ background-color: transparent; border-color: alpha(@waypoint_accent, 0.85); }}
             {files_hover} {{ background-color: alpha(@waypoint_accent, 0.08); }}
             {hover} {{ background-color: alpha(currentColor, 0.06); }}
             .sidebar-row-active {{ background-color: transparent; box-shadow: inset 0 0 0 1px alpha(@waypoint_accent, 0.85); }}
             .sidebar-row-active:hover {{ background-color: alpha(@waypoint_accent, 0.08); }}
             .sidebar-row:hover:not(.sidebar-row-active) {{ background-color: alpha(currentColor, 0.07); }}
             {nuevo} {{ background-color: transparent; box-shadow: inset 0 0 0 1px alpha(@waypoint_accent, 0.7); }}
             {nuevo}:hover {{ background-color: alpha(@waypoint_accent, 0.12); }}"
        ),
        _ => format!(
            "{files} {{ background-color: alpha(currentColor, 0.23); }}
             {files_hover} {{ background-color: alpha(currentColor, 0.27); }}
             {hover} {{ background-color: alpha(currentColor, 0.06); }}
             .sidebar-row-active {{ background-color: alpha(currentColor, 0.12); }}
             .sidebar-row-active:hover {{ background-color: alpha(currentColor, 0.16); }}
             .sidebar-row:hover:not(.sidebar-row-active) {{ background-color: alpha(currentColor, 0.07); }}
             {nuevo} {{ background-color: alpha(currentColor, 0.1); }}
             {nuevo}:hover {{ background-color: alpha(currentColor, 0.18); }}
             {nuevo} image {{ color: @waypoint_accent; }}"
        ),
    };
    PROVIDER.with(|p| {
        let mut p = p.borrow_mut();
        let provider = p.get_or_insert_with(|| {
            let provider = gtk::CssProvider::new();
            gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
            provider
        });
        // Esta hoja manda sobre la principal (GTK no compara especificidad entre hojas): lo que la
        // principal quita en las listas desplegables hay que repetirlo aquí.
        let dropdown = if css.is_empty() { "" } else { "\ndropdown popover listview > row:hover:not(:selected):not(.vlist-footer) { background-color: transparent; }" };
        // Listas que no se pulsan, o donde el ratón mueve la propia elección: sin segunda marca.
        let plain = if css.is_empty() { "" } else { crate::css::PLAIN_LISTS };
        provider.load_from_data(&format!("{css}{dropdown}{plain}"));
    });
}

/// kde-gtk-config guarda los colores del esquema de KDE en ~/.config/gtk-4.0/colors.css
/// (nombres `*_breeze`) con prioridad de usuario: si KDE está en oscuro, esos colores
/// pisan al tema claro y todo queda con texto blanco sobre blanco. Con un tema elegido
/// a mano en la app se vuelven a definir esos nombres (mismo nivel, cargados después).
fn set_palette_override(light: Option<bool>) {
    thread_local! {
        static PROVIDER: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
    }
    let Some(display) = gtk::gdk::Display::default() else { return };
    PROVIDER.with(|p| {
        let mut p = p.borrow_mut();
        let provider = p.get_or_insert_with(|| {
            let provider = gtk::CssProvider::new();
            gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_USER);
            provider
        });
        provider.load_from_data(&match light {
            Some(light) => palette_css(light),
            None => String::new(),
        });
    });
}

fn palette_css(light: bool) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    let Ok(text) = std::fs::read_to_string(format!("{home}/.config/gtk-4.0/colors.css")) else { return String::new() };
    let mut out = String::new();
    for decl in text.split(';') {
        let Some(rest) = decl.trim().strip_prefix("@define-color ") else { continue };
        let Some((name, _)) = rest.split_once(char::is_whitespace) else { continue };
        if let Some(v) = breeze_color(name, light) {
            out.push_str(&format!("@define-color {name} {v};\n"));
        }
    }
    out
}

fn breeze_color(name: &str, light: bool) -> Option<&'static str> {
    let n = name.strip_suffix("_breeze")?;
    let (fg, bg, base, hdr, hdr_bd, border, border_ins, ins_fg, ins_bg, tt_bg, tt_bd) = if light {
        ("#232627", "#eff0f1", "#fcfcfc", "#e3e5e7", "#eff0f1", "#bcbebf", "#dcdde0", "#a8abac", "#e5e6e7", "#f7f7f7", "#c5c7c9")
    } else {
        ("#fcfcfc", "#202326", "#141618", "#292c30", "#202326", "#4c4e51", "#2d3033", "#686a6c", "#272a2e", "#292c30", "#535659")
    };
    if ["error", "success", "warning", "link"].iter().any(|p| n.starts_with(p)) || n.contains("decoration") || n.contains("selected_bg") || n.contains("hovering") {
        return None;
    }
    if n.contains("selected_fg") {
        return Some(if n.contains("insensitive") { ins_fg } else { "#fcfcfc" });
    }
    if n.starts_with("tooltip") {
        return Some(if n.contains("text") { fg } else if n.contains("border") { tt_bd } else { tt_bg });
    }
    if n.contains("borders") {
        return Some(if n.contains("insensitive") { border_ins } else { border });
    }
    if n.contains("insensitive") {
        return Some(if n.contains("foreground") || n.contains("fg") { ins_fg } else { ins_bg });
    }
    if n.contains("foreground") || n.contains("fg_color") || n.contains("text_color") {
        return Some(fg);
    }
    if n.contains("header_background") || n.contains("titlebar_background") {
        return Some(if n.contains("backdrop") { hdr_bd } else { hdr });
    }
    if n.contains("base_color") || n.contains("view_bg") || n.contains("content_view") {
        return Some(base);
    }
    if n.contains("background") || n.contains("bg_color") {
        return Some(bg);
    }
    None
}

/// Íconos de la interfaz y de los archivos acordes al modo: claros (para fondo
/// oscuro) o los oscuros. Solo toca temas que tienen variante (Breeze).
fn set_icon_variant(settings: &gtk::Settings, original: Option<&str>, light: Option<bool>) {
    let system = original.map(|s| s.to_string()).unwrap_or_else(waypoint_core::icon_resolve::system_theme);
    let strip = |t: &str| t.strip_suffix("-dark").or_else(|| t.strip_suffix("-Dark")).or_else(|| t.strip_suffix("_Dark")).unwrap_or(t).to_string();
    let icons_dir_has = |n: &str| ["/usr/share/icons", "/usr/local/share/icons"].iter().any(|d| std::path::Path::new(d).join(n).is_dir());
    let target = match light {
        None => None,
        Some(true) => Some(strip(&system)).filter(|t| *t != system && icons_dir_has(t)),
        Some(false) => Some(format!("{}-dark", strip(&system))).filter(|t| *t != system && icons_dir_has(t)),
    };
    settings.set_gtk_icon_theme_name(target.as_deref().or(original));
    waypoint_core::icon_resolve::set_theme_override(target);
}

/// Explorador predeterminado / atajo Meta+E — dos mecanismos totalmente
/// aparte (ver el comentario grande en core/src/default_app.rs): xdg-mime
/// decide "Abrir con..."/qué usan otras apps, kglobalaccel decide qué
/// lanza la tecla Meta+E. Ambos usan el MISMO id de .desktop
/// ("com.waypoint.explorer.desktop") que instala install.sh — si ese id
/// cambia algún día, hay que actualizarlo en los dos lugares a la vez.
pub fn show_default_app_settings(parent: &gtk::Window) {
    use waypoint_core::default_app;

    let win = gtk::Window::builder().transient_for(parent).modal(true).icon_name("waypoint-explorer").title(crate::i18n::tr("Waypoint Explorer predeterminado")).default_width(420).build();
    crate::dialogs::bind_escape_to_close(&win);
    crate::dialogs::slim_titlebar(&win, &win.title().unwrap_or_default());
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_all(16);

    let mime_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let mime_status = gtk::Label::new(None);
    mime_status.set_hexpand(true);
    mime_status.set_halign(gtk::Align::Start);
    let mime_btn = gtk::Button::with_label(crate::i18n::tr("Poner como predeterminado"));
    mime_row.append(&mime_status);
    mime_row.append(&mime_btn);
    body.append(&mime_row);

    let winkey_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let winkey_status = gtk::Label::new(None);
    winkey_status.set_hexpand(true);
    winkey_status.set_halign(gtk::Align::Start);
    let winkey_btn = gtk::Button::with_label(crate::i18n::tr("Asignarme Meta+E"));
    winkey_row.append(&winkey_status);
    winkey_row.append(&winkey_btn);
    body.append(&winkey_row);

    // Pedido real (revisión de comodidad): "'Asignarme Meta+E' le saca el
    // atajo a Dolphin sin avisar" — el texto de abajo solo mencionaba el
    // requisito de KDE/KWin, nunca que apretar el botón le quita Meta+E a
    // lo que sea que lo tenga hoy (típicamente Dolphin).
    let note = gtk::Label::new(Some(crate::i18n::tr("Meta+E solo en KDE Plasma. Se le quita a la app que lo tenga ahora.")));
    note.add_css_class("dim-label");
    note.add_css_class("caption");
    note.set_wrap(true);
    note.set_halign(gtk::Align::Start);
    body.append(&note);

    let refresh: std::rc::Rc<dyn Fn()> = {
        let mime_status = mime_status.clone();
        let winkey_status = winkey_status.clone();
        std::rc::Rc::new(move || {
            mime_status.set_label(crate::i18n::tr(if default_app::is_waypoint_default() { "Ya es el predeterminado ✓" } else { "No es el predeterminado" }));
            winkey_status.set_label(crate::i18n::tr(if default_app::is_win_e_bound_to_waypoint() { "Meta+E ya apunta aquí ✓" } else { "Meta+E apunta a otra app" }));
        })
    };
    refresh();

    {
        let refresh = refresh.clone();
        mime_btn.connect_clicked(move |_| {
            let _ = default_app::set_as_default_file_manager();
            refresh();
        });
    }
    {
        let refresh = refresh.clone();
        winkey_btn.connect_clicked(move |_| {
            let _ = default_app::take_over_win_e_shortcut();
            refresh();
        });
    }

    let close = gtk::Button::with_label(crate::i18n::tr("Cerrar"));
    close.set_halign(gtk::Align::End);
    close.set_margin_top(6);
    {
        let win = win.clone();
        close.connect_clicked(move |_| win.close());
    }
    body.append(&close);

    win.set_child(Some(&body));
    win.present();
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct DevUpdaterConfig {
    dev_folder: Option<String>,
}
const DEV_UPDATER_FILE: &str = "dev_updater.json";

/// "Actualizar desde build" — pensado para usarse desde la copia YA
/// INSTALADA (la del menú de aplicaciones), no desde una sesión de `cargo
/// run` (ahí los cambios ya se ven solos al recompilar a mano). Compila
/// release EN la carpeta de desarrollo elegida y relanza directo desde
/// ahí (<carpeta>/target/release/waypoint-explorer), matando esta instancia
/// — mismo patrón que tenía la vieja versión Tauri (dev_updater.rs, ya
/// borrado), simplificado: sin hash de "¿cambió algo?" contra una build
/// anterior, cargo ya sabe solo si hace falta recompilar o no.
pub fn show_dev_updater(parent: &gtk::Window) {
    let cfg: DevUpdaterConfig = sidecar::load(DEV_UPDATER_FILE);
    let win = gtk::Window::builder().transient_for(parent).modal(true).icon_name("waypoint-explorer").title(crate::i18n::tr("Actualizar desde build")).default_width(440).build();
    // win.close() ya pasa por connect_close_request de más abajo, que
    // marca `cancelled` igual que el botón "Cerrar" — Escape no se salta
    // esa cancelación.
    crate::dialogs::bind_escape_to_close(&win);
    crate::dialogs::slim_titlebar(&win, &win.title().unwrap_or_default());

    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_all(16);
    body.append(
        &gtk::Label::builder()
            .label(crate::i18n::tr("Recompila esta app desde una carpeta de desarrollo y la relanza, para seguir iterando sobre la copia instalada sin reinstalar a mano cada vez."))
            .wrap(true)
            .halign(gtk::Align::Start)
            .css_classes(["dim-label", "caption"])
            .build(),
    );

    let folder_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let folder_label = gtk::Label::new(Some(cfg.dev_folder.as_deref().unwrap_or(crate::i18n::tr("(sin elegir)"))));
    folder_label.set_hexpand(true);
    folder_label.set_halign(gtk::Align::Start);
    folder_label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    let choose_btn = gtk::Button::with_label(crate::i18n::tr("Elegir carpeta…"));
    folder_row.append(&folder_label);
    folder_row.append(&choose_btn);
    body.append(&folder_row);

    let status = gtk::Label::new(None);
    status.set_wrap(true);
    status.set_halign(gtk::Align::Start);
    status.set_margin_top(4);
    body.append(&status);

    let progress_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let spinner = gtk::Spinner::new();
    progress_row.append(&spinner);
    body.append(&progress_row);

    let button_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    button_row.set_halign(gtk::Align::End);
    button_row.set_margin_top(6);
    let update_btn = gtk::Button::with_label(crate::i18n::tr("Actualizar y reiniciar"));
    update_btn.add_css_class("suggested-action");
    update_btn.set_sensitive(cfg.dev_folder.is_some());
    let close_btn = gtk::Button::with_label(crate::i18n::tr("Cerrar"));
    button_row.append(&update_btn);
    button_row.append(&close_btn);
    body.append(&button_row);

    win.set_child(Some(&body));

    let current_folder: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(cfg.dev_folder));
    // Bug real: cerrar esta ventana mientras compilaba NO cancelaba nada —
    // el hilo de `cargo build` seguía, y minutos después (con la ventana
    // ya cerrada y el usuario pensando que quedó todo como estaba) la app
    // se reiniciaba sola sin ningún aviso. Este flag se prende al cerrar
    // (por "Cerrar" o por la "X") y el sondeo lo chequea ANTES de tocar
    // cualquier widget o de relanzar el binario nuevo.
    let cancelled: Rc<Cell<bool>> = Rc::new(Cell::new(false));

    {
        let win = win.clone();
        let current_folder = current_folder.clone();
        let folder_label = folder_label.clone();
        let update_btn = update_btn.clone();
        let status = status.clone();
        choose_btn.connect_clicked(move |_| {
            let dialog = gtk::FileDialog::new();
            dialog.set_title(crate::i18n::tr("Elegir la carpeta del proyecto"));
            let current_folder = current_folder.clone();
            let folder_label = folder_label.clone();
            let update_btn = update_btn.clone();
            let status = status.clone();
            dialog.select_folder(Some(&win), gtk::gio::Cancellable::NONE, move |res| {
                let Ok(folder) = res else { return };
                let Some(path) = folder.path() else { return };
                // Verificación básica — pedido real de esta app, no de la
                // vieja versión Tauri: acá ahora Cargo.toml + app/ + core/
                // viven en la RAÍZ del checkout (ya no hay src-tauri/).
                if !path.join("Cargo.toml").is_file() || !path.join("app").is_dir() || !path.join("core").is_dir() {
                    status.set_label(crate::i18n::tr("Esa carpeta no parece ser la raíz del proyecto (no tiene Cargo.toml + app/ + core/ adentro)."));
                    return;
                }
                status.set_label("");
                let path_str = path.to_string_lossy().to_string();
                *current_folder.borrow_mut() = Some(path_str.clone());
                folder_label.set_label(&path_str);
                update_btn.set_sensitive(true);
                let _ = sidecar::save(DEV_UPDATER_FILE, &DevUpdaterConfig { dev_folder: Some(path_str) });
            });
        });
    }

    {
        let win = win.clone();
        let current_folder = current_folder.clone();
        let status = status.clone();
        let spinner = spinner.clone();
        let update_btn2 = update_btn.clone();
        let cancelled = cancelled.clone();
        update_btn.connect_clicked(move |_| {
            let Some(folder) = current_folder.borrow().clone() else { return };
            status.set_label(crate::i18n::tr("Compilando (esto puede tardar un rato)…"));
            spinner.set_spinning(true);
            update_btn2.set_sensitive(false);

            // mpsc en vez de un closure Send hacia glib::idle_add_once —
            // los widgets de acá (spinner, status, botones) no son Send,
            // así que el resultado de la build se recibe por canal y se
            // aplica en un timeout del hilo de GTK (sondeo cada 300ms),
            // nunca cruzando un widget entre hilos.
            let (tx, rx) = std::sync::mpsc::channel::<Result<std::path::PathBuf, String>>();
            std::thread::spawn(move || {
                let outcome = match std::process::Command::new("cargo").args(["build", "--release"]).current_dir(&folder).status() {
                    Ok(s) if s.success() => {
                        let binary = std::path::PathBuf::from(&folder).join("target/release/waypoint-explorer");
                        if binary.is_file() {
                            Ok(binary)
                        } else {
                            Err("La build terminó pero no encontré el binario.".to_string())
                        }
                    }
                    Ok(_) => Err("La build falló, revisa la terminal donde corre la app para ver el error de compilación.".to_string()),
                    Err(e) => Err(format!("No se pudo ejecutar cargo: {e}")),
                };
                let _ = tx.send(outcome);
            });

            let win2 = win.clone();
            let status2 = status.clone();
            let spinner2 = spinner.clone();
            let update_btn3 = update_btn2.clone();
            let cancelled2 = cancelled.clone();
            gtk::glib::timeout_add_local(std::time::Duration::from_millis(300), move || {
                if cancelled2.get() {
                    // La ventana ya se cerró — el build de cargo puede
                    // seguir corriendo solo en el hilo, pero no se toca
                    // ningún widget (ya destruidos) ni se relanza nada.
                    return gtk::glib::ControlFlow::Break;
                }
                match rx.try_recv() {
                    Ok(Ok(binary)) => {
                        spinner2.set_spinning(false);
                        status2.set_label(crate::i18n::tr("Listo, reiniciando…"));
                        if crate::preferences::relaunch_after_exit(&binary) {
                            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(400), || {
                                std::process::exit(0);
                            });
                        } else {
                            status2.set_label(crate::i18n::tr("Compiló bien pero no pude relanzar, ábrela a mano."));
                            update_btn3.set_sensitive(true);
                        }
                        let _ = &win2;
                        gtk::glib::ControlFlow::Break
                    }
                    Ok(Err(e)) => {
                        spinner2.set_spinning(false);
                        status2.set_label(&crate::i18n::tr_dyn(&e));
                        update_btn3.set_sensitive(true);
                        gtk::glib::ControlFlow::Break
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        spinner2.set_spinning(false);
                        status2.set_label(crate::i18n::tr("Algo falló arrancando la build."));
                        update_btn3.set_sensitive(true);
                        gtk::glib::ControlFlow::Break
                    }
                }
            });
        });
    }

    {
        let win = win.clone();
        let cancelled = cancelled.clone();
        close_btn.connect_clicked(move |_| {
            cancelled.set(true);
            win.close();
        });
    }
    win.connect_close_request(move |_| {
        cancelled.set(true);
        gtk::glib::Propagation::Proceed
    });

    win.present();
}

/// Relanza la app DESPUÉS de que este proceso termine: con una sola instancia, un lanzamiento
/// mientras el viejo sigue vivo se le entregaría al viejo (con el programa viejo) y no abriría nada.
/// Espera a que el proceso desaparezca (o quede como zombi), no un tiempo fijo: puede tardar si
/// queda una ventana pidiendo confirmación.
pub fn relaunch_after_exit(binary: &impl AsRef<std::ffi::OsStr>) -> bool {
    const WAIT: &str = "while [ -e /proc/$1/status ] && ! grep -q '^State:.*Z' /proc/$1/status; do sleep 0.2; done; sleep 0.3; exec \"$0\"";
    std::process::Command::new("sh").arg("-c").arg(WAIT).arg(binary).arg(std::process::id().to_string()).spawn().is_ok()
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test]
    fn botones_de_kde_y_de_gtk() {
        assert_eq!(kde_buttons("MSHIAX"), vec![WinBtn::Minimize, WinBtn::Maximize, WinBtn::Close]);
        assert_eq!(kde_buttons("XAI"), vec![WinBtn::Close, WinBtn::Maximize, WinBtn::Minimize]);
        assert_eq!(gtk_buttons("close,minimize"), vec![WinBtn::Close, WinBtn::Minimize]);
        assert!(gtk_buttons("appmenu").is_empty());
    }
}

#[cfg(test)]
mod theme_tests {
    use super::dark_request;

    #[test]
    fn breeze_oscuro_usa_su_hoja_oscura_sin_cambiar_de_nombre() {
        let r = dark_request("Breeze", |n| n == "Breeze", |n| n == "Breeze-Dark");
        assert_eq!(r, ("Breeze".to_string(), true));
    }

    #[test]
    fn una_variante_sin_hoja_oscura_no_pide_preferir_oscuro() {
        let r = dark_request("Orchis", |_| false, |n| n == "Orchis-Dark");
        assert_eq!(r, ("Orchis-Dark".to_string(), false));
    }

    #[test]
    fn sin_variante_queda_la_preferencia() {
        let r = dark_request("Raro", |_| false, |_| false);
        assert_eq!(r, ("Raro".to_string(), true));
    }
}
