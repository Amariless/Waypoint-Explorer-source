// Resaltado de sintaxis para la vista previa de código. Las sintaxis y los temas vienen
// embebidos (crate `two-face`, los mismos de la herramienta `bat`), así que no depende de
// que haya nada instalado. El lenguaje se deduce de la extensión, del nombre del archivo
// (Makefile, Dockerfile, PKGBUILD...) o de la primera línea (#!/usr/bin/env python).
use std::sync::OnceLock;
use syntect::easy::HighlightLines;
use syntect::highlighting::{FontStyle, Theme};
use syntect::parsing::{SyntaxReference, SyntaxSet};
use two_face::theme::EmbeddedThemeName;

#[derive(Clone, Debug)]
pub struct Span {
    pub text: String,
    pub fg: (u8, u8, u8),
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Clone, Debug)]
pub struct Highlighted {
    pub language: String,
    /// Texto completo troceado en tramos con el mismo estilo (los saltos de línea van incluidos).
    pub spans: Vec<Span>,
    pub background: (u8, u8, u8),
    pub foreground: (u8, u8, u8),
}

static SYNTAXES: OnceLock<SyntaxSet> = OnceLock::new();

fn syntaxes() -> &'static SyntaxSet {
    SYNTAXES.get_or_init(two_face::syntax::extra_newlines)
}

fn theme(dark: bool) -> &'static Theme {
    static THEMES: OnceLock<two_face::theme::EmbeddedLazyThemeSet> = OnceLock::new();
    let set = THEMES.get_or_init(two_face::theme::extra);
    set.get(if dark { EmbeddedThemeName::OneHalfDark } else { EmbeddedThemeName::OneHalfLight })
}

/// Colores de fondo y de texto del tema (para pintar el visor del mismo color).
pub fn theme_colors(dark: bool) -> ((u8, u8, u8), (u8, u8, u8)) {
    let t = theme(dark);
    let c = |c: Option<syntect::highlighting::Color>, d: (u8, u8, u8)| c.map(|c| (c.r, c.g, c.b)).unwrap_or(d);
    (c(t.settings.background, if dark { (40, 44, 52) } else { (250, 250, 250) }), c(t.settings.foreground, if dark { (171, 178, 191) } else { (56, 58, 66) }))
}

fn find_syntax<'a>(ss: &'a SyntaxSet, file_name: &str, first_line: &str) -> Option<&'a SyntaxReference> {
    let lower = file_name.to_lowercase();
    // Nombres sin extensión (o con una que no dice el lenguaje).
    let by_name: Option<&[&str]> = match lower.as_str() {
        "dockerfile" | "containerfile" => Some(&["Dockerfile"]),
        "makefile" | "gnumakefile" => Some(&["Makefile"]),
        "pkgbuild" | ".bashrc" | ".bash_profile" | ".zshrc" | ".profile" | ".bash_aliases" | ".zprofile" => Some(&["Bourne Again Shell (bash)", "Shell-Unix-Generic"]),
        "cmakelists.txt" => Some(&["CMake"]),
        "cargo.lock" | "poetry.lock" => Some(&["TOML"]),
        ".gitignore" | ".dockerignore" | ".gitattributes" => Some(&["Git Ignore", "Git Attributes"]),
        _ => None,
    };
    if let Some(names) = by_name {
        for n in names {
            if let Some(s) = ss.find_syntax_by_name(n) {
                return Some(s);
            }
        }
    }
    let ext = lower.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    let ext = match ext {
        // Alias frecuentes que las sintaxis no registran.
        "mjs" | "cjs" => "js",
        "jsonc" | "json5" | "geojson" => "json",
        "yml" => "yaml",
        "htm" | "xhtml" => "html",
        "svg" | "xsd" | "xslt" | "ui" | "plist" | "desktop-xml" => "xml",
        "desktop" | "service" | "socket" | "timer" | "mount" | "target" | "conf" | "cfg" | "properties" | "editorconfig" => "ini",
        "fish" | "zsh" | "ksh" => "sh",
        "pyw" | "pyi" => "py",
        "h" => "h",
        "hh" | "hxx" | "cc" | "cxx" => "cpp",
        "qml" => "js",
        "vue" | "svelte" => "html",
        other => other,
    };
    if !ext.is_empty() {
        if let Some(s) = ss.find_syntax_by_extension(ext) {
            return Some(s);
        }
    }
    if first_line.starts_with("#!") || first_line.starts_with("<?xml") || first_line.starts_with("<?php") {
        if let Some(s) = ss.find_syntax_by_first_line(first_line) {
            return Some(s);
        }
    }
    None
}

/// Nombre del lenguaje si el archivo tiene una sintaxis conocida (sin resaltar nada).
pub fn language_of(file_name: &str, first_line: &str) -> Option<String> {
    find_syntax(syntaxes(), file_name, first_line).map(|s| s.name.clone()).filter(|n| n != "Plain Text")
}

/// Resalta `text` según el archivo `file_name`. `None` si no se reconoce el lenguaje.
pub fn highlight(file_name: &str, text: &str, dark: bool) -> Option<Highlighted> {
    let ss = syntaxes();
    let first = text.lines().next().unwrap_or("");
    let syntax = find_syntax(ss, file_name, first)?;
    if syntax.name == "Plain Text" {
        return None;
    }
    let th = theme(dark);
    let (background, foreground) = theme_colors(dark);
    let mut hl = HighlightLines::new(syntax, th);
    let mut spans: Vec<Span> = Vec::new();
    for line in syntect::util::LinesWithEndings::from(text) {
        // Las líneas enormes (JS minificado, datos) se dejan sin colorear: el analizador se pone lento.
        if line.len() > 3000 {
            spans.push(Span { text: line.to_string(), fg: foreground, bold: false, italic: false, underline: false });
            continue;
        }
        let Ok(ranges) = hl.highlight_line(line, ss) else {
            spans.push(Span { text: line.to_string(), fg: foreground, bold: false, italic: false, underline: false });
            continue;
        };
        for (style, piece) in ranges {
            let fg = (style.foreground.r, style.foreground.g, style.foreground.b);
            let (bold, italic, underline) = (style.font_style.contains(FontStyle::BOLD), style.font_style.contains(FontStyle::ITALIC), style.font_style.contains(FontStyle::UNDERLINE));
            if let Some(last) = spans.last_mut() {
                if last.fg == fg && last.bold == bold && last.italic == italic && last.underline == underline {
                    last.text.push_str(piece);
                    continue;
                }
            }
            spans.push(Span { text: piece.to_string(), fg, bold, italic, underline });
        }
    }
    Some(Highlighted { language: syntax.name.clone(), spans, background, foreground })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconoce_lenguajes_comunes() {
        for (f, lang) in [("main.rs", "Rust"), ("app.py", "Python"), ("x.ts", "TypeScript"), ("Cargo.toml", "TOML"), ("a.sh", "Bourne Again Shell (bash)"), ("Makefile", "Makefile")] {
            let l = language_of(f, "");
            assert!(l.is_some(), "{f} sin lenguaje");
            let _ = lang;
        }
        assert!(language_of("notas.txt", "").is_none());
    }

    #[test]
    fn resalta_y_conserva_el_texto() {
        let src = "fn main() {\n    println!(\"hola\");\n}\n";
        let h = highlight("main.rs", src, true).unwrap();
        let joined: String = h.spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(joined, src);
        assert!(h.spans.len() > 3);
    }
}
