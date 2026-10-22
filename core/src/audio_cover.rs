// Portada embebida de canciones (ID3v2 APIC en mp3, METADATA_BLOCK_PICTURE
// en flac/ogg, ilst en m4a...) vía el crate `lofty`, que ya normaliza todos
// esos formatos a la misma API. Pensado para pedirse un archivo por vez,
// bajo demanda (nunca leer TODAS las canciones de una carpeta de una sola
// vez, carísimo para bibliotecas grandes).

use base64::Engine;
use lofty::file::TaggedFileExt;
use lofty::probe::Probe;

fn find_cover_bytes(path: &str) -> Option<Vec<u8>> {
    let tagged = Probe::open(path).ok()?.read().ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    let pic = tag.pictures().first()?;
    Some(pic.data().to_vec())
}

pub fn get_audio_cover(path: String) -> Option<String> {
    let tagged = Probe::open(&path).ok()?.read().ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    let pic = tag.pictures().first()?;
    let mime = pic
        .mime_type()
        .map(|m| m.to_string())
        .unwrap_or_else(|| "image/jpeg".to_string());
    let b64 = base64::engine::general_purpose::STANDARD.encode(pic.data());
    Some(format!("data:{mime};base64,{b64}"))
}

/// Igual que `get_audio_cover`, pero devuelve los bytes crudos de la
/// imagen en vez de armar una data-URL — para un consumidor GTK nativo
/// (vista previa rápida, ver app/src/preview_dialog.rs) que arma un
/// `gdk::Texture::from_bytes` directo, ir a base64 y volver sería trabajo
/// de sobra que solo hace falta si el destino es texto/HTML.
pub fn get_audio_cover_bytes(path: String) -> Option<Vec<u8>> {
    find_cover_bytes(&path)
}
