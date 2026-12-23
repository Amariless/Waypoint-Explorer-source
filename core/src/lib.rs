// Núcleo de sistema de archivos, sin nada de UI — ver el comentario
// grande en Cargo.toml. La app GTK4 (app/) es el único consumidor; nació
// como copia adaptada de la lógica de la vieja versión Tauri (ya
// borrada), con las dependencias de esa API sacadas — salvo watch.rs,
// que sí dependía de verdad de eso y quedó adaptado (ver el comentario
// grande ahí).
pub mod typo;
pub mod git_status;
pub mod app_groups;
pub mod apps;
pub mod archive;
pub mod audio_cover;
pub mod bookmarks;
pub mod checksum;
pub mod default_app;
pub mod disk_usage;
pub mod downloads_view;
pub mod duplicates;
pub mod favorites;
pub mod file_details;
pub mod file_icons;
pub mod folder_views;
pub mod folder_colors;
pub mod fs_ops;
pub mod hidden;
pub mod highlight;
pub mod icon_fallback;
pub mod icon_packs;
pub mod icon_resolve;
pub mod installed_overrides;
pub mod icon_themes;
pub mod icon_themes_builtin;
pub mod metadata_migrate;
pub mod notes;
pub mod preview_docs;
pub mod recents;
pub mod relations;
pub mod richdoc;
pub mod service_menus;
pub mod saved_searches;
pub mod share;
pub mod sidecar;
pub mod tags;
pub mod terminal;
pub mod user_dirs;
pub mod watch;
