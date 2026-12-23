// Número de build = segundos Unix del momento de compilar. Es monótono, no
// depende de git y es lo que compara el actualizador (updater.rs) contra la
// etiqueta `build-<número>` de la última release publicada.
fn main() {
    // Una compilación para publicar (release.sh pone WAYPOINT_RELEASE=1) no sale sin la clave pública con
    // la que las copias instaladas comprueban las actualizaciones.
    let key = std::fs::read_to_string("updater.pub").unwrap_or_default();
    if std::env::var_os("WAYPOINT_RELEASE").is_some() && std::env::var_os("WAYPOINT_ALLOW_UNSIGNED").is_none() && key.trim().is_empty() {
        panic!("app/updater.pub esta vacio: pega ahi el contenido de waypoint-updater.key.pub antes de publicar (o WAYPOINT_ALLOW_UNSIGNED=1 para una prueba).");
    }
    println!("cargo:rerun-if-changed=updater.pub");
    println!("cargo:rerun-if-env-changed=WAYPOINT_RELEASE");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    println!("cargo:rustc-env=WAYPOINT_BUILD_NUMBER={now}");
    // Solo se vuelve a calcular cuando cambia el código (el de la app o el del núcleo).
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=../core/src");
    println!("cargo:rerun-if-changed=build.rs");
}
