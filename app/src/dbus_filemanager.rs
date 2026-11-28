// Interfaz D-Bus estándar `org.freedesktop.FileManager1`: es lo que usan otras
// apps (navegadores, Discord, Steam, visores...) para su opción "Mostrar en
// la carpeta" / "Abrir carpeta contenedora". Sin esto, esas apps le piden el
// servicio a Dolphin aunque Waypoint Explorer sea el explorador predeterminado.
//
// Se implementa con GDBus (viene con gtk4-rs, sin dependencias nuevas). Cada
// instancia de Waypoint Explorer pide el nombre; GDBus los encola, así que el
// servicio lo tiene UNA instancia a la vez y, si esa se cierra, la siguiente
// toma el relevo sola.
use gtk::gio;
use gtk::prelude::*;

const OBJECT_PATH: &str = "/org/freedesktop/FileManager1";
const INTERFACE: &str = "org.freedesktop.FileManager1";
const XML: &str = r#"
<node>
  <interface name="org.freedesktop.FileManager1">
    <method name="ShowFolders">
      <arg type="as" name="URIs" direction="in"/>
      <arg type="s" name="StartupId" direction="in"/>
    </method>
    <method name="ShowItems">
      <arg type="as" name="URIs" direction="in"/>
      <arg type="s" name="StartupId" direction="in"/>
    </method>
    <method name="ShowItemProperties">
      <arg type="as" name="URIs" direction="in"/>
      <arg type="s" name="StartupId" direction="in"/>
    </method>
  </interface>
</node>"#;

type ShowHandler = std::rc::Rc<dyn Fn(Vec<String>, bool, String)>;

thread_local! {
    /// Quien abre las rutas (hilo principal); None hasta que existe la primera ventana.
    static HANDLER: std::cell::RefCell<Option<ShowHandler>> = const { std::cell::RefCell::new(None) };
    /// Pedidos que llegaron antes de que hubiera ventana.
    static PENDING: std::cell::RefCell<Vec<(Vec<String>, bool, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Corre en el hilo principal.
fn dispatch(paths: Vec<String>, select: bool, startup: String) {
    let handler = HANDLER.with(|h| h.borrow().clone());
    match handler {
        Some(f) => f(paths, select, startup),
        None => PENDING.with(|p| p.borrow_mut().push((paths, select, startup))),
    }
}

/// Registra quién abre las rutas (`rutas`, `seleccionar`: true cuando son archivos de ShowItems
/// y hay que dejarlos resaltados; y la ficha de activación que mandó la otra app) y entrega lo
/// que llegó antes de tener ventana.
pub fn set_handler(on_show: impl Fn(Vec<String>, bool, String) + 'static) {
    HANDLER.with(|h| *h.borrow_mut() = Some(std::rc::Rc::new(on_show)));
    let pending: Vec<_> = PENDING.with(|p| p.borrow_mut().drain(..).collect());
    for (paths, select, startup) in pending {
        dispatch(paths, select, startup);
    }
}

/// Pide el nombre D-Bus y atiende las llamadas desde un HILO PROPIO, antes de iniciar GTK.
/// Así la respuesta no depende del hilo principal: el portal de escritorio llama a
/// `ShowItems` de forma síncrona (activando esta app) y, si la app tarda en contestar mientras
/// ella misma le pide cosas al portal al arrancar, ambos se esperan 25 s (la app tardaba casi
/// un minuto en abrir y los Meta+E se acumulaban). Se contesta de inmediato y el pedido se
/// entrega al hilo principal.
pub fn start_early() {
    let _ = std::thread::Builder::new().name("filemanager1".into()).spawn(|| {
        let ctx = gtk::glib::MainContext::new();
        let _ = ctx.with_thread_default(|| {
            gio::bus_own_name(
                gio::BusType::Session,
                "org.freedesktop.FileManager1",
                gio::BusNameOwnerFlags::NONE,
                move |connection, _name| {
                    let Ok(info) = gio::DBusNodeInfo::for_xml(XML) else { return };
                    let Some(iface) = info.lookup_interface(INTERFACE) else { return };
                    let _ = connection
                        .register_object(OBJECT_PATH, &iface)
                        .method_call(move |_conn, _sender, _path, _iface, method, params, invocation| {
                            let (uris, startup): (Vec<String>, String) = match params.get() {
                                Some(v) => v,
                                None => {
                                    invocation.return_dbus_error("org.freedesktop.DBus.Error.InvalidArgs", "Argumentos inválidos");
                                    return;
                                }
                            };
                            let paths: Vec<String> = uris.iter().filter_map(|u| gio::File::for_uri(u).path()).map(|p| p.to_string_lossy().to_string()).collect();
                            let select = match method {
                                "ShowFolders" => Some(false),
                                // ShowItemProperties se trata igual que ShowItems: lleva al archivo.
                                "ShowItems" | "ShowItemProperties" => Some(true),
                                _ => None,
                            };
                            invocation.return_value(None);
                            if let Some(select) = select {
                                gtk::glib::MainContext::default().invoke(move || dispatch(paths, select, startup));
                            }
                        })
                        .build();
                },
                |_connection, _name| {},
                |_connection, _name| {},
            );
            gtk::glib::MainLoop::new(Some(&ctx), false).run();
        });
    });
}
