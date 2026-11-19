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
