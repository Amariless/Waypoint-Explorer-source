// Propiedades → pestañas "Sumas de verificación" y "Detalles". Los hashes
// se calculan en streaming (mismo patrón que duplicates.rs — nunca se
// carga el archivo entero en memoria, así un archivo de varios GB no
// revienta la RAM). Los detalles por tipo son honestos sobre lo que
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

pub fn get_image_details(path: String) -> Option<ImageDetails> {
    let size = imagesize::size(&path).ok()?;
    let (width, height) = crate::icon_resolve::upright_size(&path, size.width, size.height);
    Some(ImageDetails { width, height })
}

/// Detalles extra por tipo de archivo, como pares (etiqueta, valor), usando
/// las herramientas del sistema cuando están (ffprobe para audio/video,
/// exiv2 para fotos, pdfinfo para PDF). Si la herramienta no existe o falla,
/// simplemente no aporta filas. Puede tardar un poco: llamar desde un hilo.
pub fn get_extra_details(path: &str, mime: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let run = |bin: &str, args: &[&str]| -> Option<String> {
        let o = std::process::Command::new(bin).args(args).stdin(std::process::Stdio::null()).output().ok()?;
        o.status.success().then(|| String::from_utf8_lossy(&o.stdout).to_string())
    };

    if mime.starts_with("video/") || mime.starts_with("audio/") {
        if let Some(json) = run("ffprobe", &["-v", "quiet", "-print_format", "json", "-show_format", "-show_streams", path]) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&json) {
                if let Some(fmt) = v.get("format") {
                    if let Some(d) = fmt.get("duration").and_then(|d| d.as_str()).and_then(|d| d.parse::<f64>().ok()) {
                        let secs = d as u64;
                        let text = if secs >= 3600 { format!("{}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60) } else { format!("{}:{:02}", secs / 60, secs % 60) };
                        out.push(("Duración".into(), text));
                    }
                    if let Some(br) = fmt.get("bit_rate").and_then(|b| b.as_str()).and_then(|b| b.parse::<u64>().ok()) {
                        out.push(("Bitrate total".into(), format!("{} kbps", br / 1000)));
                    }
                    if let Some(tags) = fmt.get("tags").and_then(|t| t.as_object()) {
                        for (key, label) in [("title", "Título"), ("artist", "Artista"), ("album", "Álbum"), ("date", "Fecha"), ("genre", "Género")] {
                            let found = tags.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).and_then(|(_, v)| v.as_str());
                            if let Some(val) = found {
                                out.push((label.into(), val.to_string()));
                            }
                        }
                    }
                }
                if let Some(streams) = v.get("streams").and_then(|s| s.as_array()) {
                    for st in streams {
                        let codec = st.get("codec_name").and_then(|c| c.as_str()).unwrap_or("?");
                        match st.get("codec_type").and_then(|c| c.as_str()) {
                            Some("video") if st.get("disposition").and_then(|d| d.get("attached_pic")).and_then(|a| a.as_i64()) != Some(1) => {
                                let w = st.get("width").and_then(|x| x.as_i64()).unwrap_or(0);
                                let h = st.get("height").and_then(|x| x.as_i64()).unwrap_or(0);
                                let fps = st.get("avg_frame_rate").and_then(|f| f.as_str()).and_then(|f| {
                                    let (a, b) = f.split_once('/')?;
                                    let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
                                    (b > 0.0).then(|| a / b)
                                });
                                let mut line = format!("{codec}, {w}×{h}");
                                if let Some(f) = fps.filter(|f| *f > 0.0) {
                                    line.push_str(&format!(", {f:.0} fps"));
                                }
                                out.push(("Video".into(), line));
                            }
                            Some("audio") => {
                                let sr = st.get("sample_rate").and_then(|x| x.as_str()).unwrap_or("?");
                                let ch = st.get("channel_layout").and_then(|x| x.as_str()).unwrap_or("");
                                out.push(("Audio".into(), format!("{codec}, {sr} Hz {ch}").trim().to_string()));
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    } else if mime.starts_with("image/") {
        let keys = [
            ("Exif.Image.Make", "Marca"),
            ("Exif.Image.Model", "Cámara"),
            ("Exif.Photo.DateTimeOriginal", "Fecha de la foto"),
            ("Exif.Photo.ExposureTime", "Exposición"),
            ("Exif.Photo.FNumber", "Apertura"),
            ("Exif.Photo.ISOSpeedRatings", "ISO"),
            ("Exif.Photo.FocalLength", "Distancia focal"),
            ("Exif.Image.Software", "Software"),
        ];
        let mut args: Vec<&str> = vec!["-pt"];
        for (k, _) in &keys {
            args.push("-g");
            args.push(k);
        }
        args.push(path);
        if let Some(text) = run("exiv2", &args) {
            for line in text.lines() {
                let mut parts = line.split_whitespace();
                let Some(key) = parts.next() else { continue };
                let value: Vec<&str> = parts.skip(2).collect();
                if value.is_empty() {
                    continue;
                }
                if let Some((_, label)) = keys.iter().find(|(k, _)| *k == key) {
                    out.push((label.to_string(), value.join(" ")));
                }
            }
        }
    } else if mime == "application/pdf" {
        if let Some(text) = run("pdfinfo", &[path]) {
            for line in text.lines() {
                let Some((k, v)) = line.split_once(':') else { continue };
                let label = match k.trim() {
                    "Title" => "Título",
                    "Author" => "Autor",
                    "Pages" => "Páginas",
                    "Page size" => "Tamaño de página",
                    "Creator" => "Creado con",
                    "Producer" => "Generado por",
                    "CreationDate" => "Fecha de creación",
                    _ => continue,
                };
                if !v.trim().is_empty() {
                    out.push((label.to_string(), v.trim().to_string()));
                }
            }
        }
    }
    out
}
