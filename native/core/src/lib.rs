// Núcleo de sistema de archivos, sin nada de Tauri — ver el comentario
// grande en Cargo.toml. Cada módulo de acá es una copia de su equivalente
// en src-tauri/src/, con los #[tauri::command] sacados (la firma y el
// comportamiento no cambian) — salvo watch.rs y shortcuts.rs, que sí
// dependían de verdad de la API de Tauri y están adaptados (ver el
// comentario grande en cada uno). dev_updater.rs no se portó: es
// específico de "recompilar y relanzar la app Tauri", no aplica acá.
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
