// Botón explícito en Preferencias para poner esta app como explorador
// default del sistema (spec freedesktop, comando `xdg-mime`). A propósito
// NO se aplica solo al arrancar — es un default de TODO el sistema (qué
// abre "Abrir con..." en carpetas, y lo que usan otras apps que piden
// abrir una carpeta), así que lo dispara el usuario a mano, no la app por
// su cuenta. Requiere que la app esté instalada de verdad (install.sh) —
// `tauri dev` no registra el .desktop en ningún lado que xdg-mime pueda
// encontrar.
//
// Confirmado a mano en esta máquina: SÍ funciona (queda escrito en
// ~/.config/mimeapps.list) — pero eso solo? el usuario reportó que
// Win+E le seguía abriendo Dolphin. Es porque son dos mecanismos
// TOTALMENTE aparte: xdg-mime decide qué abre "Abrir con..." o pedidos de
// otras apps; Win+E es un atajo GLOBAL DE TECLADO que KWin/kglobalaccel
// trae pre-cargado apuntando a org.kde.dolphin.desktop (la misma acción
// que arma "Atajos personalizados > Lanzar aplicación" en Configuración
// del Sistema) — cambiar la asociación de mimetype no lo toca para nada.
// take_over_win_e_shortcut() de acá abajo mueve ESE atajo de verdad, con
// la misma API de D-Bus (kglobalaccel) que usa el propio KDE — confirmado
// a mano invocando el atajo simulado (kglobalaccel → invokeShortcut) y
// viendo que lanza este binario en vez de Dolphin.

const DESKTOP_ID: &str = "com.explorador.app.desktop";

// Qt::MetaModifier (0x10000000) + Qt::Key_E (0x45) empaquetados como el
// entero que usa kglobalaccel para identificar "Meta+E" — es el mismo
// valor sea cual sea la distribución de teclado (Qt lo arma sobre el
// símbolo lógico "E", no el código físico de la tecla).
const META_E_KEYCODE: &str = "268435525";

fn kglobalaccel(method: &str, sig: &str, args: &[&str]) -> Result<String, String> {
    let mut full_args: Vec<&str> = vec!["--user", "call", "org.kde.kglobalaccel", "/kglobalaccel", "org.kde.KGlobalAccel", method, sig];
    full_args.extend_from_slice(args);
    let output = std::process::Command::new("busctl")
        .args(&full_args)
        .output()
        .map_err(|e| format!("No se pudo ejecutar busctl (¿no es KDE/KWin?): {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// true si Meta+E está apuntando a Explorador ahora mismo.
pub fn is_win_e_bound_to_explorador() -> bool {
    kglobalaccel(
        "shortcut",
        "as",
        &["4", DESKTOP_ID, "_launch", "Explorador", "Explorador"],
    )
    .map(|out| out.contains(META_E_KEYCODE))
    .unwrap_or(false)
}

/// Le saca a Dolphin (o a quien sea que lo tenga) el atajo global Meta+E
/// y se lo asigna a esta app — ver el comentario grande arriba. Solo tiene
/// sentido bajo KDE Plasma/KWin; en cualquier otro escritorio simplemente
/// no encuentra el servicio D-Bus y falla (se ignora en
/// set_as_default_file_manager, que no depende de esto para el resto).
pub fn take_over_win_e_shortcut() -> Result<(), String> {
    // 1. Registrar esta app como componente de kglobalaccel (si ya estaba
    // registrada de una sesión anterior, no pasa nada raro).
    kglobalaccel("doRegister", "as", &["4", DESKTOP_ID, "_launch", "Explorador", "Explorador"])?;
    // 2. Vaciarle el atajo a Dolphin, si lo tenía (setForeignShortcut con
    // un array de teclas de largo 0 lo desasigna). No es fatal si Dolphin
    // ni siquiera tenía uno registrado todavía.
    let _ = kglobalaccel(
        "setForeignShortcut",
        "asai",
        &["4", "org.kde.dolphin.desktop", "_launch", "Dolphin", "Dolphin", "0"],
    );
    // 3. Asignárselo a Explorador.
    kglobalaccel(
        "setForeignShortcut",
        "asai",
        &["4", DESKTOP_ID, "_launch", "Explorador", "Explorador", "1", META_E_KEYCODE],
    )?;
    Ok(())
}

pub fn get_default_file_manager() -> Result<String, String> {
    let output = std::process::Command::new("xdg-mime")
        .args(["query", "default", "inode/directory"])
        .output()
        .map_err(|e| format!("No se pudo ejecutar xdg-mime: {e}"))?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub fn is_explorador_default() -> bool {
    get_default_file_manager().map(|d| d == DESKTOP_ID).unwrap_or(false)
}

/// Registra a Explorador para activarse por D-Bus cuando otra app pide
/// `org.freedesktop.FileManager1` ("Mostrar en la carpeta"). El archivo de
/// servicio del usuario tapa al del sistema (el de Dolphin) sin tocarlo.
/// Si Explorador ya está abierto, esa instancia atiende el pedido sin lanzar nada.
fn install_dbus_activation() -> Result<(), String> {
    let home = std::env::var("HOME").map_err(|_| "sin $HOME".to_string())?;
    let dir = std::path::PathBuf::from(&home).join(".local/share/dbus-1/services");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let content = format!("[D-BUS Service]\nName=org.freedesktop.FileManager1\nExec={home}/.local/bin/explorador-gtk\n");
    std::fs::write(dir.join("org.freedesktop.FileManager1.service"), content).map_err(|e| e.to_string())
}

/// Al arrancar: si Explorador ya es el predeterminado, deja registrada la
/// activación D-Bus (para quien lo configuró antes de que existiera). No hace
/// nada si no lo es.
pub fn ensure_dbus_activation_if_default() {
    if is_explorador_default() {
        let _ = install_dbus_activation();
    }
}

pub fn set_as_default_file_manager() -> Result<(), String> {
    let status = std::process::Command::new("xdg-mime")
        .args(["default", DESKTOP_ID, "inode/directory"])
        .status()
        .map_err(|e| format!("No se pudo ejecutar xdg-mime: {e}"))?;
    if !status.success() {
        return Err("xdg-mime no pudo aplicarlo, ¿está instalada la app de verdad? (./install.sh, no 'tauri dev')".into());
    }
    // Best-effort: KDE cachea las asociaciones de mimetype en ksycoca
    // además de leer mimeapps.list — refrescarla evita que haga falta
    // cerrar sesión para que Dolphin/Plasma vean el cambio de una.
    let _ = std::process::Command::new("kbuildsycoca6").output();
    // "Mostrar en la carpeta" de otras apps (navegadores, Discord, Steam...).
    let _ = install_dbus_activation();
    // El atajo Win+E es un botón APARTE (take_over_win_e_shortcut) — a
    // pedido: son dos decisiones distintas del usuario (qué abre "Abrir
    // con..."/otras apps vs. qué hace la tecla Win+E), no algo que este
    // botón deba tocar solo sin que se lo pidan.
    Ok(())
}
