//! Piezas para la vista previa (barra espaciadora): páginas de PDF, texto de documentos de
//! oficina y datos técnicos de audio/video. Todo con herramientas del sistema (`pdftoppm`,
//! `pdfinfo`, `unzip`, `ffprobe`, y `soffice` si está instalado), sin sumar dependencias.

use std::path::Path;
use std::process::{Command, Stdio};

fn binary_exists(name: &str) -> bool {
    std::env::var("PATH").unwrap_or_default().split(':').any(|d| Path::new(d).join(name).is_file())
}

fn cache_dir() -> Option<String> {
    let home = std::env::var("HOME").ok()?;
    let dir = format!("{home}/.cache/waypoint-explorer/preview");
    std::fs::create_dir_all(&dir).ok()?;
    static PRUNED: std::sync::Once = std::sync::Once::new();
    PRUNED.call_once(|| {
        // Lo que no se tocó en una semana se borra (páginas de PDF y conversiones viejas).
        let limit = std::time::Duration::from_secs(7 * 24 * 3600);
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > limit);
                if old && e.path().is_file() {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    });
    Some(dir)
}

fn file_key(path: &str) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    Some(format!("{:x}", md5::compute(format!("{path}|{mtime}|{}", meta.len()).as_bytes())))
}

/// Ejecuta con tope de tiempo y devuelve la salida estándar.
fn run_capture(mut cmd: Command, secs: u64) -> Option<Vec<u8>> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null());
    let mut child = cmd.spawn().ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = Vec::new();
        let _ = out.read_to_end(&mut buf);
        buf
    });
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) => return st.success().then(|| reader.join().unwrap_or_default()),
            Ok(None) if start.elapsed().as_secs() > secs => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(15)),
            Err(_) => return None,
        }
    }
}

/// ¿Se puede mostrar este PDF página por página?
pub fn can_render_pdf() -> bool {
    binary_exists("pdftoppm")
}

pub fn pdf_page_count(path: &str) -> Option<u32> {
    let mut c = Command::new("pdfinfo");
    c.arg(path);
    let out = String::from_utf8(run_capture(c, 15)?).ok()?;
    out.lines().find_map(|l| l.strip_prefix("Pages:")).and_then(|v| v.trim().parse().ok())
}

/// Dibuja la página `page` (desde 1) con el ancho indicado, con caché. Devuelve la ruta del PNG.
pub fn render_pdf_page(path: &str, page: u32, width_px: u32) -> Result<String, String> {
    let dir = cache_dir().ok_or("sin carpeta de caché")?;
    let key = file_key(path).ok_or("archivo ilegible")?;
    let prefix = format!("{dir}/{key}-p{page}-w{width_px}");
    let png = format!("{prefix}.png");
    if std::fs::metadata(&png).map(|m| m.len() > 0).unwrap_or(false) {
        return Ok(png);
    }
    let tmp = format!("{dir}/.tmp-{}-{key}-{page}", std::process::id());
    let mut c = Command::new("pdftoppm");
    let (p, w) = (page.to_string(), width_px.to_string());
    c.args(["-png", "-singlefile", "-scale-to-x", &w, "-scale-to-y", "-1", "-f", &p, "-l", &p, path, &tmp]);
    run_capture(c, 40).ok_or("pdftoppm falló")?;
    std::fs::rename(format!("{tmp}.png"), &png).map_err(|e| e.to_string())?;
    Ok(png)
}

fn is_office_ext(ext: &str) -> bool {
    matches!(ext, "doc" | "docx" | "odt" | "ods" | "odp" | "xls" | "xlsx" | "ppt" | "pptx" | "rtf" | "odg")
}

/// ¿Es un documento de oficina que sabemos mostrar (con LibreOffice o extrayendo el texto)?
pub fn is_office_document(ext: Option<&str>) -> bool {
    ext.is_some_and(is_office_ext)
}

