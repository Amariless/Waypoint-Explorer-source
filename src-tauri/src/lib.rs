mod app_groups;
mod apps;
mod archive;
mod audio_cover;
mod bookmarks;
mod default_app;
mod dev_updater;
mod disk_usage;
mod downloads_view;
mod duplicates;
mod file_details;
mod file_icons;
mod fs_ops;
mod hidden;
mod icon_resolve;
mod metadata_migrate;
mod notes;
mod relations;
mod share;
mod shortcuts;
mod sidecar;
mod terminal;
mod user_dirs;
mod watch;

use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::ShortcutState;

/// Normaliza el argumento con el que otro programa nos pide abrir una
/// carpeta puntual. El .desktop que instala install.sh declara `Exec=...
/// %U`, que por spec (freedesktop Desktop Entry) entrega URIs, no rutas
/// crudas — bug real reportado: "Explorar archivos locales" de Steam (y
/// en general xdg-open/GIO pidiendo abrir una carpeta) mandan
/// `file:///home/usuario/...` en vez de `/home/usuario/...`, y como
/// tratábamos ese valor como ruta tal cual, `list_dir` fallaba en
/// silencio y la app terminaba mostrando el Inicio en vez de la carpeta
/// pedida. Si NO viene con ese esquema, se devuelve tal cual (compatible
/// con quien ya nos pasaba una ruta cruda).
fn normalize_open_arg(raw: &str) -> String {
    match raw.strip_prefix("file://") {
        Some(rest) => percent_encoding::percent_decode_str(rest).decode_utf8_lossy().into_owned(),
        None => raw.to_string(),
    }
}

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
        // Segunda instancia: si viene con una ruta puntual (ej. "Abrir
        // con Explorador" desde otro programa) reusa la ventana principal
        // como pestaña nueva, de toda la vida. Si NO trae ruta (el ícono
        // de la app, o el atajo Meta+E — ver default_app.rs) es un
        // relanzamiento "en blanco": como el Explorador de Windows, cada
        // Win+E abre una ventana nueva en vez de reusar la que ya está
        // abierta (bug/pedido real: "cuando ya hay una carpeta abierta,
        // que Win+E abra otra ventana").
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(path) = argv.get(1) {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.unminimize();
                    let _ = window.show();
                    let _ = window.set_focus();
                }
                let _ = app.emit("open-path-requested", normalize_open_arg(path));
            } else {
                let label = format!("win-{}", uuid::Uuid::new_v4().simple());
                let result = tauri::WebviewWindowBuilder::new(app, &label, tauri::WebviewUrl::App("index.html".into()))
                    .title("Explorador")
                    .inner_size(1200.0, 780.0)
                    .min_inner_size(760.0, 480.0)
                    .decorations(false)
                    .build();
                match result {
                    Ok(_) => log::info!("Ventana nueva '{label}' abierta (relanzamiento sin ruta, ej. Win+E)."),
                    Err(e) => log::warn!("No se pudo abrir ventana nueva para el relanzamiento: {e}"),
                }
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    // Un solo atajo registrado por ahora (abrir/enfocar la
                    // app), así que no hace falta distinguir CUÁL disparó.
                    if event.state == ShortcutState::Pressed {
                        log::info!("Atajo global disparado.");
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.unminimize();
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            // Si la app se abrió con un argumento de ruta (asociación de
            // carpetas / "abrir con"), se lo mandamos al frontend apenas
            // arranca.
            let args: Vec<String> = std::env::args().collect();
            if let Some(path) = args.get(1) {
                let handle = app.handle().clone();
                let path = normalize_open_arg(path);
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    let _ = handle.emit("open-path-requested", path);
                });
            }

            // Atajo global guardado (o el default la primera vez) — si el
            // combo ya lo tiene otra app, esto no falla el arranque, solo
            // no queda registrado (el usuario lo ve/cambia en Preferencias).
            let accel = shortcuts::current_accelerator();
            if let Err(e) = shortcuts::apply_shortcut(&app.handle(), &accel) {
                log::warn!("No se pudo registrar el atajo global '{accel}': {e}");
            } else {
                log::info!("Atajo global '{accel}' registrado.");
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
            audio_cover::get_audio_cover,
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
            apps::set_app_icon,
            apps::launch_app,
            apps::list_apps_for_mime,
            apps::open_with,
            apps::open_with_custom_binary,
            apps::get_owning_package,
            apps::uninstall_app,
            apps::create_shortcut,
            apps::set_folder_icon,
            apps::clear_folder_icon,
            apps::get_default_app_for_mime,
            apps::set_default_app_for_mime,
            file_icons::set_file_icon,
            file_icons::clear_file_icon,
            file_details::compute_checksums,
            file_details::get_audio_details,
            file_details::get_image_details,
            app_groups::list_app_groups,
            app_groups::create_app_group,
            app_groups::rename_app_group,
            app_groups::delete_app_group,
            app_groups::set_app_in_group,
            default_app::get_default_file_manager,
            default_app::is_explorador_default,
            default_app::set_as_default_file_manager,
            default_app::is_win_e_bound_to_explorador,
            default_app::take_over_win_e_shortcut,
            shortcuts::get_shortcuts_config,
            shortcuts::set_open_shortcut,
            downloads_view::get_simple_view,
            downloads_view::launch_installed_item,
            downloads_view::uninstall_installed_item,
            user_dirs::get_user_dirs,
            user_dirs::add_template,
            dev_updater::get_dev_updater_config,
            dev_updater::set_dev_folder,
            dev_updater::check_for_dev_changes,
            dev_updater::run_dev_build_and_relaunch,
            terminal::open_terminal,
            terminal::run_in_terminal,
            archive::extract_archive_here,
            archive::extract_archive_to,
            share::share_via_email,
            share::share_via_bluetooth,
            share::list_kdeconnect_devices,
            share::share_via_kdeconnect,
            duplicates::find_duplicates,
            disk_usage::get_dir_sizes,
            icon_resolve::resolve_icon,
            icon_resolve::read_icon_data_url,
            watch::watch_dir,
            watch::unwatch_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error corriendo la app");
}

