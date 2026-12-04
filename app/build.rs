// Número de build = segundos Unix del momento de compilar. Es monótono, no
// depende de git y es lo que compara el actualizador (updater.rs) contra la
// etiqueta `build-<número>` de la última release publicada.
fn main() {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    println!("cargo:rustc-env=WAYPOINT_BUILD_NUMBER={now}");
    // Solo se vuelve a calcular cuando cambia el código (el de la app o el del núcleo).
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=../core/src");
    println!("cargo:rerun-if-changed=build.rs");
}