/// Con LibreOffice instalado, convierte el documento a PDF (con caché) para verlo con su
/// formato real. `None` si no hay LibreOffice o falla.
pub fn office_to_pdf(path: &str) -> Option<String> {
    let soffice = ["soffice", "libreoffice"].into_iter().find(|b| binary_exists(b))?;
    let dir = cache_dir()?;
    let key = file_key(path)?;
    let out_pdf = format!("{dir}/{key}.pdf");
    if std::fs::metadata(&out_pdf).map(|m| m.len() > 0).unwrap_or(false) {
        return Some(out_pdf);
    }
    let work = format!("{dir}/.office-{}-{key}", std::process::id());
    let _ = std::fs::create_dir_all(&work);
    let mut c = Command::new(soffice);
    c.args(["--headless", "--norestore", &format!("-env:UserInstallation=file://{work}/profile"), "--convert-to", "pdf", "--outdir", &work, path]);
    let ok = run_capture(c, 90).is_some();
    let stem = Path::new(path).file_stem()?.to_string_lossy().to_string();
    let made = format!("{work}/{stem}.pdf");
    let res = if ok && std::fs::metadata(&made).is_ok() && std::fs::rename(&made, &out_pdf).is_ok() { Some(out_pdf) } else { None };
    let _ = std::fs::remove_dir_all(&work);
    res
}

fn unzip_member(path: &str, member: &str) -> Option<String> {
    let mut c = Command::new("unzip");
    c.args(["-p", path, member]);
    String::from_utf8(run_capture(c, 20)?).ok()
}

fn unzip_list(path: &str) -> Vec<String> {
    let mut c = Command::new("unzip");
    c.args(["-Z1", path]);
    run_capture(c, 20).and_then(|o| String::from_utf8(o).ok()).map(|s| s.lines().map(|l| l.to_string()).collect()).unwrap_or_default()
}

fn decode_entities(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// Quita las etiquetas XML; los cortes de párrafo que se indiquen pasan a saltos de línea.
fn xml_text(xml: &str, breaks: &[&str], tabs: &[&str]) -> String {
    let mut out = String::with_capacity(xml.len() / 3);
    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        out.push_str(&decode_entities(&rest[..lt]));
        let Some(gt) = rest[lt..].find('>') else { break };
        let tag = &rest[lt + 1..lt + gt];
        let name = tag.trim_start_matches('/').split([' ', '/']).next().unwrap_or("");
        if tag.starts_with('/') && breaks.contains(&name) || (tag.ends_with('/') && breaks.contains(&name)) {
            out.push('\n');
        } else if tabs.contains(&name) {
            out.push('\t');
        }
        rest = &rest[lt + gt + 1..];
    }
    out.push_str(&decode_entities(rest));
    out
}

fn numbered(names: &mut Vec<String>, prefix: &str) {
    names.retain(|n| n.starts_with(prefix) && n.ends_with(".xml"));
    names.sort_by_key(|n| n.trim_start_matches(prefix).trim_end_matches(".xml").parse::<u32>().unwrap_or(0));
}

/// Texto de un documento de oficina abierto como archivo ZIP (docx, odt, ods, odp, pptx, xlsx).
/// Sin formato, pero alcanza para leerlo de un vistazo cuando no hay LibreOffice.
pub fn office_text(path: &str, ext: &str) -> Option<String> {
    if !binary_exists("unzip") {
        return None;
    }
    let text = match ext {
        "docx" => xml_text(&unzip_member(path, "word/document.xml")?, &["w:p"], &["w:tab"]),
        "odt" | "ods" | "odp" | "odg" => xml_text(&unzip_member(path, "content.xml")?, &["text:p", "text:h", "table:table-row"], &["text:tab", "table:table-cell"]),
        "pptx" => {
            let mut slides = unzip_list(path);
            numbered(&mut slides, "ppt/slides/slide");
            let mut out = String::new();
            for (i, s) in slides.iter().enumerate() {
                out.push_str(&format!("— Diapositiva {} —\n", i + 1));
                out.push_str(&xml_text(&unzip_member(path, s)?, &["a:p"], &[]));
                out.push('\n');
            }
            out
        }
        "xlsx" => {
            let shared = unzip_member(path, "xl/sharedStrings.xml").unwrap_or_default();
            xml_text(&shared, &["si"], &[])
        }
        _ => return None,
    };
    let cleaned: String = text.lines().map(|l| l.trim_end()).collect::<Vec<_>>().join("\n");
    let cleaned = cleaned.trim().to_string();
    (!cleaned.is_empty()).then_some(cleaned)
}

