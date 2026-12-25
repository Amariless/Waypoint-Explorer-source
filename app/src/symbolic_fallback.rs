// Iconos simbolicos de reserva (Material Design Icons de Pictogrammers, Apache 2.0, ver
// icons-fallback/ORIGEN.txt). GTK trae unos pocos; el resto los pone el tema del sistema. En un
// sistema sin tema completo (solo hicolor) los demas salian como «imagen que falta». Se escriben en
// la cache propia, en un `hicolor/scalable/actions` extra, y se agrega esa carpeta a la busqueda:
// hicolor es la ultima reserva de cualquier tema, asi que nunca tapan a un icono del sistema.

const ICONS: &[(&str, &str)] = &[
    ("applications-games-symbolic", include_str!("../icons-fallback/applications-games-symbolic.svg")),
    ("applications-graphics-symbolic", include_str!("../icons-fallback/applications-graphics-symbolic.svg")),
    ("applications-utilities-symbolic", include_str!("../icons-fallback/applications-utilities-symbolic.svg")),
    ("archive-extract-symbolic", include_str!("../icons-fallback/archive-extract-symbolic.svg")),
    ("audio-x-generic-symbolic", include_str!("../icons-fallback/audio-x-generic-symbolic.svg")),
    ("bluetooth-symbolic", include_str!("../icons-fallback/bluetooth-symbolic.svg")),
    ("code-context-symbolic", include_str!("../icons-fallback/code-context-symbolic.svg")),
    ("computer-symbolic", include_str!("../icons-fallback/computer-symbolic.svg")),
    ("configure-symbolic", include_str!("../icons-fallback/configure-symbolic.svg")),
    ("document-edit-symbolic", include_str!("../icons-fallback/document-edit-symbolic.svg")),
    ("document-new-symbolic", include_str!("../icons-fallback/document-new-symbolic.svg")),
    ("document-properties-symbolic", include_str!("../icons-fallback/document-properties-symbolic.svg")),
    ("document-send-symbolic", include_str!("../icons-fallback/document-send-symbolic.svg")),
    ("edit-redo-symbolic", include_str!("../icons-fallback/edit-redo-symbolic.svg")),
    ("edit-undo-symbolic", include_str!("../icons-fallback/edit-undo-symbolic.svg")),
    ("emblem-default-symbolic", include_str!("../icons-fallback/emblem-default-symbolic.svg")),
    ("emblem-favorite-symbolic", include_str!("../icons-fallback/emblem-favorite-symbolic.svg")),
    ("emblem-symbolic", include_str!("../icons-fallback/emblem-symbolic.svg")),
    ("folder-open-symbolic", include_str!("../icons-fallback/folder-open-symbolic.svg")),
    ("format-text-uppercase-symbolic", include_str!("../icons-fallback/format-text-uppercase-symbolic.svg")),
    ("go-jump-symbolic", include_str!("../icons-fallback/go-jump-symbolic.svg")),
    ("help-about-symbolic", include_str!("../icons-fallback/help-about-symbolic.svg")),
    ("input-keyboard-symbolic", include_str!("../icons-fallback/input-keyboard-symbolic.svg")),
    ("insert-link-symbolic", include_str!("../icons-fallback/insert-link-symbolic.svg")),
    ("insert-text-symbolic", include_str!("../icons-fallback/insert-text-symbolic.svg")),
    ("mail-send-symbolic", include_str!("../icons-fallback/mail-send-symbolic.svg")),
    ("non-starred-symbolic", include_str!("../icons-fallback/non-starred-symbolic.svg")),
    ("package-x-generic-symbolic", include_str!("../icons-fallback/package-x-generic-symbolic.svg")),
    ("phone-symbolic", include_str!("../icons-fallback/phone-symbolic.svg")),
    ("preferences-desktop-default-applications-symbolic", include_str!("../icons-fallback/preferences-desktop-default-applications-symbolic.svg")),
    ("preferences-desktop-theme-symbolic", include_str!("../icons-fallback/preferences-desktop-theme-symbolic.svg")),
    ("preferences-desktop-wallpaper-symbolic", include_str!("../icons-fallback/preferences-desktop-wallpaper-symbolic.svg")),
    ("preferences-system-symbolic", include_str!("../icons-fallback/preferences-system-symbolic.svg")),
    ("security-high-symbolic", include_str!("../icons-fallback/security-high-symbolic.svg")),
    ("send-to-symbolic", include_str!("../icons-fallback/send-to-symbolic.svg")),
    ("smartphone-symbolic", include_str!("../icons-fallback/smartphone-symbolic.svg")),
    ("sort-name-symbolic", include_str!("../icons-fallback/sort-name-symbolic.svg")),
    ("starred-symbolic", include_str!("../icons-fallback/starred-symbolic.svg")),
    ("system-software-update-symbolic", include_str!("../icons-fallback/system-software-update-symbolic.svg")),
    ("tab-new-symbolic", include_str!("../icons-fallback/tab-new-symbolic.svg")),
    ("tag-symbolic", include_str!("../icons-fallback/tag-symbolic.svg")),
    ("utilities-terminal-symbolic", include_str!("../icons-fallback/utilities-terminal-symbolic.svg")),
    ("view-calendar-symbolic", include_str!("../icons-fallback/view-calendar-symbolic.svg")),
    ("view-dual-symbolic", include_str!("../icons-fallback/view-dual-symbolic.svg")),
    ("view-filter-symbolic", include_str!("../icons-fallback/view-filter-symbolic.svg")),
    ("view-group-symbolic", include_str!("../icons-fallback/view-group-symbolic.svg")),
    ("view-list-details-symbolic", include_str!("../icons-fallback/view-list-details-symbolic.svg")),
    ("view-list-icons-symbolic", include_str!("../icons-fallback/view-list-icons-symbolic.svg")),
    ("view-list-tree-symbolic", include_str!("../icons-fallback/view-list-tree-symbolic.svg")),
    ("view-preview-symbolic", include_str!("../icons-fallback/view-preview-symbolic.svg")),
    ("view-sort-ascending-symbolic", include_str!("../icons-fallback/view-sort-ascending-symbolic.svg")),
    ("view-sort-descending-symbolic", include_str!("../icons-fallback/view-sort-descending-symbolic.svg")),
    ("view-split-left-right-symbolic", include_str!("../icons-fallback/view-split-left-right-symbolic.svg")),
    ("view-visible-symbolic", include_str!("../icons-fallback/view-visible-symbolic.svg")),
    ("waypoint-plus-symbolic", include_str!("../icons-fallback/waypoint-plus-symbolic.svg")),
    ("window-new-symbolic", include_str!("../icons-fallback/window-new-symbolic.svg")),
    ("x-office-calendar-symbolic", include_str!("../icons-fallback/x-office-calendar-symbolic.svg")),
];

