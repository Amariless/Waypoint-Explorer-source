mod apps;
mod bookmarks;
mod dev_updater;
mod downloads_view;
mod duplicates;
mod fs_ops;
mod hidden;
mod metadata_migrate;
mod notes;
mod relations;
mod sidecar;
mod terminal;
mod user_dirs;
mod watch;

use tauri::{Emitter, Manager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Mismo parche que en Sonora (ver memoria del proyecto
    // "webkitgtk-nvidia-wayland-crash"): en esta máquina (CachyOS, KDE
    // Plasma, Wayland, GPU NVIDIA con driver propietario) WebKitGTK se
    // muere solo al toque con "Error 71 dispatching to Wayland display" si
    // intenta usar su renderer por DMA-BUF. Acá no hace falta el forzado
    // de WebGL por software ni el re-exec que tiene Sonora (esta app no
    // dibuja nada en canvas/WebGL) — alcanza con esta única variable,
    // seteada antes de que Tauri arranque el webview.
    #[cfg(target_os = "linux")]
    {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }

    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    tauri::Builder::default()
        // Segunda instancia (ej. el usuario abre otra carpeta desde el
        // escritorio con esta app ya corriendo): en vez de abrir dos
        // ventanas, le pasamos el argumento a la ventana ya abierta.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
            }
            if let Some(path) = argv.get(1) {
                let _ = app.emit("open-path-requested", path.clone());
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            // Si la app se abrió con un argumento de ruta (asociación de
            // carpetas / "abrir con"), se lo mandamos al frontend apenas
            // arranca.
            let args: Vec<String> = std::env::args().collect();
            if let Some(path) = args.get(1) {
                let handle = app.handle().clone();
                let path = path.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    let _ = handle.emit("open-path-requested", path);
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            fs_ops::list_dir,
            fs_ops::get_properties,
            fs_ops::set_permissions,
            fs_ops::rename_path,
            fs_ops::change_extension,
            fs_ops::create_dir,
            fs_ops::create_file,
            fs_ops::new_from_template,
            fs_ops::copy_paths,
            fs_ops::move_paths,
            fs_ops::delete_to_trash,
            fs_ops::list_trash,
            fs_ops::restore_trash_item,
            fs_ops::open_path,
            fs_ops::search_dir,
            fs_ops::list_drives,
            notes::get_note,
            notes::set_note,
            notes::delete_note,
            hidden::set_app_hidden,
            bookmarks::list_bookmarks,
            bookmarks::add_bookmark,
            bookmarks::remove_bookmark,
            relations::list_relation_rules,
            relations::save_relation_rule,
            relations::delete_relation_rule,
            apps::list_apps,
            apps::rename_app,
            apps::reset_app_name,
            apps::create_shortcut,
            apps::set_folder_icon,
            apps::clear_folder_icon,
            downloads_view::get_simple_view,
            user_dirs::get_user_dirs,
            user_dirs::add_template,
            dev_updater::get_dev_updater_config,
            dev_updater::set_dev_folder,
            dev_updater::check_for_dev_changes,
            dev_updater::run_dev_build_and_relaunch,
            terminal::open_terminal,
            duplicates::find_duplicates,
            watch::watch_dir,
            watch::unwatch_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error corriendo la app");
}
