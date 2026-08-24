// Punto de entrada nativo — toda la lógica real vive en lib.rs (así el
// crate también se puede usar como librería, patrón estándar de Tauri 2).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    explorador_lib::run();
}
