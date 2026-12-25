// Traducciones. El texto original de la app es español: `tr("texto en español")`
// devuelve la traducción al idioma elegido, o el mismo texto si no hay (o si
// el idioma es español). Cada idioma es un archivo `app/i18n/<código>.txt`
// con una línea por frase: `español<TAB>traducción` (\n escapado como `\n`).
// Para sumar un idioma: crear ese archivo, listarlo en `LANGUAGES` y en
// `table_for`.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// (código, nombre en su propio idioma)
pub const LANGUAGES: &[(&str, &str)] = &[("es", "Español"), ("en", "English"), ("pt", "Português"), ("fr", "Français"), ("de", "Deutsch")];

fn current() -> &'static Mutex<&'static str> {
    static CUR: OnceLock<Mutex<&'static str>> = OnceLock::new();
    CUR.get_or_init(|| Mutex::new("es"))
}

/// `\n` escrito en el archivo pasa a salto de línea (solo se aloca si hace falta).
fn unescape(s: &'static str) -> &'static str {
    if s.contains("\\n") {
        Box::leak(s.replace("\\n", "\n").into_boxed_str())
    } else {
        s
    }
}

fn parse(raw: &'static str) -> HashMap<&'static str, &'static str> {
    let mut map = HashMap::new();
    for line in raw.lines() {
        if line.starts_with('#') {
            continue;
        }
        if let Some((es, tr)) = line.split_once('\t') {
            if !tr.is_empty() {
                map.insert(unescape(es), unescape(tr));
            }
        }
    }
    map
}

fn table_for(code: &str) -> Option<&'static HashMap<&'static str, &'static str>> {
    static EN: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    static PT: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    static FR: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    static DE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    match code {
        "en" => Some(EN.get_or_init(|| parse(include_str!("../i18n/en.txt")))),
        "pt" => Some(PT.get_or_init(|| parse(include_str!("../i18n/pt.txt")))),
        "fr" => Some(FR.get_or_init(|| parse(include_str!("../i18n/fr.txt")))),
        "de" => Some(DE.get_or_init(|| parse(include_str!("../i18n/de.txt")))),
        _ => None,
    }
}

/// ¿Hay traducción de este texto en ese idioma? Para las pruebas de listas que no usan `tr("...")`.
#[cfg(test)]
pub fn has(code: &str, text: &str) -> bool {
    table_for(code).is_some_and(|t| t.contains_key(text))
}

/// Idioma del sistema (LANGUAGE / LC_ALL / LC_MESSAGES / LANG, en ese orden, ignorando las vacías
/// y "C"/"POSIX") si la app lo tiene; si no, inglés.
pub fn detect() -> &'static str {
    for var in ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"] {
        let Ok(raw) = std::env::var(var) else { continue };
        // LANGUAGE puede ser una lista "es:en"; se mira cada una.
        for part in raw.split(':') {
            let code = part.split(['_', '.', '@']).next().unwrap_or("").to_lowercase();
            if code.is_empty() || code == "c" || code == "posix" {
                continue;
            }
            if let Some((c, _)) = LANGUAGES.iter().find(|(c, _)| *c == code) {
                return c;
            }
        }
    }
    "en"
}

/// `pref` es "auto" o un código de LANGUAGES.
pub fn init(pref: &str) {
    let code = if pref == "auto" || pref.is_empty() { detect() } else { LANGUAGES.iter().find(|(c, _)| *c == pref).map(|(c, _)| *c).unwrap_or("es") };
    *current().lock().unwrap_or_else(|e| e.into_inner()) = code;
}

