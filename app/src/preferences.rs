// Preferencias propias de la app. Por ahora solo claro/oscuro/sistema,
// guardado vía el mismo sidecar de siempre pero en un archivo aparte.
use explorador_core::sidecar;
use gtk::prelude::*;
use relm4::RelmWidgetExt;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::rc::Rc;

const FILE: &str = "gtk_app_prefs.json";

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct AppPrefs {
    /// "system" | "light" | "dark"
    pub theme: String,
}

pub fn load() -> AppPrefs {
    let mut p: AppPrefs = sidecar::load(FILE);
    if p.theme.is_empty() {
        p.theme = "system".to_string();
    }
    p
}

pub fn save(prefs: &AppPrefs) {
    let _ = sidecar::save(FILE, prefs);
}

/// ¿Existe una variante instalada de este tema? Busca la carpeta
/// gtk-4.0 correspondiente en los mismos sitios donde GTK busca temas.
fn theme_variant_exists(name: &str) -> bool {
    let mut dirs = vec!["/usr/share/themes".to_string(), "/usr/local/share/themes".to_string()];
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(format!("{home}/.themes"));
        dirs.push(format!("{home}/.local/share/themes"));
    }
    dirs.iter().any(|d| std::path::Path::new(d).join(name).join("gtk-4.0").is_dir())
}

/// Aplica el tema elegido. Sin libadwaita de por medio, así que no
/// alcanza con pedirle al tema activo su variante oscura vía
/// "prefer-dark-theme" — bajo KDE el tema GTK real (Breeze) no siempre
/// reacciona solo a esa propiedad (bug real reportado: "los temas en
/// apariencia no parecen cambiar nada"; KDE mismo resuelve esto
/// cambiando el NOMBRE del tema entre "Breeze"/"Breeze-Dark" vía
/// kde-gtk-config, no solo la propiedad). Mismo criterio acá: si existe
/// una variante -dark/-Dark instalada del tema base actual, se cambia el
/// nombre del tema directo. "system" no toca nada: se queda con lo que
/// ya esté configurado.
pub fn apply_theme(theme: &str) {
    let Some(settings) = gtk::Settings::default() else { return };
    let current = settings.gtk_theme_name().map(|s| s.to_string()).unwrap_or_default();
    let base = current.strip_suffix("-dark").or_else(|| current.strip_suffix("-Dark")).unwrap_or(&current).to_string();
    match theme {
        "dark" => {
            settings.set_gtk_application_prefer_dark_theme(true);
            for candidate in [format!("{base}-dark"), format!("{base}-Dark")] {
                if theme_variant_exists(&candidate) {
                    settings.set_gtk_theme_name(Some(&candidate));
                    break;
                }
            }
        }
        "light" => {
            settings.set_gtk_application_prefer_dark_theme(false);
            if theme_variant_exists(&base) {
                settings.set_gtk_theme_name(Some(&base));
            }
        }
        _ => {}
    }
}

/// Ventanita de "Apariencia" — tres botones, elegir uno lo aplica y lo
/// guarda al toque (sin un Aceptar/Cancelar aparte, como cualquier
/// selector de tema de sistema).
pub fn show_picker(parent: &gtk::Window) {
    let current = load().theme;
    let win = gtk::Window::builder().transient_for(parent).modal(true).icon_name("explorador-gtk").title("Apariencia").default_width(280).build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_all(16);
    body.append(&gtk::Label::builder().label("Tema").halign(gtk::Align::Start).css_classes(["heading"]).build());

    let group_first = gtk::CheckButton::new();
    for (id, label) in [("system", "Sistema (KDE)"), ("light", "Claro"), ("dark", "Oscuro")] {
        let btn = gtk::CheckButton::with_label(label);
        btn.set_group(Some(&group_first));
        btn.set_active(current == id);
        let win = win.clone();
        btn.connect_toggled(move |b| {
            if b.is_active() {
                apply_theme(id);
                let mut p = load();
                p.theme = id.to_string();
                save(&p);
                win.close();
            }
        });
        body.append(&btn);
    }
    win.set_child(Some(&body));
    win.present();
}

