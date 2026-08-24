// Botón explícito en Preferencias para poner esta app como explorador
// default del sistema (spec freedesktop, comando `xdg-mime`). A propósito
// NO se aplica solo al arrancar — es un default de TODO el sistema (qué
// abre "Abrir con..." en carpetas, y lo que usan otras apps que piden
// abrir una carpeta), así que lo dispara el usuario a mano, no la app por
// su cuenta. Requiere que la app esté instalada de verdad (install.sh) —
// `tauri dev` no registra el .desktop en ningún lado que xdg-mime pueda
// encontrar.

const DESKTOP_ID: &str = "com.explorador.app.desktop";

#[tauri::command]
pub fn get_default_file_manager() -> Result<String, String> {
    let output = std::process::Command::new("xdg-mime")
        .args(["query", "default", "inode/directory"])
        .output()
        .map_err(|e| format!("No se pudo ejecutar xdg-mime: {e}"))?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[tauri::command]
pub fn set_as_default_file_manager() -> Result<(), String> {
    let status = std::process::Command::new("xdg-mime")
        .args(["default", DESKTOP_ID, "inode/directory"])
        .status()
        .map_err(|e| format!("No se pudo ejecutar xdg-mime: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "xdg-mime no pudo aplicarlo — ¿está instalada la app de verdad? (./install.sh, no 'tauri dev')"
        ))
    }
}
