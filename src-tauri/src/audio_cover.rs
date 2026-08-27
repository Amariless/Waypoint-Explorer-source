// Portada embebida de canciones (ID3v2 APIC en mp3, METADATA_BLOCK_PICTURE
// en flac/ogg, ilst en m4a...) vía el crate `lofty`, que ya normaliza todos
// esos formatos a la misma API. Se pide un archivo por vez, bajo demanda
// (ver el IntersectionObserver en file-grid.ts) — leer TODAS las canciones
// de una carpeta de una sola vez sería carísimo para bibliotecas grandes.

use base64::Engine;
use lofty::file::TaggedFileExt;
use lofty::probe::Probe;

#[tauri::command]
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