/// Explorador predeterminado / atajo Meta+E — mismos DOS mecanismos
/// totalmente aparte que ya tiene la versión Tauri (ver default_app.rs):
/// xdg-mime decide "Abrir con..."/qué usan otras apps, kglobalaccel decide
/// qué lanza la tecla Meta+E. Ambos usan el MISMO id de .desktop
/// ("com.explorador.app.desktop") que ya instala install.sh para la
/// versión Tauri — tiene sentido mientras esta versión GTK no tenga su
/// propio instalador separado; el día que lo tenga, hay que revisar esto.
pub fn show_default_app_settings(parent: &gtk::Window) {
    use explorador_core::default_app;

    let win = gtk::Window::builder().transient_for(parent).modal(true).icon_name("explorador-gtk").title("Explorador predeterminado").default_width(420).build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_all(16);

    let mime_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let mime_status = gtk::Label::new(None);
    mime_status.set_hexpand(true);
    mime_status.set_halign(gtk::Align::Start);
    let mime_btn = gtk::Button::with_label("Poner como predeterminado");
    mime_row.append(&mime_status);
    mime_row.append(&mime_btn);
    body.append(&mime_row);

    let winkey_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let winkey_status = gtk::Label::new(None);
    winkey_status.set_hexpand(true);
    winkey_status.set_halign(gtk::Align::Start);
    let winkey_btn = gtk::Button::with_label("Asignarme Meta+E");
    winkey_row.append(&winkey_status);
    winkey_row.append(&winkey_btn);
    body.append(&winkey_row);

    let note = gtk::Label::new(Some("Meta+E solo funciona bajo KDE Plasma/KWin (usa kglobalaccel vía D-Bus)."));
    note.add_css_class("dim-label");
    note.add_css_class("caption");
    note.set_wrap(true);
    note.set_halign(gtk::Align::Start);
    body.append(&note);

    let refresh: std::rc::Rc<dyn Fn()> = {
        let mime_status = mime_status.clone();
        let winkey_status = winkey_status.clone();
        std::rc::Rc::new(move || {
            mime_status.set_label(if default_app::is_explorador_default() { "Ya es el predeterminado ✓" } else { "No es el predeterminado" });
            winkey_status.set_label(if default_app::is_win_e_bound_to_explorador() { "Meta+E ya apunta acá ✓" } else { "Meta+E apunta a otra app" });
        })
    };
    refresh();

    {
        let refresh = refresh.clone();
        mime_btn.connect_clicked(move |_| {
            let _ = default_app::set_as_default_file_manager();
            refresh();
        });
    }
    {
        let refresh = refresh.clone();
        winkey_btn.connect_clicked(move |_| {
            let _ = default_app::take_over_win_e_shortcut();
            refresh();
        });
    }

    let close = gtk::Button::with_label("Cerrar");
    close.set_halign(gtk::Align::End);
    close.set_margin_top(6);
    {
        let win = win.clone();
        close.connect_clicked(move |_| win.close());
    }
    body.append(&close);

    win.set_child(Some(&body));
    win.present();
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct DevUpdaterConfig {
    dev_folder: Option<String>,
}
const DEV_UPDATER_FILE: &str = "dev_updater.json";

/// "Actualizar desde build" — pensado para usarse desde la copia YA
/// INSTALADA (la del menú de aplicaciones), no desde una sesión de `cargo
/// run` (ahí los cambios ya se ven solos al recompilar a mano). Compila
/// release EN la carpeta de desarrollo elegida y relanza directo desde
/// ahí (<carpeta>/target/release/explorador-gtk), matando esta instancia
/// — mismo patrón que tenía la vieja versión Tauri (dev_updater.rs, ya
/// borrado), simplificado: sin hash de "¿cambió algo?" contra una build
/// anterior, cargo ya sabe solo si hace falta recompilar o no.
pub fn show_dev_updater(parent: &gtk::Window) {
    let cfg: DevUpdaterConfig = sidecar::load(DEV_UPDATER_FILE);
    let win = gtk::Window::builder().transient_for(parent).modal(true).icon_name("explorador-gtk").title("Actualizar desde build").default_width(440).build();

    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_all(16);
    body.append(
        &gtk::Label::builder()
            .label("Recompila esta app desde una carpeta de desarrollo y la relanza — para seguir iterando sobre la copia instalada sin reinstalar a mano cada vez.")
            .wrap(true)
            .halign(gtk::Align::Start)
            .css_classes(["dim-label", "caption"])
            .build(),
    );

    let folder_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let folder_label = gtk::Label::new(Some(cfg.dev_folder.as_deref().unwrap_or("(sin elegir)")));
    folder_label.set_hexpand(true);
    folder_label.set_halign(gtk::Align::Start);
    folder_label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    let choose_btn = gtk::Button::with_label("Elegir carpeta…");
    folder_row.append(&folder_label);
    folder_row.append(&choose_btn);
    body.append(&folder_row);

    let status = gtk::Label::new(None);
    status.set_wrap(true);
    status.set_halign(gtk::Align::Start);
    status.set_margin_top(4);
    body.append(&status);

    let progress_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let spinner = gtk::Spinner::new();
    progress_row.append(&spinner);
    body.append(&progress_row);

    let button_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    button_row.set_halign(gtk::Align::End);
    button_row.set_margin_top(6);
    let update_btn = gtk::Button::with_label("Actualizar y reiniciar");
    update_btn.add_css_class("suggested-action");
    update_btn.set_sensitive(cfg.dev_folder.is_some());
    let close_btn = gtk::Button::with_label("Cerrar");
    button_row.append(&update_btn);
    button_row.append(&close_btn);
    body.append(&button_row);

    win.set_child(Some(&body));

    let current_folder: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(cfg.dev_folder));

    {
        let win = win.clone();
        let current_folder = current_folder.clone();
        let folder_label = folder_label.clone();
        let update_btn = update_btn.clone();
        let status = status.clone();
        choose_btn.connect_clicked(move |_| {
            let dialog = gtk::FileDialog::new();
            dialog.set_title("Elegir la carpeta del proyecto");
            let current_folder = current_folder.clone();
            let folder_label = folder_label.clone();
            let update_btn = update_btn.clone();
            let status = status.clone();
            dialog.select_folder(Some(&win), gtk::gio::Cancellable::NONE, move |res| {
                let Ok(folder) = res else { return };
                let Some(path) = folder.path() else { return };
                // Verificación básica — pedido real de esta app, no de la
                // vieja versión Tauri: acá ahora Cargo.toml + app/ + core/
                // viven en la RAÍZ del checkout (ya no hay src-tauri/).
                if !path.join("Cargo.toml").is_file() || !path.join("app").is_dir() || !path.join("core").is_dir() {
                    status.set_label("Esa carpeta no parece ser la raíz del proyecto (no tiene Cargo.toml + app/ + core/ adentro).");
                    return;
                }
                status.set_label("");
                let path_str = path.to_string_lossy().to_string();
                *current_folder.borrow_mut() = Some(path_str.clone());
                folder_label.set_label(&path_str);
                update_btn.set_sensitive(true);
                let _ = sidecar::save(DEV_UPDATER_FILE, &DevUpdaterConfig { dev_folder: Some(path_str) });
            });
        });
    }

    {
        let win = win.clone();
        let current_folder = current_folder.clone();
        let status = status.clone();
        let spinner = spinner.clone();
        let update_btn2 = update_btn.clone();
        update_btn.connect_clicked(move |_| {
            let Some(folder) = current_folder.borrow().clone() else { return };
            status.set_label("Compilando (esto puede tardar un rato)…");
            spinner.set_spinning(true);
            update_btn2.set_sensitive(false);

            // mpsc en vez de un closure Send hacia glib::idle_add_once —
            // los widgets de acá (spinner, status, botones) no son Send,
            // así que el resultado de la build se recibe por canal y se
            // aplica en un timeout del hilo de GTK (sondeo cada 300ms),
            // nunca cruzando un widget entre hilos.
            let (tx, rx) = std::sync::mpsc::channel::<Result<std::path::PathBuf, String>>();
            std::thread::spawn(move || {
                let outcome = match std::process::Command::new("cargo").args(["build", "--release"]).current_dir(&folder).status() {
                    Ok(s) if s.success() => {
                        let binary = std::path::PathBuf::from(&folder).join("target/release/explorador-gtk");
                        if binary.is_file() {
                            Ok(binary)
                        } else {
                            Err("La build terminó pero no encontré el binario.".to_string())
                        }
                    }
                    Ok(_) => Err("La build falló — revisá la terminal donde corre la app para ver el error de compilación.".to_string()),
                    Err(e) => Err(format!("No se pudo ejecutar cargo: {e}")),
                };
                let _ = tx.send(outcome);
            });

            let win2 = win.clone();
            let status2 = status.clone();
            let spinner2 = spinner.clone();
            let update_btn3 = update_btn2.clone();
            gtk::glib::timeout_add_local(std::time::Duration::from_millis(300), move || {
                match rx.try_recv() {
                    Ok(Ok(binary)) => {
                        spinner2.set_spinning(false);
                        status2.set_label("Listo, reiniciando…");
                        if std::process::Command::new(&binary).spawn().is_ok() {
                            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(400), || {
                                std::process::exit(0);
                            });
                        } else {
                            status2.set_label("Compiló bien pero no pude relanzar — abrila a mano.");
                            update_btn3.set_sensitive(true);
                        }
                        let _ = &win2;
                        gtk::glib::ControlFlow::Break
                    }
                    Ok(Err(e)) => {
                        spinner2.set_spinning(false);
                        status2.set_label(&e);
                        update_btn3.set_sensitive(true);
                        gtk::glib::ControlFlow::Break
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        spinner2.set_spinning(false);
                        status2.set_label("Algo falló arrancando la build.");
                        update_btn3.set_sensitive(true);
                        gtk::glib::ControlFlow::Break
                    }
                }
            });
        });
    }

    {
        let win = win.clone();
        close_btn.connect_clicked(move |_| win.close());
    }

    win.present();
}
