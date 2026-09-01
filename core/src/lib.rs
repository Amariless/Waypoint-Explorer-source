// Núcleo de sistema de archivos, sin nada de UI — ver el comentario
// grande en Cargo.toml. La app GTK4 (app/) es el único consumidor; nació
// como copia adaptada de la lógica de la vieja versión Tauri (ya
// borrada), con las dependencias de esa API sacadas — salvo watch.rs y
// shortcuts.rs, que sí dependían de verdad de eso y quedaron adaptados
// (ver el comentario grande en cada uno).
pub mod app_groups;
pub mod apps;
pub mod archive;
pub mod audio_cover;
pub mod bookmarks;
pub mod default_app;
pub mod disk_usage;
pub mod downloads_view;
pub mod duplicates;
pub mod file_details;
pub mod file_icons;
pub mod fs_ops;
pub mod hidden;
pub mod icon_resolve;
pub mod installed_overrides;
pub mod icon_themes;
pub mod metadata_migrate;
pub mod notes;
pub mod relations;
pub mod share;
pub mod shortcuts;
pub mod sidecar;
pub mod terminal;
pub mod user_dirs;
pub mod watch;
