// Arrastrar y soltar entre filas, barra lateral, pestañas y panel dividido.
//
// El payload interno es un String con las rutas separadas por saltos de
// línea. Si el usuario tenía Ctrl apretado al EMPEZAR el arrastre, el
// payload lleva el prefijo `COPY_PREFIX` y el soltar COPIA en vez de mover.
//
// Por qué se lleva en el payload y no en la acción de GDK: la negociación
// automática de acciones de GTK4 elegía COPY por defecto aun sin Ctrl (bug
// real ya pisado), así que los destinos siguen aceptando solo MOVE y la
// intención de copiar viaja con los datos. Limitación: el modificador se lee
// al empezar el arrastre; apretar Ctrl a mitad de camino no cambia nada.
use explorador_core::{archive, fs_ops};

pub const COPY_PREFIX: &str = "explorador-copy:";

pub fn tag(payload: String, copy: bool) -> String {
    if copy {
        format!("{COPY_PREFIX}{payload}")
    } else {
        payload
    }
}

/// (rutas, ¿copiar?) a partir del payload recibido en un soltar.
pub fn parse(raw: &str) -> (Vec<String>, bool) {
    let (body, copy) = match raw.strip_prefix(COPY_PREFIX) {
        Some(rest) => (rest, true),
        None => (raw, false),
    };
    (body.split('\n').map(str::to_string).collect(), copy)
}

/// Mueve o copia `paths` a `dest`. Copiar solo aplica entre carpetas reales
/// (adentro de comprimidos se sigue usando la lógica de move_paths_smart, que
/// extrae/agrega según el caso).
pub fn transfer(paths: Vec<String>, dest: String, copy: bool) -> Result<(), String> {
    let all_real = archive::parse_virtual_path(&dest).is_none() && paths.iter().all(|p| archive::parse_virtual_path(p).is_none());
    if copy && all_real {
        fs_ops::copy_paths(paths, dest, fs_ops::ConflictMode::AutoRename)
    } else {
        archive::move_paths_smart(paths, dest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_plain_and_copy() {
        assert_eq!(parse("/a/b\n/a/c"), (vec!["/a/b".to_string(), "/a/c".to_string()], false));
        let tagged = tag("/a/b\n/a/c".to_string(), true);
        assert_eq!(parse(&tagged), (vec!["/a/b".to_string(), "/a/c".to_string()], true));
    }
}
