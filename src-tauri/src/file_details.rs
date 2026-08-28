// Propiedades → pestañas "Sumas de verificación" y "Detalles". Los hashes
// se calculan en streaming (mismo patrón que duplicates.rs/dev_updater.rs
// — nunca se carga el archivo entero en memoria, así un archivo de varios
// GB no revienta la RAM). Los detalles por tipo son honestos sobre lo que
// cubren: audio (vía `lofty`, ya sumado para las portadas) e imágenes
// (vía `imagesize`, que solo lee el encabezado — no decodifica la imagen
// entera solo para saber el ancho/alto). Para el resto de los tipos
// (video, PDF, documentos...) no hay nada armado todavía — se dice así
// en vez de fingir con un panel vacío.

use serde::Serialize;
use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::io::Read;

#[derive(Serialize)]
pub struct Checksums {
    pub md5: String,
    pub sha1: String,
    pub sha256: String,
}

#[tauri::command]
pub fn compute_checksums(path: String) -> Result<Checksums, String> {
    let mut file = std::fs::File::open(&path).map_err(|e| format!("No se pudo abrir '{path}': {e}"))?;
    let mut md5_ctx = md5::Context::new();
    let mut sha1_hasher = Sha1::new();
    let mut sha256_hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        md5_ctx.consume(&buf[..n]);
        sha1_hasher.update(&buf[..n]);
        sha256_hasher.update(&buf[..n]);
    }
    Ok(Checksums {
        md5: format!("{:x}", md5_ctx.finalize()),
        sha1: format!("{:x}", sha1_hasher.finalize()),
        sha256: format!("{:x}", sha256_hasher.finalize()),
    })
}

#[derive(Serialize)]
pub struct AudioDetails {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration_secs: Option<u64>,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub channels: Option<u8>,
}

#[tauri::command]
pub fn get_audio_details(path: String) -> Option<AudioDetails> {
    use lofty::file::{AudioFile, TaggedFileExt};
    use lofty::probe::Probe;
    use lofty::tag::Accessor;

    let tagged = Probe::open(&path).ok()?.read().ok()?;
    let props = tagged.properties();
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
    Some(AudioDetails {
        title: tag.and_then(|t| t.title().map(|s| s.to_string())),
        artist: tag.and_then(|t| t.artist().map(|s| s.to_string())),
        album: tag.and_then(|t| t.album().map(|s| s.to_string())),
        duration_secs: Some(props.duration().as_secs()),
        bitrate_kbps: props.audio_bitrate(),
        sample_rate_hz: props.sample_rate(),
        channels: props.channels(),
    })
}

#[derive(Serialize)]
pub struct ImageDetails {
    pub width: usize,
    pub height: usize,
}

#[tauri::command]
pub fn get_image_details(path: String) -> Option<ImageDetails> {
    let size = imagesize::size(&path).ok()?;
    Some(ImageDetails { width: size.width, height: size.height })
}
