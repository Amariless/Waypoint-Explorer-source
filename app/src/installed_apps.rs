// Sección de "Apps y juegos instalados" que vista simple agrega debajo
// del listado real de Descargas — arma un Gtk::Box con un encabezado y
// una fila por app/juego de cada fuente (Steam/Heroic/Flatpak/AppImage),
// doble clic lanza, clic derecho ofrece Abrir/Abrir ubicación/Eliminar.
// Widget puro (sin factory de relm4): se reconstruye entero cada vez que
// hace falta, como sidebar.rs.
use explorador_core::downloads_view::{self, AppGroup};
use gtk::prelude::*;
use relm4::RelmWidgetExt;

/// Ícono representativo de cada categoría — pedido real: "que cada
/// categoría tenga su propio ícono". Nombres genéricos de la spec de
/// íconos (no específicos de marca, tipo "steam") porque no hay garantía
/// de que el tema activo (Breeze acá) traiga el logo puntual de cada
/// launcher — con un nombre genérico, si no existe, GTK cae solo a un
/// ícono roto/vacío en vez de romper nada.
fn category_icon_name(source: &str) -> &'static str {
    match source {
        "Steam" | "Heroic (Epic/GOG)" => "applications-games",
        "Flatpak" | "AppImage" => "package-x-generic",
        _ => "applications-utilities",
    }
}

