//! Paleta de comandos (Ctrl+Shift+P): todas las acciones de la ventana en una sola lista que se
//! filtra escribiendo. Solo aparece lo que tiene sentido donde se está parado.
use super::*;
use crate::dialogs::PickItem;

/// Lo que decide qué comandos se ofrecen.
pub(crate) struct Context {
    /// Se está viendo una carpeta (no la papelera).
    pub folder: bool,
    pub here: context_menu::Place,
    pub selected: usize,
    /// Hay otro panel abierto en una carpeta distinta.
    pub other_pane: bool,
    /// Se está mostrando una búsqueda.
    pub searching: bool,
}

pub(crate) fn show(window: &gtk::Window, sender: &ComponentSender<AppModel>, c: &Context) {
    let mut items: Vec<PickItem> = Vec::new();
    let mut messages: Vec<AppMsg> = Vec::new();
    let mut add = |when: bool, title: &'static str, id: &str, icon: &str, msg: AppMsg| {
        if when {
            let title = i18n::tr(title).to_string();
            items.push(PickItem { icon: icon.to_string(), search: title.clone(), title, detail: String::new(), keys: shortcuts::keys_of(id) });
            messages.push(msg);
        }
    };
    let folder = c.folder;
    let create = folder && c.here.can_create;
    let selected = folder && c.selected > 0;
    let change = selected && c.here.can_change;
    let real = folder && c.here.real;

    add(create, "Nueva carpeta", "new_folder", "folder-new-symbolic", AppMsg::NewFolder);
    add(create, "Nuevo archivo", "new_file", "document-new-symbolic", AppMsg::NewFile);
    add(change && real && create && !c.searching, "Nueva carpeta con lo seleccionado", "gather", "folder-new-symbolic", AppMsg::NewFolderFromSelection);
    add(selected, "Copiar", "copy", "edit-copy-symbolic", AppMsg::CopySelected);
    add(change, "Cortar", "cut", "edit-cut-symbolic", AppMsg::CutSelected);
    add(folder && c.here.can_paste, "Pegar", "paste", "edit-paste-symbolic", AppMsg::Paste);
    add(change, "Renombrar", "rename", "document-edit-symbolic", AppMsg::RenameSelected);
    add(change, "Eliminar", "delete", "user-trash-symbolic", AppMsg::DeleteSelected);
    add(selected && c.other_pane, "Copiar al otro panel", "copy_other", "edit-copy-symbolic", AppMsg::ToOtherPane(true));
    add(change && c.other_pane, "Mover al otro panel", "move_other", "go-jump-symbolic", AppMsg::ToOtherPane(false));
    add(selected && create, "Comprimir", "compress", "package-x-generic-symbolic", AppMsg::CompressSelected);
    add(selected && create, "Extraer aquí", "extract", "archive-extract-symbolic", AppMsg::ExtractSelected);
    add(selected, "Vista previa", "preview", "view-preview-symbolic", AppMsg::TogglePreview);
    add(folder, "Propiedades", "properties", "document-properties-symbolic", AppMsg::PropertiesSelected);
    add(folder, "Copiar ruta", "copy_path", "edit-copy-symbolic", AppMsg::CopyPath);

    add(folder, "Seleccionar todo", "select_all", "edit-select-all-symbolic", AppMsg::SelectAll);
    add(folder, "Invertir selección", "invert", "object-select-symbolic", AppMsg::InvertSelection);
    add(folder, "Seleccionar por patrón…", "pattern", "edit-select-all-symbolic", AppMsg::SelectByPatternPrompt);
    add(true, "Buscar", "search", "system-search-symbolic", AppMsg::FocusSearch);
    add(true, "Ir a carpeta", "quick_go", "folder-symbolic", AppMsg::QuickGo);
    add(true, "Subir un nivel", "up", "go-up-symbolic", AppMsg::GoUp);
    add(true, "Ir a la carpeta personal", "home", "user-home-symbolic", AppMsg::GoHome);
    add(true, "Abrir la papelera", "", "user-trash-symbolic", AppMsg::OpenTrash);
    add(real, "Abrir una terminal aquí", "terminal", "utilities-terminal-symbolic", AppMsg::BackgroundOpenTerminal);
    add(true, "Conectar a servidor…", "", "network-server-symbolic", AppMsg::ConnectServer);

    add(true, "Nueva pestaña", "new_tab", "tab-new-symbolic", AppMsg::NewTab);
    add(true, "Duplicar la pestaña actual", "dup_tab", "tab-new-symbolic", AppMsg::DuplicateTab(usize::MAX));
    add(true, "Reabrir la última pestaña cerrada", "reopen_tab", "edit-undo-symbolic", AppMsg::ReopenClosedTab);
    add(true, "Ventana nueva", "new_window", "window-new-symbolic", AppMsg::NewWindow);

    add(true, "Dividir / juntar la pantalla", "split", "view-split-left-right-symbolic", AppMsg::ToggleSplitView);
    add(true, "Mostrar u ocultar archivos ocultos", "hidden", "view-reveal-symbolic", AppMsg::ToggleHidden);
    add(true, "Cambiar entre lista y cuadrícula", "view_mode", "view-grid-symbolic", AppMsg::ToggleViewMode);
    add(true, "Panel de información", "info_panel", "dialog-information-symbolic", AppMsg::ToggleInfoPanel);
    add(true, "Árbol de carpetas", "tree_panel", "view-list-symbolic", AppMsg::ToggleTreePanel);
    add(true, "Refrescar", "refresh", "view-refresh-symbolic", AppMsg::Refresh);
    add(true, "Deshacer", "undo", "edit-undo-symbolic", AppMsg::Undo);
    add(true, "Rehacer", "redo", "edit-redo-symbolic", AppMsg::Redo);

    add(true, "Analizar espacio en disco…", "", "drive-harddisk-symbolic", AppMsg::OpenDiskUsage);
    add(true, "Archivos duplicados…", "", "edit-copy-symbolic", AppMsg::OpenDuplicates);
    add(true, "Reglas de agrupamiento…", "", "view-list-symbolic", AppMsg::OpenRulesManager);
    add(true, "Temas de íconos…", "", "applications-graphics-symbolic", AppMsg::OpenIconThemes);
    add(true, "Preferencias…", "", "preferences-system-symbolic", AppMsg::OpenPreferencesWindow);
    add(true, "Personalizar atajos…", "", "input-keyboard-symbolic", AppMsg::OpenShortcutEditor);
    add(true, "Atajos de teclado…", "help", "input-keyboard-symbolic", AppMsg::OpenShortcuts);
    add(true, "Bienvenida", "", "emblem-favorite-symbolic", AppMsg::OpenWelcome);
    add(true, "Novedades", "", "system-software-update-symbolic", AppMsg::OpenNews);
    add(true, "Acerca de Waypoint Explorer", "", "help-about-symbolic", AppMsg::OpenAbout);

    let s = sender.clone();
    dialogs::picker(window, "Paleta de comandos", "Escribe lo que quieres hacer…", items, move |i| {
        if let Some(m) = messages.get(i) {
            s.input(m.clone());
        }
    });
}
