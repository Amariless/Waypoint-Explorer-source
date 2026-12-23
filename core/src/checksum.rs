// Sumas SHA-256 de archivos, para comprobar que lo descargado es lo que se publicó.
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

/// SHA-256 del archivo, en minúsculas y hexadecimal.
pub fn sha256_hex(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Busca la suma de `name` en el texto de un `SHA256SUMS` (líneas `hash  nombre`, el nombre
/// puede llevar `*` delante si es binario).
pub fn find_in_sums(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.trim().split_once(char::is_whitespace)?;
        let file = file.trim().trim_start_matches('*');
        let hash = hash.trim().to_ascii_lowercase();
        (file == name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit())).then_some(hash)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suma_conocida() {
        let dir = std::env::temp_dir().join(format!("wp-checksum-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.txt");
        std::fs::write(&f, b"abc").unwrap();
        assert_eq!(sha256_hex(&f).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn busca_en_el_archivo_de_sumas() {
        let h = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let sums = format!("{h}  waypoint-explorer-linux-x86_64.tar.gz\n{}  otro.tar.gz\n", "0".repeat(64));
        assert_eq!(find_in_sums(&sums, "waypoint-explorer-linux-x86_64.tar.gz").as_deref(), Some(h));
        assert_eq!(find_in_sums(&sums, "falta.tar.gz"), None);
        assert_eq!(find_in_sums("zzzz  waypoint-explorer-linux-x86_64.tar.gz", "waypoint-explorer-linux-x86_64.tar.gz"), None);
    }
}
