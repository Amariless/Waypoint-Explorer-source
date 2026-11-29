// Punto único que fs_ops llama después de un rename/move exitoso, para que
// notas/ocultos/marcadores no se queden "huérfanos" apuntando a una ruta
// vieja cuando la operación pasó por esta app.

pub fn on_path_moved(old_key: &str, new_key: &str) {
    if old_key == new_key {
        return;
    }
    crate::notes::migrate_key(old_key, new_key);
    crate::tags::migrate_key(old_key, new_key);
    crate::hidden::migrate_key(old_key, new_key);
    crate::bookmarks::migrate_key(old_key, new_key);
    crate::favorites::migrate_key(old_key, new_key);
    crate::file_icons::migrate_key(old_key, new_key);
    crate::folder_colors::migrate_key(old_key, new_key);
}

/// Limpia notas/oculto/ícono custom que hubieran quedado en el sidecar
/// asociados a esta ruta ANTES de que exista contenido de verdad ahí — se
/// llama al CREAR algo nuevo (carpeta/archivo/desde plantilla), nunca al
/// mover/renombrar (eso es on_path_moved, que sí tiene que migrar).
///
/// Bug real: delete_to_trash no toca el sidecar a propósito (para que un
/// restore recupere la nota/ícono tal cual estaban) — pero eso deja la
/// puerta abierta a que, si el usuario NUNCA restaura y más tarde crea
/// algo nuevo con el mismo nombre en el mismo lugar, ese archivo nuevo
/// aparezca con la nota/ícono de algo completamente distinto que ya no
/// existe. Esto corta esa herencia fantasma justo en el único punto
/// donde se sabe con certeza que el contenido es nuevo de verdad.
pub fn clear_stale(path: &str) {
    let _ = crate::notes::delete_note(path.to_string());
    let _ = crate::hidden::set_app_hidden(path.to_string(), false);
    let _ = crate::file_icons::clear_file_icon(path.to_string());
    if crate::folder_colors::get(path).is_some() {
        crate::folder_colors::set_many(&[path.to_string()], None);
    }
}
