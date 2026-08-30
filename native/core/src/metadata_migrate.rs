// Punto único que fs_ops llama después de un rename/move exitoso, para que
// notas/ocultos/marcadores no se queden "huérfanos" apuntando a una ruta
// vieja cuando la operación pasó por esta app.

pub fn on_path_moved(old_key: &str, new_key: &str) {
    if old_key == new_key {
        return;
    }
    crate::notes::migrate_key(old_key, new_key);
    crate::hidden::migrate_key(old_key, new_key);
    crate::bookmarks::migrate_key(old_key, new_key);
    crate::file_icons::migrate_key(old_key, new_key);
}
