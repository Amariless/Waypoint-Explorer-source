// Ícono real de la app — el mismo PNG que ya usa la versión Tauri
// (src-tauri/icons/), incrustado en el binario con include_bytes! así no
// depende de ninguna ruta en disco (funciona corrido desde cualquier
// carpeta, instalado o no). Se usa para: el botón de arriba a la
// izquierda (barra de título propia) y, mejor esfuerzo, la barra de
// tareas (instalando una copia en el tema de íconos del usuario, ver
// install_taskbar_icon_best_effort).
const ICON_BYTES: &[u8] = include_bytes!("../../../src-tauri/icons/128x128.png");

pub fn texture() -> gtk::gdk::Texture {
    let bytes = gtk::glib::Bytes::from_static(ICON_BYTES);
    gtk::gdk::Texture::from_bytes(&bytes).expect("el ícono embebido no es un PNG válido")
}

/// Instala una copia del ícono en ~/.local/share/icons/hicolor/... bajo
/// el nombre "explorador-gtk" — sin esto, `Window::set_icon_name` no
/// tiene nada que resolver y KDE/KWin no puede mostrar nada propio en la
/// barra de tareas/alternador de ventanas. Mejor esfuerzo: si algo falla
/// (sin $HOME, sin permisos) no rompe nada más, la app sigue con el
/// ícono genérico de siempre ahí.
pub fn install_taskbar_icon_best_effort() {
    let Some(home) = std::env::var_os("HOME") else { return };
    let dir = std::path::Path::new(&home).join(".local/share/icons/hicolor/128x128/apps");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let dest = dir.join("explorador-gtk.png");
    // No lo pisa si ya está — evita escribir a disco en cada arranque. Sin
    // gtk-update-icon-cache a propósito: necesita un index.theme que esta
    // carpeta de usuario no tiene (solo lo trae un tema instalado de
    // verdad), tira ruido por stderr sin lograr nada — KDE encuentra
    // íconos sueltos en hicolor/<tamaño>/apps igual, sin caché.
    if !dest.exists() {
        let _ = std::fs::write(&dest, ICON_BYTES);
    }
}
