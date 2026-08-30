// Núcleo de sistema de archivos, sin nada de Tauri — ver el comentario
// grande en Cargo.toml. Cada módulo de acá es una copia de su equivalente
// en src-tauri/src/, con los #[tauri::command] sacados (la firma y el
// comportamiento no cambian). A medida que la app GTK4 vaya necesitando
// más funciones, se van sumando más módulos de la misma forma.
pub mod bookmarks;
pub mod file_icons;
pub mod fs_ops;
pub mod hidden;
pub mod icon_resolve;
pub mod metadata_migrate;
pub mod notes;
pub mod sidecar;
pub mod user_dirs;
