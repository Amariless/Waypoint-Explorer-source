//! Qué hace cada acción según lo que se está viendo. La Papelera, una etiqueta y el interior de
//! un comprimido no son carpetas, y en una búsqueda no se ve todo lo que hay: una acción que
//! trabaje «aquí» actuaría sobre algo que no está a la vista. Se decide en este solo sitio, para
//! el teclado, los menús y la paleta, y para las teclas del panel derecho.
use super::*;
use split_pane::SplitPaneMsg;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum View {
    Folder,
    Search,
    Tag,
    Archive,
    Trash,
}

impl View {
    pub(crate) fn of(trash: bool, path: &str, search: &str) -> Self {
        if trash {
            View::Trash
        } else if waypoint_core::archive::parse_virtual_path(path).is_some() {
            View::Archive
        } else if !path.starts_with('/') {
            View::Tag
        } else if !search.trim().is_empty() {
            View::Search
        } else {
            View::Folder
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Gate {
    /// Se hace como siempre.
    Go,
    /// Aquí no significa nada.
    Ignore,
    /// Igual que `Ignore`, pero avisando: quien pulsa Ctrl+V espera ver algo.
    CannotPaste,
    /// Primero se quita la búsqueda, para que lo nuevo quede a la vista.
    ClearSearch,
    /// En la Papelera, Supr borra para siempre lo elegido ahí.
    TrashForever,
    TrashSelectAll,
}

pub(crate) fn gate(view: View, msg: &AppMsg) -> Gate {
    use AppMsg as M;
    use View::{Archive, Folder, Search, Tag, Trash};
    if view == Folder {
        return Gate::Go;
    }
    match msg {
        M::DeleteSelected | M::DeleteSelectedPermanent if view == Trash => Gate::TrashForever,
        M::SelectAll if view == Trash => Gate::TrashSelectAll,
        M::InvertSelection
        | M::SelectByPatternPrompt
        | M::CopySelected
        | M::CutSelected
        | M::CopyPath
        | M::RenameSelected
        | M::PropertiesSelected
        | M::ToOtherPane(_)
        | M::TogglePreview
        | M::KeyboardMenu
            if view == Trash =>
        {
            Gate::Ignore
        }
        M::NewFolder | M::NewFile | M::NewFileWithName(_) | M::PerformNewFromTemplate(..) => match view {
            Search => Gate::ClearSearch,
            _ => Gate::Ignore,
        },
        // Juntar la selección pierde sentido al quitar la búsqueda (se iría la selección).
        M::NewFolderFromSelection => Gate::Ignore,
        M::Paste => match view {
            Search => Gate::ClearSearch,
            Archive => Gate::Go,
            Tag => Gate::CannotPaste,
            _ => Gate::Ignore,
        },
        M::BackgroundOpenTerminal | M::BackgroundCompress | M::BackgroundOpenWith | M::BackgroundProperties | M::OpenAsAdmin => {
            if view == Search {
                Gate::Go
            } else {
                Gate::Ignore
            }
        }
        M::ContextCompress | M::CompressSelected | M::ContextCompressOptions | M::CompressWith(..) | M::ContextCreateShortcut | M::ContextExtract | M::ExtractSelected => match view {
            Archive | Trash => Gate::Ignore,
            Tag | Search | Folder => Gate::Go,
        },
        _ => Gate::Go,
    }
}

/// Qué hace una acción de teclado cuando el foco está en el panel derecho.
pub(crate) enum PaneKey {
    /// La atiende el panel derecho, sobre lo suyo.
    Own(SplitPaneMsg),
    /// El panel derecho no la tiene: no hace nada (nunca cae en el panel izquierdo).
    Swallow,
    /// Es de la ventana (pestañas, deshacer, vista...).
    Window,
}

pub(crate) fn pane_key(action: &str) -> PaneKey {
    use PaneKey::{Own, Swallow, Window};
    use SplitPaneMsg as P;
    match action {
        "up" => Own(P::GoUp),
        "back" => Own(P::GoBack),
        "home" => Own(P::GoHome),
        "refresh" => Own(P::Refresh),
        "terminal" => Own(P::OpenTerminal),
        "delete" => Own(P::ContextDelete),
        "delete_forever" => Own(P::DeleteForever),
        "rename" => Own(P::ContextRename),
        "select_all" => Own(P::SelectAll),
        "invert" => Own(P::InvertSelection),
        "copy" => Own(P::ContextCopy),
        "cut" => Own(P::ContextCut),
        "paste" => Own(P::ContextPaste),
        "copy_path" => Own(P::CopyPath),
        "copy_other" => Own(P::ContextToMain(true)),
        "move_other" => Own(P::ContextToMain(false)),
        "properties" => Own(P::ContextProperties),
        "context_menu" => Own(P::KeyboardMenu),
        "new_folder" => Own(P::NewEntry(true)),
        "new_file" => Own(P::NewEntry(false)),
        "forward" | "gather" | "compress" | "extract" | "pattern" | "preview" => Swallow,
        _ => Window,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lo que cada atajo hace en cada vista que no es una carpeta normal. Un atajo nuevo que no
    /// esté aquí pasa como `Go`: hay que revisarlo y, si trabaja «aquí», sumarlo a `gate`.
    #[test]
    fn cada_atajo_tiene_decidido_que_hace_en_cada_vista() {
        let trash_ok = ["up", "home", "back", "forward", "edit_path", "search", "quick_go", "palette", "refresh", "split", "help", "new_tab", "dup_tab", "close_tab", "reopen_tab", "next_tab", "prev_tab", "new_window", "undo", "redo", "hidden", "view_mode", "info_panel", "tree_panel", "zoom_in", "zoom_out", "zoom_reset"];
        for a in shortcuts::ACTIONS {
            let msg = shortcuts::message(a.id).unwrap_or_else(|| panic!("{} sin mensaje", a.id));
            assert_eq!(gate(View::Folder, &msg), Gate::Go, "{}", a.id);
            assert_eq!(gate(View::Trash, &msg) == Gate::Go, trash_ok.contains(&a.id), "papelera: {}", a.id);
            let creates = ["new_folder", "new_file", "gather"].contains(&a.id);
            let needs_folder = creates || a.id == "terminal";
            assert_eq!(gate(View::Tag, &msg) == Gate::Go, !(needs_folder || a.id == "paste"), "etiqueta: {}", a.id);
            assert_eq!(gate(View::Archive, &msg) == Gate::Go, !(needs_folder || ["compress", "extract"].contains(&a.id)), "comprimido: {}", a.id);
            let expected = match a.id {
                "new_folder" | "new_file" | "paste" => Gate::ClearSearch,
                "gather" => Gate::Ignore,
                _ => Gate::Go,
            };
            assert_eq!(gate(View::Search, &msg), expected, "búsqueda: {}", a.id);
        }
    }

    #[test]
    fn el_panel_derecho_no_deja_caer_nada_de_archivos_en_el_izquierdo() {
        for a in shortcuts::ACTIONS {
            let falls = matches!(pane_key(a.id), PaneKey::Window);
            if a.group == "Archivos" {
                assert_eq!(falls, ["undo", "redo"].contains(&a.id), "{}", a.id);
            }
            if ["up", "back", "forward", "home", "refresh", "terminal"].contains(&a.id) {
                assert!(!falls, "{}", a.id);
            }
        }
    }

    #[test]
    fn se_reconoce_la_vista() {
        assert_eq!(View::of(true, "Papelera", ""), View::Trash);
        assert_eq!(View::of(false, "etiqueta:Rojo", "a"), View::Tag);
        // Solo cuenta como comprimido si el archivo existe.
        let zip = std::env::temp_dir().join(format!("wp-vista-{}.zip", std::process::id()));
        std::fs::write(&zip, b"x").unwrap();
        assert_eq!(View::of(false, &format!("{}!/", zip.display()), ""), View::Archive);
        std::fs::remove_file(&zip).unwrap();
        assert_eq!(View::of(false, "/a", " x "), View::Search);
        assert_eq!(View::of(false, "/a", "  "), View::Folder);
    }
}