pub fn build_section(window: &gtk::Window, groups: &[AppGroup], on_changed: impl Fn() + 'static + Clone) -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
    section.set_margin_all(10);

    if groups.iter().all(|g| g.items.is_empty()) {
        return section;
    }

    section.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    section.append(&gtk::Label::builder().label("Apps y juegos instalados").halign(gtk::Align::Start).css_classes(["heading"]).build());

    for group in groups {
        if group.items.is_empty() {
            continue;
        }
        // Encabezado de categoría clicable — contrae/expande la fila de
        // íconos de abajo (Revealer) y gira el chevron. Pedido real:
        // "permite hacer clic en dicha categoría para que se contraiga,
        // además de que cada categoría tenga su propio ícono".
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        header.set_cursor_from_name(Some("pointer"));
        let chevron = gtk::Image::from_icon_name("pan-down-symbolic");
        let cat_icon = gtk::Image::from_icon_name(category_icon_name(&group.source));
        cat_icon.set_pixel_size(14);
        let cat_label = gtk::Label::builder().label(&group.source).halign(gtk::Align::Start).css_classes(["dim-label", "caption"]).build();
        header.append(&chevron);
        header.append(&cat_icon);
        header.append(&cat_label);
        section.append(&header);

        let flow = gtk::FlowBox::new();
        flow.set_selection_mode(gtk::SelectionMode::None);
        flow.set_max_children_per_line(8);
        flow.set_row_spacing(6);
        flow.set_column_spacing(6);
        for item in &group.items {
            let cell = gtk::Box::new(gtk::Orientation::Vertical, 4);
            cell.set_width_request(90);
            let icon = match &item.icon_path {
                Some(p) => gtk::Image::from_file(p),
                None => gtk::Image::from_icon_name("application-x-executable"),
            };
            icon.set_pixel_size(48);
            cell.append(&icon);
            let lbl = gtk::Label::new(Some(&item.name));
            lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            lbl.set_max_width_chars(12);
            lbl.set_justify(gtk::Justification::Center);
            cell.append(&lbl);

            let btn = gtk::Button::new();
            btn.set_child(Some(&cell));
            btn.add_css_class("flat");

            let source = group.source.clone();
            let path = item.path.clone();
            let app_id = item.app_id.clone();
            btn.connect_clicked({
                let source = source.clone();
                let path = path.clone();
                let app_id = app_id.clone();
                move |_| {
                    let _ = downloads_view::launch_installed_item(source.clone(), path.clone(), app_id.clone());
                }
            });

            let gesture = gtk::GestureClick::new();
            gesture.set_button(3);
            let window = window.clone();
            let on_changed = on_changed.clone();
            let name = item.name.clone();
            gesture.connect_pressed(move |gesture, _, x, y| {
                let popover = gtk::Popover::new();
                popover.set_has_arrow(true);
                let menu = gtk::Box::new(gtk::Orientation::Vertical, 2);
                let open_btn = gtk::Button::builder().label("Abrir").css_classes(["flat"]).build();
                let loc_btn = gtk::Button::builder().label("Abrir ubicación").css_classes(["flat"]).build();
                let rename_btn = gtk::Button::builder().label("Cambiar nombre…").css_classes(["flat"]).build();
                let del_btn = gtk::Button::builder().label("Eliminar…").css_classes(["flat", "destructive-action"]).build();
                menu.append(&open_btn);
                menu.append(&loc_btn);
                menu.append(&rename_btn);
                menu.append(&del_btn);
                popover.set_child(Some(&menu));

                {
                    let source = source.clone();
                    let path = path.clone();
                    let app_id = app_id.clone();
                    let popover = popover.clone();
                    open_btn.connect_clicked(move |_| {
                        popover.popdown();
                        let _ = downloads_view::launch_installed_item(source.clone(), path.clone(), app_id.clone());
                    });
                }
                {
                    let path = path.clone();
                    let popover = popover.clone();
                    loc_btn.connect_clicked(move |_| {
                        popover.popdown();
                        let _ = explorador_core::fs_ops::open_path(path.clone());
                    });
                }
                {
                    // "Aplicaciones" (apps.rs, .desktop real): pisa el
                    // .desktop de verdad (apps::rename_app) — el nombre
                    // nuevo se ve en CUALQUIER lado que lea ese archivo
                    // (buscador de KDE, "Abrir con..."), no solo acá.
                    // Pedido real: "que el cambiar nombre afecte cómo se
                    // ve la app en todos lados, no solo en esa vista".
                    // Steam/Heroic/AppImage casi nunca tienen un .desktop
                    // real que pisar — para esos sigue siendo cosmético
                    // nada más, guardado aparte por ruta
                    // (installed_overrides.rs).
                    let source = source.clone();
                    let path = path.clone();
                    let app_id = app_id.clone();
                    let name = name.clone();
                    let window = window.clone();
                    let on_changed = on_changed.clone();
                    let popover = popover.clone();
                    rename_btn.connect_clicked(move |_| {
                        popover.popdown();
                        let source = source.clone();
                        let path = path.clone();
                        let app_id = app_id.clone();
                        let on_changed = on_changed.clone();
                        crate::dialogs::prompt_text(&window, "Cambiar nombre", "Nombre:", &name, move |new_name| {
                            if source == "Aplicaciones" {
                                if let Some(id) = app_id.clone() {
                                    let _ = explorador_core::apps::rename_app(id, new_name);
                                }
                            } else {
                                let _ = explorador_core::installed_overrides::set(path.clone(), new_name);
                            }
                            on_changed();
                        });
                    });
                }
                {
                    let source = source.clone();
                    let path = path.clone();
                    let app_id = app_id.clone();
                    let name = name.clone();
                    let window = window.clone();
                    let on_changed = on_changed.clone();
                    let popover = popover.clone();
                    del_btn.connect_clicked(move |_| {
                        popover.popdown();
                        let source = source.clone();
                        let path = path.clone();
                        let app_id = app_id.clone();
                        let on_changed = on_changed.clone();
                        crate::dialogs::confirm(
                            &window,
                            "Eliminar",
                            &format!("¿Eliminar '{name}'? Esto puede borrar la app de verdad, no solo un acceso directo."),
                            "Eliminar",
                            true,
                            move || {
                                let _ = downloads_view::uninstall_installed_item(source.clone(), path.clone(), app_id.clone());
                                on_changed();
                            },
                        );
                    });
                }

                // Sin `set_pointing_to` con coordenadas reales: como cada
                // ícono es su propio botón chico, alcanza con centrarlo en
                // el botón mismo (comportamiento por defecto del Popover).
                let _ = (x, y);
                if let Some(w) = gesture.widget() {
                    popover.set_parent(&w);
                    popover.popup();
                }
            });
            btn.add_controller(gesture);

            flow.insert(&btn, -1);
        }

        let revealer = gtk::Revealer::new();
        revealer.set_transition_type(gtk::RevealerTransitionType::SlideDown);
        revealer.set_reveal_child(true);
        revealer.set_child(Some(&flow));
        section.append(&revealer);

        let click = gtk::GestureClick::new();
        click.connect_pressed(move |_, _, _, _| {
            let now_open = !revealer.reveals_child();
            revealer.set_reveal_child(now_open);
            chevron.set_icon_name(Some(if now_open { "pan-down-symbolic" } else { "pan-end-symbolic" }));
        });
        header.add_controller(click);
    }
    section
}
