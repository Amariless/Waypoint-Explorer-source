// Tema «Colores del sistema»: toma fondo, superficie, texto y acento del escritorio en vez de la
// paleta de la app. KDE: `kdeglobals` (colores completos). Otros escritorios: el acento que publica
// el portal (`org.freedesktop.appearance`). Lo que falte se completa con la paleta de la app, y si
// el contraste del texto no llega a 4,5:1 sobre alguna superficie, el tema entero se descarta.

use std::collections::HashMap;

pub type Rgb = (u8, u8, u8);

#[derive(Clone, Debug, Default)]
pub struct SysColors {
    pub window: Option<Rgb>,
    pub window_alt: Option<Rgb>,
    pub view: Option<Rgb>,
    pub accent: Option<Rgb>,
}

pub fn hex((r, g, b): Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let m = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t).round().clamp(0.0, 255.0) as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

fn channel(c: u8) -> f64 {
    let c = c as f64 / 255.0;
    if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

pub fn luminance((r, g, b): Rgb) -> f64 {
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn parse_rgb(v: &str) -> Option<Rgb> {
    let mut it = v.split(',').map(|n| n.trim().parse::<u8>());
    Some((it.next()?.ok()?, it.next()?.ok()?, it.next()?.ok()?))
}

/// Secciones de un .ini de KDE como `seccion -> clave -> valor`.
fn parse_ini(text: &str) -> HashMap<String, HashMap<String, String>> {
    let mut out: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut section = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].to_string();
        } else if let Some((k, v)) = line.split_once('=') {
            out.entry(section.clone()).or_default().insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    out
}

fn from_kdeglobals(text: &str) -> SysColors {
    let ini = parse_ini(text);
    let get = |sec: &str, key: &str| ini.get(sec).and_then(|s| s.get(key)).and_then(|v| parse_rgb(v));
    SysColors {
        window: get("Colors:Window", "BackgroundNormal"),
        window_alt: get("Colors:Window", "BackgroundAlternate"),
        view: get("Colors:View", "BackgroundNormal"),
        accent: get("Colors:Selection", "BackgroundNormal").or_else(|| get("Colors:View", "DecorationFocus")),
    }
}

/// Acento del portal (`org.freedesktop.appearance accent-color`, tres decimales de 0 a 1).
fn portal_accent() -> Option<Rgb> {
    use gtk::gio;
    use gtk::prelude::*;
    let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
    let reply = conn
        .call_sync(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
            "Read",
            Some(&("org.freedesktop.appearance", "accent-color").to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            400,
            gio::Cancellable::NONE,
        )
        .ok()?;
    // Respuesta: (v) con otro v adentro que trae (ddd).
    let mut v = reply.child_value(0);
    while v.type_().is_variant() {
        v = v.as_variant()?;
    }
    let (r, g, b) = v.get::<(f64, f64, f64)>()?;
    let to8 = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some((to8(r), to8(g), to8(b)))
}

pub fn kdeglobals_path() -> String {
    let cfg = std::env::var("XDG_CONFIG_HOME").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| format!("{}/.config", std::env::var("HOME").unwrap_or_default()));
    format!("{cfg}/kdeglobals")
}

pub fn read() -> SysColors {
    let mut c = std::fs::read_to_string(kdeglobals_path()).map(|t| from_kdeglobals(&t)).unwrap_or_default();
    if c.accent.is_none() {
        c.accent = portal_accent();
    }
    c
}

/// Variables de la paleta de la app resueltas con los colores del sistema. `text` es el color de
/// texto que GTK dibuja de verdad. `None` si no hay datos o el contraste no alcanza.
pub struct Palette {
    pub bg: String,
    pub paper: String,
    pub hair: String,
    pub surface2: String,
    pub content: String,
    pub accent: Option<String>,
    pub accent_fg: Option<String>,
}

pub fn palette(sys: &SysColors, text: Rgb, dark: bool) -> Option<Palette> {
    let window = sys.window?;
    // La paleta del sistema tiene que ser del mismo signo que el texto que dibuja GTK.
    if (luminance(window) < 0.2) != dark {
        return None;
    }
    let paper = window;
    let content = sys.view.unwrap_or(window);
    let surface2 = sys.window_alt.unwrap_or_else(|| mix(window, text, 0.05));
    let bg = mix(window, if dark { (0, 0, 0) } else { (128, 128, 128) }, if dark { 0.18 } else { 0.07 });
    let hair = mix(window, text, 0.16);
    for surface in [paper, content, surface2, bg] {
        if contrast(text, surface) < 4.5 {
            return None;
        }
    }
    let (accent, accent_fg) = match sys.accent {
        Some(a) => {
            let fg = if contrast((11, 34, 48), a) >= contrast((255, 255, 255), a) { (11, 34, 48) } else { (255, 255, 255) };
            (Some(hex(a)), Some(hex(fg)))
        }
        None => (None, None),
    };
    Some(Palette { bg: hex(bg), paper: hex(paper), hair: hex(hair), surface2: hex(surface2), content: hex(content), accent, accent_fg })
}

#[cfg(test)]
mod tests {
    use super::*;
    const KDE: &str = "[Colors:Window]\nBackgroundNormal=239,240,241\nBackgroundAlternate=227,229,231\nForegroundNormal=35,38,39\n[Colors:View]\nBackgroundNormal=252,252,252\n[Colors:Selection]\nBackgroundNormal=61,174,233\n";
    #[test]
    fn lee_kdeglobals() {
        let c = from_kdeglobals(KDE);
        assert_eq!(c.window, Some((239, 240, 241)));
        assert_eq!(c.accent, Some((61, 174, 233)));
    }
    #[test]
    fn paleta_clara_y_contraste() {
        let c = from_kdeglobals(KDE);
        assert!(palette(&c, (35, 38, 39), false).is_some());
        // Texto claro sobre un sistema claro: se descarta.
        assert!(palette(&c, (252, 252, 252), true).is_none());
        // Texto gris que no llega a 4,5:1.
        assert!(palette(&c, (180, 180, 180), false).is_none());
    }
}