pub fn tr(s: &'static str) -> &'static str {
    let code = *current().lock().unwrap_or_else(|e| e.into_inner());
    if code == "es" {
        return s;
    }
    table_for(code).and_then(|t| t.get(s).copied()).unwrap_or(s)
}

/// Igual que `tr` para frases con huecos `{}` ya armadas con format!: se traduce
/// la plantilla y se rellenan los huecos en orden.
pub fn trf(template: &'static str, args: &[&str]) -> String {
    let mut out = tr(template).to_string();
    for a in args {
        out = out.replacen("{}", a, 1);
    }
    out
}

/// Traduce un texto ya armado con format!: busca la frase exacta y, si no, una
/// plantilla con huecos `{}` (las partes variables se copian tal cual, en orden).
pub fn tr_dyn(text: &str) -> String {
    let code = *current().lock().unwrap_or_else(|e| e.into_inner());
    if code == "es" {
        return text.to_string();
    }
    let Some(table) = table_for(code) else { return text.to_string() };
    translate_dyn(table, text)
}

fn translate_dyn(table: &HashMap<&'static str, &'static str>, text: &str) -> String {
    if let Some(t) = table.get(text) {
        return t.to_string();
    }
    // Varias plantillas pueden encajar (ej. "{} en total" y "{} archivo{} · {} carpeta{} · {} en total"):
    // gana la que tiene más texto fijo, o sea la más específica.
    let mut best: Option<(usize, &str, Vec<&str>)> = None;
    for (key, val) in table.iter().filter(|(k, _)| k.contains("{}")) {
        if let Some(args) = match_template(key, text) {
            let literal = key.replace("{}", "").len();
            if best.as_ref().is_none_or(|(l, _, _)| literal > *l) {
                best = Some((literal, val, args));
            }
        }
    }
    if let Some((_, val, args)) = best {
        // Las partes variables también pueden ser frases conocidas («esa carpeta no existe» dentro de
        // «No se pudo abrir '{}': {}»): se traducen ellas también.
        let args: Vec<String> = args.iter().map(|a| translate_dyn(table, a)).collect();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut out = val.to_string();
        // `{1}`, `{2}`... eligen el hueco por posición (el orden de las palabras cambia entre idiomas).
        if out.contains("{1}") || out.contains("{2}") {
            for (i, a) in args.iter().enumerate() {
                out = out.replace(&format!("{{{}}}", i + 1), a);
            }
            return out;
        }
        for a in args {
            out = out.replacen("{}", a, 1);
        }
        return out;
    }
    text.to_string()
}

/// Si `text` encaja con `template` (huecos `{}`), devuelve lo que ocupa cada hueco.
fn match_template<'a>(template: &str, text: &'a str) -> Option<Vec<&'a str>> {
    let parts: Vec<&str> = template.split("{}").collect();
    let mut rest = text.strip_prefix(parts[0])?;
    let mut args = Vec::new();
    for (i, part) in parts.iter().enumerate().skip(1) {
        let last = i == parts.len() - 1;
        let idx = if last {
            if !rest.ends_with(part) {
                return None;
            }
            rest.len() - part.len()
        } else if part.is_empty() {
            return None;
        } else {
            rest.find(part)?
        };
        args.push(&rest[..idx]);
        rest = &rest[idx + part.len()..];
    }
    if !rest.is_empty() {
        return None;
    }
    Some(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Los textos armados con format! de la barra de estado y la barra lateral tienen que salir traducidos
    /// en todos los idiomas (si no, aparece español en una interfaz en inglés).
    #[test]
    fn la_barra_de_estado_se_traduce() {
        let casos = [
            "1 elemento seleccionado",
            "3 elementos seleccionados (2,0 MB)",
            "1 elemento seleccionado (12 KB)",
            "2 elementos seleccionados (3 KB + 1 carpeta)",
            "5 elementos seleccionados (0 B + 2 carpetas)",
            "1 elemento seleccionado (12 KB) · 2 archivos relacionados",
            "12 GB libres de 100 GB",
            "Datos (sin montar)",
            "3 elementos en la papelera",
            "No se pudo abrir '/no/existe': esa carpeta no existe",
            "No se pudo abrir '/root': no hay permiso para verla",
            "No se pudo mover: No se pudo ejecutar 7z (instala 'p7zip' o '7zip'): No such file or directory",
            "No se pudo conectar con GitHub (¿sin internet?).",
            "Todavía no hay ninguna versión publicada.",
            "GitHub no admite más consultas desde tu conexión por ahora. Inténtalo de nuevo más tarde.",
            "GitHub no admite más consultas desde tu conexión por ahora. Inténtalo de nuevo a partir de las 14:05.",
            "GitHub respondió con un error (500). Inténtalo de nuevo más tarde.",
        ];
        for code in ["en", "pt", "fr", "de"] {
            let table = table_for(code).unwrap();
            for caso in casos {
                let out = translate_dyn(table, caso);
                assert_ne!(out, caso, "{code}: sin traducir: {caso}");
            }
        }
    }

    /// Falla si un texto visible en español se pasa a un widget sin `tr()`/`tr_dyn()`, o si un `tr("...")` no tiene
    /// traducción en algún idioma (`scripts/check-i18n.py`). Se salta si no hay python3.
    #[test]
    fn no_se_cuelan_textos_sin_traducir() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let script = root.join("scripts/check-i18n.py");
        if !script.exists() {
            return;
        }
        let Ok(out) = std::process::Command::new("python3").arg(&script).output() else { return };
        assert!(out.status.success(), "textos sin traducir:\n{}", String::from_utf8_lossy(&out.stdout));
    }

    /// Un mensaje del núcleo (en español) con una razón también en español adentro sale completo en el idioma elegido.
    #[test]
    fn los_mensajes_anidados_se_traducen_enteros() {
        let en = table_for("en").unwrap();
        assert_eq!(translate_dyn(en, "No se pudo abrir '/no/existe': esa carpeta no existe"), "Could not open '/no/existe': that folder does not exist");
        assert_eq!(translate_dyn(en, "No se pudo abrir '/root': no hay permiso para verla"), "Could not open '/root': no permission to view it");
        let de = table_for("de").unwrap();
        assert!(translate_dyn(de, "No se pudo abrir '/x': esa carpeta no existe").ends_with("existiert nicht"));
    }
}
