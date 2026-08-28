// Extraer archivadores — se apoya en `7z` (p7zip), que solo instalando ESE
// binario ya entiende zip/7z/rar/tar/gz/bz2/xz/etc, así que no hace falta
// una librería de Rust distinta por formato ni adivinar cuál usar según la
// extensión (mismo criterio que el resto del backend: shellear a un
// binario del sistema ya instalado en vez de sumar una dependencia pesada
// — ver xdg-mime, busctl, etc.).

use std::path::Path;

/// "archivo.tar.gz" → "archivo" — file_stem() de std solo saca la ÚLTIMA
/// extensión ("archivo.tar"), así que las dobles hay que pelarlas a mano.
fn archive_base_name(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    for suffix in [".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst", ".tar.lz"] {
        if let Some(stripped) = name.strip_suffix(suffix) {
            return stripped.to_string();
        }
    }
    path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or(name)
}

fn run_7z_extract(archive_path: &str, dest_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dest_dir).map_err(|e| format!("No se pudo crear la carpeta de destino: {e}"))?;
    let output = std::process::Command::new("7z")
        .arg("x")
        .arg(archive_path)
        .arg(format!("-o{}", dest_dir.to_string_lossy()))
        .arg("-y")
        .output()
        .map_err(|e| format!("No se pudo ejecutar 7z (¿está instalado 'p7zip'?): {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("7z no pudo extraer el archivo: {}", stderr.trim()));
    }
    Ok(())
}

/// Extrae en una carpeta nueva AL LADO del archivador, con su mismo
/// nombre (sin extensión) — así "Extraer aquí" nunca desparrama archivos
/// sueltos en la carpeta actual, sea cual sea el contenido real del
/// archivador. Devuelve la ruta de la carpeta creada.
#[tauri::command]
pub fn extract_archive_here(archive_path: String) -> Result<String, String> {
    let path = Path::new(&archive_path);
    let parent = path.parent().ok_or("Ruta inválida")?;
    let base = archive_base_name(path);
    let mut dest = parent.join(&base);
    let mut i = 2;
    while dest.exists() {
        dest = parent.join(format!("{base} ({i})"));
        i += 1;
    }
    run_7z_extract(&archive_path, &dest)?;
    Ok(dest.to_string_lossy().to_string())
}

/// "Extraer en…" — el usuario ya eligió la carpeta destino (diálogo del
/// lado del frontend), acá solo se extrae ahí directo (sin subcarpeta
/// extra — el destino YA es una carpeta que el usuario eligió a propósito
/// para esto).
#[tauri::command]
pub fn extract_archive_to(archive_path: String, dest_dir: String) -> Result<(), String> {
    run_7z_extract(&archive_path, Path::new(&dest_dir))
}
