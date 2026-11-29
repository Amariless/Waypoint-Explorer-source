// "Compartir" — Linux no tiene un share sheet universal como Android/iOS
// (KDE tiene el framework Purpose, pero es un plugin de Qt/QML sin CLI
// propia, no vale la pena esa integración para esto). En cambio se
// shellea a los binarios puntuales que SÍ existen y son reales en esta
// máquina — verificado que los tres están instalados antes de escribir
// esto: correo (xdg-email, spec freedesktop), Bluetooth (bluedevil-
// sendfile, KDE) y KDE Connect (kdeconnect-cli, para mandarlo al
// celular vinculado). WhatsApp queda afuera a propósito: no tiene ningún
// mecanismo de línea de comandos ni protocolo público para adjuntar un
// archivo local, ni en su cliente de escritorio ni en WhatsApp Web.

use serde::{Deserialize, Serialize};

/// ¿Está instalado el programa que hace ese envío? (`xdg-email`, `bluedevil-sendfile`, `kdeconnect-cli`).
pub fn tool_available(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

pub fn share_via_email(path: String) -> Result<(), String> {
    std::process::Command::new("xdg-email")
        .arg("--attach")
        .arg(&path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("No se pudo abrir el cliente de correo: {e}"))
}

pub fn share_via_bluetooth(path: String) -> Result<(), String> {
    std::process::Command::new("bluedevil-sendfile")
        .arg(&path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("No se pudo abrir el envío por Bluetooth (¿está instalado 'bluedevil'?): {e}"))
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct KdeConnectDevice {
    pub id: String,
    pub name: String,
}

pub fn list_kdeconnect_devices() -> Vec<KdeConnectDevice> {
    let output = std::process::Command::new("kdeconnect-cli")
        .args(["-l", "--id-name-only"])
        .output();
    let Ok(output) = output else { return Vec::new() };
    if !output.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let (id, name) = line.split_once(' ')?;
            // trim del nombre: un dispositivo con doble espacio en la salida
            // de kdeconnect-cli quedaba con un espacio inicial pegado.
            let name = name.trim();
            if id.is_empty() || name.is_empty() {
                return None;
            }
            Some(KdeConnectDevice { id: id.to_string(), name: name.to_string() })
        })
        .collect()
}

pub fn share_via_kdeconnect(path: String, device_id: String) -> Result<(), String> {
    let status = std::process::Command::new("kdeconnect-cli")
        .arg("--share")
        .arg(&path)
        .arg("-d")
        .arg(&device_id)
        .status()
        .map_err(|e| format!("No se pudo ejecutar kdeconnect-cli: {e}"))?;
    if !status.success() {
        return Err("KDE Connect no pudo mandar el archivo".into());
    }
    Ok(())
}