/// Datos técnicos y etiquetas de un audio o video, en pares (nombre, valor) ya listos para mostrar.
pub fn media_info(path: &str) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    if !binary_exists("ffprobe") {
        return rows;
    }
    let mut c = Command::new("ffprobe");
    c.args(["-v", "quiet", "-print_format", "json", "-show_format", "-show_streams", path]);
    let Some(out) = run_capture(c, 15) else { return rows };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out) else { return rows };
    let fmt = &v["format"];
    let tag = |k: &str| -> Option<String> {
        ["tags"].iter().find_map(|_| {
            fmt["tags"].as_object().and_then(|t| t.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).and_then(|(_, v)| v.as_str().map(|s| s.to_string())))
        })
    };
    for (label, key) in [("Título", "title"), ("Artista", "artist"), ("Álbum", "album"), ("Año", "date"), ("Género", "genre")] {
        if let Some(t) = tag(key) {
            rows.push((label.to_string(), t));
        }
    }
    if let Some(d) = fmt["duration"].as_str().and_then(|s| s.parse::<f64>().ok()) {
        let secs = d.round() as u64;
        let t = if secs >= 3600 { format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60) } else { format!("{}:{:02}", secs / 60, secs % 60) };
        rows.push(("Duración".to_string(), t));
    }
    if let Some(streams) = v["streams"].as_array() {
        if let Some(vs) = streams.iter().find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1) {
            let (w, h) = (vs["width"].as_u64().unwrap_or(0), vs["height"].as_u64().unwrap_or(0));
            let codec = vs["codec_name"].as_str().unwrap_or("?");
            let fps = vs["avg_frame_rate"].as_str().and_then(|f| f.split_once('/')).and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?)).filter(|f| f.is_finite() && *f > 0.0);
            rows.push(("Video".to_string(), match fps {
                Some(f) => format!("{w}×{h} · {codec} · {f:.0} fps"),
                None => format!("{w}×{h} · {codec}"),
            }));
        }
        if let Some(a) = streams.iter().find(|s| s["codec_type"] == "audio") {
            let codec = a["codec_name"].as_str().unwrap_or("?");
            let hz = a["sample_rate"].as_str().and_then(|s| s.parse::<u32>().ok()).map(|h| format!(" · {:.1} kHz", h as f64 / 1000.0)).unwrap_or_default();
            rows.push(("Audio".to_string(), format!("{codec}{hz}")));
        }
    }
    if let Some(b) = fmt["bit_rate"].as_str().and_then(|s| s.parse::<u64>().ok()) {
        rows.push(("Tasa de bits".to_string(), format!("{} kb/s", b / 1000)));
    }
    rows
}

/// Los MP3 (y otros audios con etiquetas ID3) hacen que el GStreamer de este sistema aborte el
/// proceso entero al reproducirlos desde GTK, así que se convierten a WAV temporal con ffmpeg y
/// se reproduce ese. Devuelve la ruta del WAV (quien lo pidió lo borra al terminar).
pub fn audio_to_wav(path: &str) -> Option<String> {
    if !binary_exists("ffmpeg") {
        return None;
    }
    let dir = cache_dir()?;
    let out = format!("{dir}/audio-{}-{}.wav", std::process::id(), file_key(path)?);
    let mut c = Command::new("ffmpeg");
    c.args(["-v", "quiet", "-y", "-i", path, "-vn", "-map_metadata", "-1", "-c:a", "pcm_s16le", "-f", "wav", &out]);
    if run_capture(c, 120).is_some() && std::fs::metadata(&out).map(|m| m.len() > 44).unwrap_or(false) {
        Some(out)
    } else {
        let _ = std::fs::remove_file(&out);
        None
    }
}
