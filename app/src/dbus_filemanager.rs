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

/// `on_show(rutas, seleccionar)`: abrir cada ruta en una pestaña nueva;
/// `seleccionar` = true cuando son archivos (ShowItems) y hay que dejarlos
/// resaltados en su carpeta.
pub fn start(on_show: impl Fn(Vec<String>, bool) + 'static) {
    let on_show = std::rc::Rc::new(on_show);
    gio::bus_own_name(
        gio::BusType::Session,
        "org.freedesktop.FileManager1",
        gio::BusNameOwnerFlags::NONE,
        move |connection, _name| {
            let Ok(info) = gio::DBusNodeInfo::for_xml(XML) else { return };
            let Some(iface) = info.lookup_interface(INTERFACE) else { return };
            let on_show = on_show.clone();
            let _ = connection
                .register_object(OBJECT_PATH, &iface)
                .method_call(move |_conn, _sender, _path, _iface, method, params, invocation| {
                    let (uris, _startup): (Vec<String>, String) = match params.get() {
                        Some(v) => v,
                        None => {
                            invocation.return_dbus_error("org.freedesktop.DBus.Error.InvalidArgs", "Argumentos inválidos");
                            return;
                        }
                    };
                    let paths: Vec<String> = uris.iter().filter_map(|u| gio::File::for_uri(u).path()).map(|p| p.to_string_lossy().to_string()).collect();
                    match method {
                        "ShowFolders" => on_show(paths, false),
                        // ShowItemProperties se trata igual que ShowItems: lleva al archivo.
                        "ShowItems" | "ShowItemProperties" => on_show(paths, true),
                        _ => {}
                    }
                    invocation.return_value(None);
                })
                .build();
        },
        |_connection, _name| {},
        |_connection, _name| {},
    );
}
