// Sección de "Apps y juegos instalados" que vista simple agrega debajo
// del listado real de Descargas — arma un Gtk::Box con un encabezado y
// una fila por app/juego de cada fuente (Steam/Heroic/Flatpak/AppImage),
// doble clic lanza, clic derecho ofrece Abrir/Abrir ubicación/Eliminar.
// Widget puro (sin factory de relm4): se reconstruye entero cada vez que
// hace falta, como sidebar.rs.
use waypoint_core::downloads_view::{self, AppGroup, InstalledItem};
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

thread_local! {
    /// La sección se reconstruye en cada navegación; el estado abierto/cerrado
    /// tiene que vivir afuera. Cerrada por defecto (pedido real).
    static TOP_SECTION_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Fichas que se arman de una vez; el resto aparece a medida que se baja.
const BATCH: usize = 24;

thread_local! {
    /// Íconos ya leídos (a tamaño de ficha): volver a Descargas no los decodifica de nuevo.
    static ICONS: std::cell::RefCell<std::collections::HashMap<String, Option<gtk::gdk::Texture>>> = Default::default();
}

fn icon_texture(path: &str) -> Option<gtk::gdk::Texture> {
    if let Some(found) = ICONS.with(|c| c.borrow().get(path).cloned()) {
        return found;
    }
    // El doble de la caja de 48: nítido también con escala de pantalla.
    let texture = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(path, 96, 96, true).ok().map(|p| gtk::gdk::Texture::for_pixbuf(&p));
    ICONS.with(|c| c.borrow_mut().insert(path.to_string(), texture.clone()));
    texture
}

/// La sección "Apps y juegos instalados". Con `groups` en None (todavía buscando) sale al
/// instante con su título; las fichas se arman recién con la sección abierta y de a tandas.
pub fn build_section(
    window: &gtk::Window,
    groups: Option<&[AppGroup]>,
    on_changed: impl Fn() + 'static + Clone,
    on_navigate: impl Fn(String) + 'static + Clone,
) -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
    section.set_margin_all(10);
    // Marca para main.rs: los gestos del envoltorio del panel (goma
    // elástica, menú de fondo) chequean esta clase para NO robarle los
    // clics a nada de esta sección — los headers de categoría son Boxes,
    // no Buttons, así que el chequeo viejo "¿hay un Button ancestro?" no
    // los cubría y el claim de espacio vacío los cancelaba (::cancel):
    // por eso las categorías no contraían (bug real reportado).
    section.add_css_class("installed-apps-section");

    if groups.is_some_and(|g| g.iter().all(|g| g.items.is_empty())) {
        return section;
    }

    section.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

    // Encabezado GENERAL clicable — pedido real: "permite hacer clic en
    // 'apps y juegos instalados' para ocultar completamente todas las
    // apps y listas de ese modo". Antes solo cada CATEGORÍA (Steam,
    // Flatpak...) se podía contraer por separado (ver el chevron de más
    // abajo, ya existía) — esto agrega un segundo nivel: un solo clic acá
    // arriba contrae/expande TODA la sección de una (todas las
    // categorías juntas), mismo patrón de Revealer + chevron que ya
    // usaba cada categoría.
    let top_header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    top_header.set_cursor_from_name(Some("pointer"));
    let top_open = TOP_SECTION_OPEN.with(|c| c.get());
    let top_chevron = gtk::Image::from_icon_name(if top_open { "pan-down-symbolic" } else { "pan-end-symbolic" });
    top_header.append(&top_chevron);
    top_header.append(&gtk::Label::builder().label(crate::i18n::tr("Apps y juegos instalados")).halign(gtk::Align::Start).css_classes(["heading"]).build());
    section.append(&top_header);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let top_revealer = gtk::Revealer::new();
    top_revealer.set_transition_type(gtk::RevealerTransitionType::SlideDown);
    top_revealer.set_transition_duration(110);
    top_revealer.set_reveal_child(top_open);
    top_revealer.set_child(Some(&body));
    section.append(&top_revealer);
    {
        let top_revealer = top_revealer.clone();
        let top_chevron = top_chevron.clone();
        let click = gtk::GestureClick::new();
        click.connect_pressed(move |_, _, _, _| {
            let now_open = !top_revealer.reveals_child();
            TOP_SECTION_OPEN.with(|c| c.set(now_open));
            top_revealer.set_reveal_child(now_open);
            top_chevron.set_icon_name(Some(if now_open { "pan-down-symbolic" } else { "pan-end-symbolic" }));
        });
        top_header.add_controller(click);
    }

    let Some(groups) = groups else {
        let searching = gtk::Label::builder().label(crate::i18n::tr("Buscando apps y juegos…")).halign(gtk::Align::Center).css_classes(["dim-label"]).build();
        body.append(&searching);
        return section;
    };
    let groups_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.append(&groups_box);
    // Marca el final de lo armado: cuando está por verse, se agrega la tanda siguiente.
    let tail = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tail.set_height_request(1);
    body.append(&tail);

    let window = window.clone();
    let start_group = move |group: &AppGroup| -> Box<dyn Fn(&InstalledItem)> {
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
        groups_box.append(&header);

        let flow = gtk::FlowBox::new();
        flow.set_selection_mode(gtk::SelectionMode::None);
        // Homogéneo — auditoría 2ª vuelta: sin esto cada celda medía lo
        // que pide su contenido NATURAL, y el natural de un Picture es el
        // tamaño del archivo de ícono (puede ser 512px): de ahí las
        // columnas de anchos raros ("las primeras 2 muy largas y la última
        // muy pequeña") y las categorías que caían a 1 columna (un solo
        // ícono gigante se comía la fila entera). Homogéneo + íconos con
        // caja fija (abajo) = todas las celdas iguales siempre.
        flow.set_homogeneous(true);
        // Centrado del flujo: con halign Center, el FlowBox mide su ancho
        // natural (las celdas que de verdad hay) y se centra — una sola
        // app (AppImage) o una fila corta quedan centradas en vez de
        // pegadas a la izquierda; una fila llena se ve igual que antes.
        flow.set_halign(gtk::Align::Center);
        flow.set_max_children_per_line(8);
        // Aire extra — pedido real: "las apps están muy apretadas, los
        // nombres se ven muy cortos". Celda más ancha + más espacio entre
        // celdas (el ícono sigue en su caja fija de 48, lo que crece es el
        // margen de texto).
        flow.set_row_spacing(10);
        flow.set_column_spacing(10);
        // Anti-doble-lanzamiento compartido por TODAS las celdas de este
        // grupo: mismo camino que last_activation en AppModel — un clic
        // de 3 presiones dispara el handler dos veces y un juego de
        // Steam/una app se lanzaba dos veces en fila ("lo cierro y se
        // vuelve a abrir solo" era la segunda instancia esperando detrás).
        let launch_debounce: std::rc::Rc<std::cell::Cell<Option<(std::time::Instant, String)>>> = Default::default();
        // UN solo menú contextual por grupo, parented al FlowBox (widget
        // estable, fuera de las celdas) — bug reportado: "los dropdowns de
        // la lista de apps no funcionan" después de volver las celdas Boxes
        // planos. El patrón ahora es exactamente el del listado de archivos
        // (context_popover en main.rs): un Popover sobre un widget estable
        // de larga vida + set_pointing_to con el rectángulo de la celda
        // traducido a coordenadas del padre. Antes el Popover vivía pegado
        // a la celda (un Box adentro de un FlowBoxChild adentro del
        // FlowBox, todo centrado con halign Center) — análogo frágil.
        let context_popover = gtk::Popover::new();
        context_popover.set_has_arrow(true);
        // El padre es una Box envoltorio, NUNCA el FlowBox: un widget que no es FlowBoxChild
        // dentro de un FlowBox cuelga el `while first_child { remove }` de GTK al destruirlo
        // (bucle infinito de "Tried to remove non-child", ver las notas de desarrollo).
        let flow_wrap = gtk::Box::new(gtk::Orientation::Vertical, 0);
        flow_wrap.append(&flow);
        crate::helpers::pin_popover(&context_popover, &flow_wrap);
        let revealer = gtk::Revealer::new();
        revealer.set_transition_type(gtk::RevealerTransitionType::SlideDown);
        revealer.set_transition_duration(110);
        revealer.set_reveal_child(true);
        revealer.set_child(Some(&flow_wrap));
        groups_box.append(&revealer);

        let click = gtk::GestureClick::new();
        click.connect_pressed(move |_, _, _, _| {
            let now_open = !revealer.reveals_child();
            revealer.set_reveal_child(now_open);
            chevron.set_icon_name(Some(if now_open { "pan-down-symbolic" } else { "pan-end-symbolic" }));
        });
        header.add_controller(click);

        let (window, on_changed, on_navigate) = (window.clone(), on_changed.clone(), on_navigate.clone());
        let group = AppGroup { source: group.source.clone(), items: Vec::new() };
        Box::new(move |item: &InstalledItem| {
            let cell = gtk::Box::new(gtk::Orientation::Vertical, 4);
            cell.set_width_request(116);
            // Misma técnica que sidebar.rs/entry_row.rs: los íconos de
            // archivo van en Picture con content-fit Contain, pero dentro
            // de una caja Overlay con hijo fijo de 48x48 — el ancho NATURAL
            // de un Picture es el del archivo (512px en muchos íconos) y
            // width_request solo es un piso: sin la caja fija, el natural
            // gigante rompía el ancho de las celdas (ver el comentario en
            // el FlowBox). El hijo fijo del Overlay define el tamaño; el
            // Picture agregado con add_overlay no participa en el cálculo.
            let icon_widget: gtk::Widget = {
                let overlay = gtk::Overlay::new();
                let fixed = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                fixed.set_width_request(48);
                fixed.set_height_request(48);
                overlay.set_child(Some(&fixed));
                // Sin ícono propio (o con uno que ya no está): el genérico de programa, buscado
                // también en los temas de respaldo para no mostrar el cuadro roto.
                let texture = item.icon_path.as_deref().and_then(icon_texture).or_else(|| {
                    ["application-default-icon", "application-x-executable"]
                        .iter()
                        .find_map(|n| waypoint_core::icon_resolve::resolve_app_icon(n, 128))
                        .as_deref()
                        .and_then(icon_texture)
                });
                match texture {
                    Some(texture) => {
                        let pic = gtk::Picture::for_paintable(&texture);
                        pic.set_content_fit(gtk::ContentFit::Contain);
                        pic.set_can_shrink(true);
                        pic.set_halign(gtk::Align::Fill);
                        pic.set_valign(gtk::Align::Fill);
                        overlay.add_overlay(&pic);
                    }
                    None => {
                        let img = gtk::Image::from_icon_name("application-x-executable");
                        img.set_pixel_size(48);
                        img.set_halign(gtk::Align::Center);
                        img.set_valign(gtk::Align::Center);
                        overlay.add_overlay(&img);
                    }
                }
                overlay.set_halign(gtk::Align::Center);
                overlay.upcast()
            };
            cell.append(&icon_widget);
            let lbl = gtk::Label::new(Some(&item.name));
            lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            lbl.set_max_width_chars(18);
            lbl.set_justify(gtk::Justification::Center);
            cell.append(&lbl);

            // Bug real reportado: "cada elemento tiene por algún motivo 2
            // cajas, la azul de hover normal y una gris un poco más chica
            // que abre la app". Eran DOS cajas interactivas apiladas: el
            // FlowBoxChild de afuera (hover azul del CSS propio de la app)
            // y un gtk::Button "flat" de adentro (hover gris del tema) que
            // además lanzaba la app con UN solo clic. Ahora la celda es un
            // Box plano — UNA sola caja. La vía child_activated del
            // FlowBox queda descartada: con SelectionMode::None su
            // comportamiento no está garantizado — mismo patrón que
            // grid_entry_row: GestureClick propio que dispara en la 2ª
            // presión, igual que abrir un archivo en el explorador.
            {
                let source = group.source.clone();
                let path = item.path.clone();
                let app_id = item.app_id.clone();
                let dbl = gtk::GestureClick::new();
                dbl.set_button(1);
                {
                    let window_for_alert = window.clone();
                    let debounce = launch_debounce.clone();
                    let source = source.clone();
                    let path = path.clone();
                    let app_id = app_id.clone();
                    dbl.connect_pressed(move |_, n_press, _, _| {
                        if n_press == 2 {
                            // Ventana anti-duplicados de 500ms por ruta
                            // (ver launch_debounce arriba).
                            const LAUNCH_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(500);
                            let now = std::time::Instant::now();
                            if let Some((when, prev_path)) = debounce.take() {
                                if prev_path == path && now.duration_since(when) < LAUNCH_DEBOUNCE {
                                    debounce.set(Some((when, prev_path)));
                                    return;
                                }
                            }
                            debounce.set(Some((now, path.clone())));
                            // Bug real: el error se tragaba en silencio ("no
                            // pasa nada") — un juego de Steam con app_id
                            // no resuelto, un binario que ya no está... ahora
                            // avisa con el motivo exacto.
                            if let Err(e) = downloads_view::launch_installed_item(source.clone(), path.clone(), app_id.clone()) {
                                crate::dialogs::alert(&window_for_alert, "No se pudo abrir", &e);
                            }
                        }
                    });
                }
                cell.add_controller(dbl);
            }

            // Soltar archivos sobre una app: la abre CON ellos (solo apps normales, Flatpak y AppImage).
            if matches!(group.source.as_str(), "Aplicaciones" | "Flatpak" | "AppImage") {
                let drop = gtk::DropTarget::new(gtk::glib::Type::INVALID, gtk::gdk::DragAction::COPY | gtk::gdk::DragAction::MOVE);
                drop.set_types(crate::dnd::drop_types());
                {
                    let cell = cell.clone();
                    drop.connect_enter(move |_, _, _| {
                        cell.add_css_class("drop-ok");
                        gtk::gdk::DragAction::COPY
                    });
                    drop.connect_motion(|_, _, _| gtk::gdk::DragAction::COPY);
                }
                {
                    let cell = cell.clone();
                    drop.connect_leave(move |_| cell.remove_css_class("drop-ok"));
                }
                let (window, source, path, app_id) = (window.clone(), group.source.clone(), item.path.clone(), item.app_id.clone());
                let cell_for_drop = cell.clone();
                drop.connect_drop(move |_, value, _, _| {
                    cell_for_drop.remove_css_class("drop-ok");
                    let Some(raw) = crate::dnd::payload_from_value(value) else { return false };
                    let (files, _) = crate::dnd::parse(&raw);
                    if files.is_empty() {
                        return false;
                    }
                    if let Err(e) = downloads_view::launch_installed_item_with_files(source.clone(), path.clone(), app_id.clone(), &files) {
                        crate::dialogs::alert(&window, "No se pudo abrir", &e);
                    }
                    true
                });
                cell.add_controller(drop);
            }

            // Popover armado UNA sola vez acá (no adentro del gesture de
            // clic derecho, que se dispara en cada clic) — mismo criterio
            // que el resto de la app (context_popover, rename_popover en
            // main.rs) y que add_removable_row en sidebar.rs. Antes cada
            // clic derecho creaba un Popover nuevo y lo dejaba colgado del
            // botón sin liberarse nunca — bug real: clickear muchas veces
            // el mismo ícono en una sesión larga acumulaba Popovers
            // huérfanos en el árbol de widgets.
            let name = item.name.clone();
            let source = group.source.clone();
            let path = item.path.clone();
            let app_id = item.app_id.clone();
            // El CONTENIDO del menú es por ítem (los botones capturan la
            // ruta/origen de ESTA app) — el Popover es único y compartido
            // (arriba); acá solo se arma el Box y en el clic derecho se le
            // asigna como hijo, se apunta a la celda y se abre.
            let menu = gtk::Box::new(gtk::Orientation::Vertical, 2);

            let open_btn = gtk::Button::builder().label(crate::i18n::tr("Abrir")).css_classes(["flat"]).build();
                let loc_btn = gtk::Button::builder().label(crate::i18n::tr("Abrir ubicación")).css_classes(["flat"]).build();
                let rename_btn = gtk::Button::builder().label(crate::i18n::tr("Cambiar nombre…")).css_classes(["flat"]).build();
                let del_btn = gtk::Button::builder().label(crate::i18n::tr("Eliminar…")).css_classes(["flat", "destructive-action"]).build();
                menu.append(&open_btn);
                menu.append(&loc_btn);
                menu.append(&rename_btn);
                menu.append(&del_btn);

                {
                    let source = source.clone();
                    let path = path.clone();
                    let app_id = app_id.clone();
                    let popover = context_popover.clone();
                    let window_for_alert = window.clone();
                    open_btn.connect_clicked(move |_| {
                        popover.popdown();
                        if let Err(e) = downloads_view::launch_installed_item(source.clone(), path.clone(), app_id.clone()) {
                            crate::dialogs::alert(&window_for_alert, "No se pudo abrir", &e);
                        }
                    });
                }
                {
                    let path = path.clone();
                    let popover = context_popover.clone();
                    let on_navigate = on_navigate.clone();
                    loc_btn.connect_clicked(move |_| {
                        popover.popdown();
                        // Bug real reportado: "el botón de 'abrir
                        // ubicación' en una app con el modo simple, no
                        // funciona, da un error diciendo 'No se ha
                        // podido leer el archivo flatpak://...'" — para
                        // Flatpak, `path` NUNCA fue una ruta de archivo
                        // de verdad (es la URI sintética "flatpak://
                        // <id>", ver downloads_view::flatpak_apps), así
                        // que pedirle a open_path que la abra directo
                        // tenía que fallar siempre. Se resuelve acá al
                        // .desktop real que Flatpak exporta.
                        let real_path = if let Some(stripped) = path.strip_prefix("flatpak://") {
                            waypoint_core::downloads_view::flatpak_desktop_path(stripped)
                        } else {
                            Some(path.clone())
                        };
                        // Pedido real: "ahora abre bien la ubicación del
                        // archivo, pero quiero que también lo abra
                        // seleccionado" — antes esto lanzaba open_path
                        // sobre la carpeta CONTENEDORA (un proceso nuevo,
                        // vía xdg-open, que ni sabe qué archivo resaltar
                        // adentro). Ahora le pide a ESTA MISMA ventana
                        // que navegue al ARCHIVO (no a la carpeta) — el
                        // mismo AppMsg::Navigate que ya usa la barra de
                        // dirección detecta que es un archivo, entra a
                        // la carpeta que lo contiene y lo deja
                        // seleccionado ahí.
                        if let Some(real_path) = real_path {
                            on_navigate(real_path);
                        }
                    });
                }
                {
                    // "Aplicaciones" (apps.rs, .desktop real) Y "Flatpak"
                    // (que TAMBIÉN exporta un .desktop real de verdad,
                    // ver downloads_view::flatpak_desktop_path — no es
                    // sintético como Steam/Heroic/AppImage) pisan el
                    // .desktop de verdad (apps::rename_app) — el nombre
                    // nuevo se ve en CUALQUIER lado que lea ese archivo
                    // (buscador de KDE, "Abrir con..."), no solo acá.
                    // Pedido real: "que el cambiar nombre afecte cómo se
                    // ve la app en todos lados, no solo en esa vista".
                    // Bug real reportado: Flatpak había quedado lumpeada
                    // con Steam/Heroic/AppImage en la rama "cosmético
                    // nada más" — "renombré Sober a Roblox, pero en el
                    // buscador de KDE sigue apareciendo como Sober". El
                    // id que necesita apps::rename_app es el NOMBRE DE
                    // ARCHIVO del .desktop ("org.vinegarhq.Sober.desktop")
                    // — el app_id de Flatpak (downloads_view.rs) es el
                    // identificador SIN el ".desktop" al final.
                    // Steam/Heroic/AppImage siguen sin tener casi nunca
                    // un .desktop real que pisar — para esos sigue siendo
                    // cosmético nada más, guardado aparte por ruta
                    // (installed_overrides.rs).
                    let source = source.clone();
                    let path = path.clone();
                    let app_id = app_id.clone();
                    let name = name.clone();
                    let window = window.clone();
                    let on_changed = on_changed.clone();
                    let popover = context_popover.clone();
                    rename_btn.connect_clicked(move |_| {
                        popover.popdown();
                        let source = source.clone();
                        let path = path.clone();
                        let app_id = app_id.clone();
                        let on_changed = on_changed.clone();
                        let has_real_desktop = source == "Aplicaciones" || source == "Flatpak";
                        // Pedido real (revisión de comodidad): "renombrar
                        // a veces es solo cosmético sin avisarlo" — mismo
                        // diálogo, misma etiqueta, para las dos fuentes
                        // antes; ahora el texto de arriba del campo dice
                        // el alcance real de este cambio en cada caso.
                        let label = if has_real_desktop {
                            "Nombre (se actualiza en toda la app, no solo aquí):"
                        } else {
                            "Nombre (solo cosmético, solo se ve aquí dentro):"
                        };
                        crate::dialogs::prompt_text(&window, "Cambiar nombre", label, &name, move |new_name| {
                            if has_real_desktop {
                                if let Some(id) = app_id.clone() {
                                    let filename = if source == "Flatpak" { format!("{id}.desktop") } else { id };
                                    let _ = waypoint_core::apps::rename_app(filename, new_name);
                                }
                            } else {
                                let _ = waypoint_core::installed_overrides::set(path.clone(), new_name);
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
                    let popover = context_popover.clone();
                    del_btn.connect_clicked(move |_| {
                        popover.popdown();
                        let source = source.clone();
                        let path = path.clone();
                        let app_id = app_id.clone();
                        let on_changed = on_changed.clone();
                        let window_for_alert = window.clone();
                        crate::dialogs::confirm(
                            &window,
                            "Eliminar",
                            &format!("¿Eliminar '{name}'? Esto puede borrar la app de verdad, no solo un acceso directo."),
                            "Eliminar",
                            true,
                            move || {
                            // flatpak uninstall puede tardar MINUTOS (borra
                            // la app y a veces runtimes enteros) — corría
                            // sincrónico en el handler con la ventana
                            // congelada todo ese tiempo. Ahora corre en un
                            // hilo y el resultado vuelve al hilo de GTK por
                            // canal + sondeo (mismo patrón que
                            // dialogs.rs/preferences.rs: los widgets no son
                            // Send).
                            let (tx, rx) = std::sync::mpsc::channel::<Option<String>>();
                            // El callback de confirm es Fn (captura por
                            // referencia): clonar ANTES para que el hilo se
                            // pueda llevar su propia copia.
                            let source2 = source.clone();
                            let path2 = path.clone();
                            let app_id2 = app_id.clone();
                            std::thread::spawn(move || {
                                let _ = tx.send(downloads_view::uninstall_installed_item(source2, path2, app_id2).err());
                            });
                            // El callback de confirm es Fn (puede dispararse
                            // más de una vez) — no puede MOVER sus capturas
                            // al closure del sondeo, hay que clonarlas acá.
                            let window_for_alert = window_for_alert.clone();
                            let on_changed = on_changed.clone();
                            gtk::glib::source::timeout_add_local(std::time::Duration::from_millis(200), move || match rx.try_recv() {
                                Ok(Some(e)) => {
                                    crate::dialogs::alert(&window_for_alert, "No se pudo eliminar", &e);
                                    on_changed();
                                    gtk::glib::ControlFlow::Break
                                }
                                Ok(None) => {
                                    on_changed();
                                    gtk::glib::ControlFlow::Break
                                }
                                Err(std::sync::mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
                                Err(std::sync::mpsc::TryRecvError::Disconnected) => gtk::glib::ControlFlow::Break,
                            });
                        },
                        );
                    });
                }

            // Clic derecho → el menú compartido del grupo, apuntando a
            // ESTA celda. El claim evita que la secuencia siga burbujeando
            // (mismo criterio que el GestureClick del menú de fondo en
            // main.rs); set_pointing_to usa la celda traducida a
            // coordenadas del padre del Popover (el FlowBox) — sin esto el
            // ancla por defecto es la celda misma y depende de que el
            // widget esté en un estado "limpio" para calcular bien.
            let gesture = gtk::GestureClick::new();
            gesture.set_button(3);
            {
                let popover = context_popover.clone();
                let flow = flow_wrap.clone();
                let menu = menu.clone();
                gesture.connect_pressed(move |g, _, _, _| {
                    g.set_state(gtk::EventSequenceState::Claimed);
                    if let Some(cell_w) = g.widget() {
                        popover.set_child(Some(&menu));
                        if let Some((dx, dy)) = cell_w.translate_coordinates(&flow, 0.0, 0.0) {
                            popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(
                                dx as i32,
                                dy as i32,
                                cell_w.width(),
                                cell_w.height(),
                            )));
                        }
                        popover.popup();
                    }
                });
            }
            cell.add_controller(gesture);

            flow.insert(&cell, -1);
        })
    };

    fill_on_demand(&section, &top_revealer, &tail, groups.to_vec(), start_group);
    section
}

/// Agrega las fichas de a tandas: la primera al abrirse la sección y las siguientes cuando el
/// final de lo ya armado se acerca a la parte visible.
fn fill_on_demand(
    section: &gtk::Box,
    revealer: &gtk::Revealer,
    tail: &gtk::Box,
    groups: Vec<AppGroup>,
    start_group: impl Fn(&AppGroup) -> Box<dyn Fn(&InstalledItem)> + 'static,
) {
    let mut group = 0usize;
    let mut item = 0usize;
    let mut add: Option<Box<dyn Fn(&InstalledItem)>> = None;
    let mut next_batch = move || -> bool {
        let mut built = 0;
        while built < BATCH {
            let Some(g) = groups.get(group) else { return false };
            if item >= g.items.len() {
                group += 1;
                item = 0;
                add = None;
                continue;
            }
            let add = add.get_or_insert_with(|| start_group(g));
            add(&g.items[item]);
            item += 1;
            built += 1;
        }
        true
    };
    let (section, revealer, tail) = (section.downgrade(), revealer.downgrade(), tail.downgrade());
    let mut first = true;
    let mut tick = move || -> gtk::glib::ControlFlow {
        let (Some(_), Some(revealer), Some(tail)) = (section.upgrade(), revealer.upgrade(), tail.upgrade()) else { return gtk::glib::ControlFlow::Break };
        if !revealer.reveals_child() {
            return gtk::glib::ControlFlow::Continue;
        }
        if !first {
            // ¿El final de lo armado está a menos de una pantalla de verse?
            let Some(scroller) = tail.ancestor(gtk::ScrolledWindow::static_type()) else { return gtk::glib::ControlFlow::Continue };
            if !tail.is_mapped() {
                return gtk::glib::ControlFlow::Continue;
            }
            let near = tail.compute_bounds(&scroller).is_some_and(|b| f64::from(b.y()) < f64::from(scroller.height()) + 250.0);
            if !near {
                return gtk::glib::ControlFlow::Continue;
            }
        }
        first = false;
        if next_batch() {
            gtk::glib::ControlFlow::Continue
        } else {
            gtk::glib::ControlFlow::Break
        }
    };
    // La primera tanda sale ya; las demás se revisan varias veces por segundo.
    if tick() == gtk::glib::ControlFlow::Continue {
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(60), tick);
    }
}