/// Escribe los iconos que falten (o que cambiaron) en la cache. Barato: un `stat` por archivo.
fn write_files(root: &std::path::Path) -> bool {
    let dir = root.join("hicolor/scalable/actions");
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    for (name, svg) in ICONS {
        let path = dir.join(format!("{name}.svg"));
        if std::fs::metadata(&path).is_ok_and(|m| m.len() == svg.len() as u64) {
            continue;
        }
        if std::fs::write(&path, svg).is_err() {
            return false;
        }
    }
    true
}

/// Despues de `gtk::init`.
pub fn register() {
    let root = waypoint_core::sidecar::cache_dir().join("icons");
    if !write_files(&root) {
        return;
    }
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::IconTheme::for_display(&display).add_search_path(&root);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn todos_los_iconos_son_svg_simbolicos_con_nombre_valido() {
        for (name, svg) in super::ICONS {
            assert!(name.ends_with("-symbolic"), "{name}");
            assert!(svg.starts_with("<svg") && svg.contains("<path d=\""), "{name}");
        }
    }

    #[test]
    fn se_escriben_en_la_carpeta_pedida() {
        let dir = std::env::temp_dir().join(format!("wp-symfb-{}", std::process::id()));
        assert!(super::write_files(&dir));
        assert!(dir.join("hicolor/scalable/actions/document-edit-symbolic.svg").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
