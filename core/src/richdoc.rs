// Documentos "con formato" para la vista previa: se leen a un modelo simple (párrafos con
// títulos, negrita/cursiva/color, listas y tablas) que la interfaz dibuja como una página.
// No necesita LibreOffice: docx, odt/ods/odp, pptx y xlsx son archivos ZIP con XML, y
// markdown, csv y rtf son texto. Es una vista de lectura, no un editor: se pierde lo que
// no ayuda a leer (márgenes, encabezados de página, imágenes, notas al pie).
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use std::collections::{HashMap, HashSet};
use std::io::Read;

const MAX_BLOCKS: usize = 4000;
const MAX_TABLE_ROWS: usize = 300;
const MAX_TABLE_COLS: usize = 40;
const MAX_MEMBER_BYTES: u64 = 40 * 1024 * 1024;

#[derive(Clone, Debug, Default)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    pub link: bool,
    /// Tamaño en puntos, si el documento lo fija.
    pub size: Option<f32>,
    pub color: Option<(u8, u8, u8)>,
}

impl Run {
    fn same_format(&self, o: &Run) -> bool {
        self.bold == o.bold && self.italic == o.italic && self.underline == o.underline && self.strike == o.strike && self.code == o.code && self.link == o.link && self.size == o.size && self.color == o.color
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Debug)]
pub struct ListItem {
    pub level: u8,
    pub marker: String,
}

#[derive(Clone, Debug, Default)]
pub struct Para {
    pub runs: Vec<Run>,
    /// 0 = texto normal; 1 a 6 = título (1 es el mayor).
    pub heading: u8,
    pub list: Option<ListItem>,
    pub align: Align,
    pub quote: bool,
    pub code_block: bool,
}

impl Para {
    fn push(&mut self, r: Run) {
        if r.text.is_empty() {
            return;
        }
        if let Some(l) = self.runs.last_mut() {
            if l.same_format(&r) {
                l.text.push_str(&r.text);
                return;
            }
        }
        self.runs.push(r);
    }

    pub fn plain(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }

    fn is_empty(&self) -> bool {
        self.list.is_none() && !self.code_block && self.runs.iter().all(|r| r.text.trim().is_empty())
    }
}

#[derive(Clone, Debug)]
pub enum Block {
    Para(Para),
    Table { rows: Vec<Vec<String>>, header: bool },
    Rule,
}

#[derive(Clone, Debug, Default)]
pub struct RichDoc {
    pub blocks: Vec<Block>,
    pub truncated: bool,
}

// ───────────────────────── armado del documento ─────────────────────────

#[derive(Default)]
struct Builder {
    blocks: Vec<Block>,
    truncated: bool,
    last_empty: bool,
    table_depth: u32,
    table: Vec<Vec<String>>,
    row: Vec<String>,
    cell: String,
    skip_empty_rows: bool,
}

impl Builder {
    fn para(&mut self, p: Para) {
        if self.table_depth > 0 {
            let t = p.plain();
            let t = t.trim();
            if !t.is_empty() {
                if !self.cell.is_empty() {
                    self.cell.push('\n');
                }
                self.cell.push_str(t);
            }
            return;
        }
        if p.is_empty() {
            if self.last_empty || self.blocks.is_empty() {
                return;
            }
            self.last_empty = true;
        } else {
            self.last_empty = false;
        }
        self.push(Block::Para(p));
    }

    fn push(&mut self, b: Block) {
        if self.blocks.len() >= MAX_BLOCKS {
            self.truncated = true;
            return;
        }
        self.blocks.push(b);
    }

    fn table_start(&mut self) {
        self.table_depth += 1;
        if self.table_depth == 1 {
            self.table.clear();
            self.row.clear();
            self.cell.clear();
        }
    }
    fn row_start(&mut self) {
        if self.table_depth == 1 {
            self.row.clear();
        }
    }
    fn cell_start(&mut self) {
        if self.table_depth == 1 {
            self.cell.clear();
        }
    }
    fn cell_end(&mut self) {
        if self.table_depth == 1 {
            let c = std::mem::take(&mut self.cell);
            self.row.push(c.trim().to_string());
        }
    }
    fn row_end(&mut self) {
        if self.table_depth == 1 {
            let mut r = std::mem::take(&mut self.row);
            while r.last().is_some_and(|c| c.is_empty()) {
                r.pop();
            }
            if r.is_empty() && self.skip_empty_rows {
                return;
            }
            self.table.push(r);
        }
    }
    fn table_end(&mut self, header: bool) {
        if self.table_depth == 0 {
            return;
        }
        self.table_depth -= 1;
        if self.table_depth == 0 {
            let mut rows = std::mem::take(&mut self.table);
            if rows.len() > MAX_TABLE_ROWS {
                rows.truncate(MAX_TABLE_ROWS);
                self.truncated = true;
            }
            for r in rows.iter_mut() {
                if r.len() > MAX_TABLE_COLS {
                    r.truncate(MAX_TABLE_COLS);
                    self.truncated = true;
                }
            }
            if rows.iter().any(|r| !r.is_empty()) {
                self.last_empty = false;
                self.push(Block::Table { rows, header });
            }
        }
    }

    fn heading(&mut self, level: u8, text: &str) {
        let mut p = Para { heading: level, ..Default::default() };
        p.push(Run { text: text.to_string(), bold: true, ..Default::default() });
        self.para(p);
    }

    fn finish(self) -> Option<RichDoc> {
        if self.blocks.is_empty() {
            None
        } else {
            Some(RichDoc { blocks: self.blocks, truncated: self.truncated })
        }
    }
}

// ───────────────────────── utilidades XML / ZIP ─────────────────────────

type Zip = zip::ZipArchive<std::fs::File>;

fn open_zip(path: &str) -> Option<Zip> {
    zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()
}

fn member(z: &mut Zip, name: &str) -> Option<String> {
    let f = z.by_name(name).ok()?;
    let mut s = String::new();
    f.take(MAX_MEMBER_BYTES).read_to_string(&mut s).ok()?;
    Some(s)
}

fn member_names(z: &Zip) -> Vec<String> {
    // zip 9: file_names() da Result por si el nombre no es UTF-8 válido; esos
    // pocos casos raros se descartan en vez de cortar el listado entero.
    z.file_names().filter_map(|r| r.ok().map(|s| s.to_string())).collect()
}

/// quick-xml 0.41: un "&amp;"/"&#38;" dentro de un `w:t`/`text:p`/celda ya NO llega como parte
/// del `Event::Text` (antes `BytesText::unescape` lo resolvía ahí mismo) — ahora es un evento
/// `Event::GeneralRef` aparte. XML sin DTD solo define 5 entidades con nombre; cualquier otra
/// referencia es numérica (`&#N;`/`&#xN;`). Sin esto, un "Tom & Jerry" dentro de un docx/odt/xlsx
/// perdía el "&" en la vista previa.
fn general_ref_text(r: &BytesRef) -> Option<String> {
    if let Ok(Some(c)) = r.resolve_char_ref() {
        return Some(c.to_string());
    }
    match r.decode().ok()?.as_ref() {
        "amp" => Some("&".to_string()),
        "lt" => Some("<".to_string()),
        "gt" => Some(">".to_string()),
        "quot" => Some("\"".to_string()),
        "apos" => Some("'".to_string()),
        _ => None,
    }
}

fn reader(xml: &str) -> Reader<&[u8]> {
    let mut r = Reader::from_str(xml);
    r.config_mut().trim_text(false);
    r
}

fn attr(e: &BytesStart, key: &str) -> Option<String> {
    for a in e.attributes().flatten() {
        if a.key.as_ref() == key.as_bytes() {
            // Los XML de docx/odt/xlsx/pptx nunca declaran versión: 1.0 implícita.
            return a.normalized_value(XmlVersion::Implicit1_0).ok().map(|v| v.into_owned());
        }
    }
    None
}

/// Interruptor tipo `<w:b/>` (activo) o `<w:b w:val="0"/>` (apagado).
fn toggled(e: &BytesStart, key: &str) -> bool {
    !matches!(attr(e, key).as_deref(), Some("0") | Some("false") | Some("off") | Some("none"))
}

fn hex_color(s: &str) -> Option<(u8, u8, u8)> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

fn roman(mut n: u32) -> String {
    let t = [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")];
    let mut s = String::new();
    for (v, r) in t {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}

fn marker_for(fmt: &str, level: u8, n: u32) -> String {
    match fmt {
        "decimal" | "decimalZero" => format!("{n}."),
        "lowerLetter" => format!("{})", char::from(b'a' + ((n.max(1) - 1) % 26) as u8)),
        "upperLetter" => format!("{})", char::from(b'A' + ((n.max(1) - 1) % 26) as u8)),
        "lowerRoman" => format!("{}.", roman(n)),
        "upperRoman" => format!("{}.", roman(n).to_uppercase()),
        "none" => String::new(),
        _ => ["•", "◦", "▪"][(level as usize) % 3].to_string(),
    }
}

// ───────────────────────── docx ─────────────────────────

#[derive(Default)]
struct Numbering {
    nums: HashMap<String, String>,
    levels: HashMap<(String, u8), String>,
}

fn docx_styles(xml: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut r = reader(xml);
    let mut cur: Option<String> = None;
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => match e.name().as_ref() {
                b"w:style" => cur = attr(&e, "w:styleId"),
                b"w:name" => {
                    if let (Some(c), Some(v)) = (&cur, attr(&e, "w:val")) {
                        out.insert(c.clone(), v.to_lowercase());
                    }
                }
                _ => {}
            },
            Ok(Event::End(e)) if e.name().as_ref() == b"w:style" => cur = None,
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

fn docx_numbering(xml: &str) -> Numbering {
    let mut n = Numbering::default();
    let mut r = reader(xml);
    let (mut abs, mut lvl, mut num): (Option<String>, Option<u8>, Option<String>) = (None, None, None);
    loop {
        match r.read_event() {
            Ok(ev @ Event::Start(_)) | Ok(ev @ Event::Empty(_)) => {
                let (Event::Start(e) | Event::Empty(e)) = ev else { unreachable!() };
                match e.name().as_ref() {
                    b"w:abstractNum" => abs = attr(&e, "w:abstractNumId"),
                    b"w:lvl" => lvl = attr(&e, "w:ilvl").and_then(|v| v.parse().ok()),
                    b"w:numFmt" => {
                        if let (Some(a), Some(l), Some(v)) = (&abs, lvl, attr(&e, "w:val")) {
                            n.levels.insert((a.clone(), l), v);
                        }
                    }
                    b"w:num" => num = attr(&e, "w:numId"),
                    b"w:abstractNumId" => {
                        if let (Some(nm), Some(v)) = (&num, attr(&e, "w:val")) {
                            n.nums.insert(nm.clone(), v);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(e)) => match e.name().as_ref() {
                b"w:abstractNum" => abs = None,
                b"w:lvl" => lvl = None,
                b"w:num" => num = None,
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    n
}

fn parse_docx(z: &mut Zip) -> Option<RichDoc> {
    let body = member(z, "word/document.xml")?;
    let styles = member(z, "word/styles.xml").map(|x| docx_styles(&x)).unwrap_or_default();
    let numbering = member(z, "word/numbering.xml").map(|x| docx_numbering(&x)).unwrap_or_default();
    let mut b = Builder::default();
    let mut r = reader(&body);
    let mut cur: Option<Para> = None;
    let (mut in_ppr, mut in_rpr, mut in_t) = (false, false, false);
    let mut run = Run::default();
    let (mut style, mut numid, mut ilvl, mut align) = (None::<String>, None::<String>, 0u8, Align::Left);
    let mut counters: HashMap<(String, u8), u32> = HashMap::new();
    loop {
        let ev = r.read_event();
        let empty = matches!(ev, Ok(Event::Empty(_)));
        match ev {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => match e.name().as_ref() {
                b"w:p" => {
                    if empty {
                        b.para(Para::default());
                    } else {
                        cur = Some(Para::default());
                        style = None;
                        numid = None;
                        ilvl = 0;
                        align = Align::Left;
                    }
                }
                b"w:pPr" => in_ppr = !empty,
                b"w:pStyle" if in_ppr => style = attr(&e, "w:val"),
                b"w:jc" if in_ppr => {
                    align = match attr(&e, "w:val").as_deref() {
                        Some("center") => Align::Center,
                        Some("right") | Some("end") => Align::Right,
                        Some("both") | Some("distribute") => Align::Justify,
                        _ => Align::Left,
                    }
                }
                b"w:ilvl" if in_ppr => ilvl = attr(&e, "w:val").and_then(|v| v.parse().ok()).unwrap_or(0),
                b"w:numId" if in_ppr => numid = attr(&e, "w:val").filter(|v| v != "0"),
                b"w:r" => run = Run::default(),
                b"w:rPr" => in_rpr = !empty,
                b"w:b" if in_rpr && !in_ppr => run.bold = toggled(&e, "w:val"),
                b"w:i" if in_rpr && !in_ppr => run.italic = toggled(&e, "w:val"),
                b"w:u" if in_rpr && !in_ppr => run.underline = toggled(&e, "w:val"),
                b"w:strike" | b"w:dstrike" if in_rpr && !in_ppr => run.strike = toggled(&e, "w:val"),
                b"w:sz" if in_rpr && !in_ppr => run.size = attr(&e, "w:val").and_then(|v| v.parse::<f32>().ok()).map(|h| h / 2.0),
                b"w:color" if in_rpr && !in_ppr => run.color = attr(&e, "w:val").and_then(|v| hex_color(&v)),
                b"w:rFonts" if in_rpr && !in_ppr => {
                    let f = attr(&e, "w:ascii").unwrap_or_default().to_lowercase();
                    run.code = ["courier", "consolas", "mono", "menlo"].iter().any(|m| f.contains(m));
                }
                b"w:t" => in_t = !empty,
                b"w:tab" if !in_ppr => {
                    if let Some(p) = cur.as_mut() {
                        p.push(Run { text: "\t".into(), ..run.clone() });
                    }
                }
                b"w:br" if !in_ppr => {
                    if attr(&e, "w:type").as_deref() != Some("page") {
                        if let Some(p) = cur.as_mut() {
                            p.push(Run { text: "\n".into(), ..run.clone() });
                        }
                    }
                }
                b"w:noBreakHyphen" => {
                    if let Some(p) = cur.as_mut() {
                        p.push(Run { text: "\u{2011}".into(), ..run.clone() });
                    }
                }
                b"w:drawing" | b"w:pict" if !empty => {
                    if let Some(p) = cur.as_mut() {
                        p.push(Run { text: "[imagen]".into(), italic: true, ..Default::default() });
                    }
                }
                b"w:tbl" => b.table_start(),
                b"w:tr" => b.row_start(),
                b"w:tc" => b.cell_start(),
                _ => {}
            },
            Ok(Event::Text(t)) => {
                if in_t {
                    if let (Some(p), Ok(s)) = (cur.as_mut(), t.decode()) {
                        p.push(Run { text: s.into_owned(), ..run.clone() });
                    }
                }
            }
            Ok(Event::GeneralRef(r)) => {
                if in_t {
                    if let (Some(p), Some(s)) = (cur.as_mut(), general_ref_text(&r)) {
                        p.push(Run { text: s, ..run.clone() });
                    }
                }
            }
            Ok(Event::End(e)) => match e.name().as_ref() {
                b"w:t" => in_t = false,
                b"w:rPr" => in_rpr = false,
                b"w:pPr" => in_ppr = false,
                b"w:tc" => b.cell_end(),
                b"w:tr" => b.row_end(),
                b"w:tbl" => b.table_end(true),
                b"w:p" => {
                    if let Some(mut p) = cur.take() {
                        p.align = align;
                        if let Some(name) = style.as_ref().and_then(|s| styles.get(s)) {
                            if let Some(n) = name.strip_prefix("heading ") {
                                p.heading = n.trim().parse::<u8>().unwrap_or(1).clamp(1, 6);
                            } else if name == "title" {
                                p.heading = 1;
                            } else if name == "subtitle" {
                                p.heading = 2;
                            } else if name.contains("quote") || name.contains("cita") {
                                p.quote = true;
                            }
                        }
                        if let Some(id) = &numid {
                            let fmt = numbering.nums.get(id).and_then(|a| numbering.levels.get(&(a.clone(), ilvl))).cloned().unwrap_or_else(|| "bullet".into());
                            counters.retain(|(n, l), _| !(n == id && *l > ilvl));
                            let c = counters.entry((id.clone(), ilvl)).or_insert(0);
                            *c += 1;
                            p.list = Some(ListItem { level: ilvl, marker: marker_for(&fmt, ilvl, *c) });
                        }
                        b.para(p);
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    b.finish()
}

// ───────────────────────── odt / ods / odp ─────────────────────────

#[derive(Clone, Default)]
struct OdProps {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    size: Option<f32>,
    color: Option<(u8, u8, u8)>,
    align: Option<Align>,
}

fn od_apply(run: &mut Run, p: &OdProps) {
    run.bold |= p.bold;
    run.italic |= p.italic;
    run.underline |= p.underline;
    run.strike |= p.strike;
    if p.size.is_some() {
        run.size = p.size;
    }
    if p.color.is_some() {
        run.color = p.color;
    }
}

fn parse_odf(z: &mut Zip, ext: &str) -> Option<RichDoc> {
    let xml = member(z, "content.xml")?;
    let is_sheet = ext == "ods";
    let mut b = Builder { skip_empty_rows: is_sheet, ..Default::default() };
    let mut r = reader(&xml);
    let mut styles: HashMap<String, OdProps> = HashMap::new();
    let mut ordered: HashSet<String> = HashSet::new();
    let (mut cur_style, mut cur_ls): (Option<(String, OdProps)>, Option<String>) = (None, None);
    let mut cur: Option<Para> = None;
    let mut spans: Vec<OdProps> = Vec::new();
    let mut link_depth = 0u32;
    // Pila de listas: (¿numerada?, contador).
    let mut lists: Vec<(bool, u32)> = Vec::new();
    let mut item_pending = false;
    let mut slide = 0u32;
    let mut text_depth = 0u32;
    loop {
        let ev = r.read_event();
        let empty = matches!(ev, Ok(Event::Empty(_)));
        match ev {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => match e.name().as_ref() {
                b"style:style" => {
                    if let Some(n) = attr(&e, "style:name") {
                        if empty {
                            styles.insert(n, OdProps::default());
                        } else {
                            cur_style = Some((n, OdProps::default()));
                        }
                    }
                }
                b"style:text-properties" => {
                    if let Some((_, p)) = cur_style.as_mut() {
                        p.bold = attr(&e, "fo:font-weight").is_some_and(|v| v == "bold" || v.parse::<u32>().is_ok_and(|n| n >= 600));
                        p.italic = attr(&e, "fo:font-style").is_some_and(|v| v == "italic" || v == "oblique");
                        p.underline = attr(&e, "style:text-underline-style").is_some_and(|v| v != "none");
                        p.strike = attr(&e, "style:text-line-through-style").is_some_and(|v| v != "none");
                        p.size = attr(&e, "fo:font-size").and_then(|v| v.trim_end_matches("pt").parse::<f32>().ok());
                        p.color = attr(&e, "fo:color").and_then(|v| hex_color(&v));
                    }
                }
                b"style:paragraph-properties" => {
                    if let Some((_, p)) = cur_style.as_mut() {
                        p.align = match attr(&e, "fo:text-align").as_deref() {
                            Some("center") => Some(Align::Center),
                            Some("end") | Some("right") => Some(Align::Right),
                            Some("justify") => Some(Align::Justify),
                            _ => None,
                        };
                    }
                }
                b"text:list-style" => cur_ls = attr(&e, "style:name"),
                b"text:list-level-style-number" => {
                    if let Some(n) = &cur_ls {
                        ordered.insert(n.clone());
                    }
                }
                b"text:list" if !empty => {
                    let ord = attr(&e, "text:style-name").is_some_and(|n| ordered.contains(&n)) || lists.last().is_some_and(|l| l.0);
                    lists.push((ord, 0));
                }
                b"text:list-item" if !empty => {
                    if let Some(l) = lists.last_mut() {
                        l.1 += 1;
                    }
                    item_pending = true;
                }
                b"draw:page" if !empty => {
                    slide += 1;
                    if ext == "odp" {
                        b.heading(2, &format!("Diapositiva {slide}"));
                    }
                }
                b"text:h" | b"text:p" if !empty => {
                    text_depth += 1;
                    if text_depth == 1 {
                        let name = attr(&e, "text:style-name").unwrap_or_default();
                        let mut p = Para::default();
                        if e.name().as_ref() == b"text:h" {
                            p.heading = attr(&e, "text:outline-level").and_then(|v| v.parse::<u8>().ok()).unwrap_or(1).clamp(1, 6);
                        } else if name == "Title" {
                            p.heading = 1;
                        } else if name == "Subtitle" {
                            p.heading = 2;
                        } else if let Some(n) = name.strip_prefix("Heading_20_") {
                            p.heading = n.parse::<u8>().unwrap_or(1).clamp(1, 6);
                        } else if name.starts_with("Quotations") {
                            p.quote = true;
                        }
                        if let Some(a) = styles.get(&name).and_then(|s| s.align) {
                            p.align = a;
                        }
                        if item_pending && b.table_depth == 0 {
                            item_pending = false;
                            if let Some((ord, n)) = lists.last() {
                                let level = (lists.len() - 1) as u8;
                                p.list = Some(ListItem { level, marker: if *ord { format!("{n}.") } else { marker_for("bullet", level, 0) } });
                            }
                        }
                        if let Some(s) = styles.get(&name) {
                            // Estilo de párrafo con negrita/tamaño propio: lo heredan sus tramos.
                            spans.clear();
                            spans.push(s.clone());
                        } else {
                            spans.clear();
                        }
                        cur = Some(p);
                    }
                }
                b"text:span" if !empty => {
                    let p = attr(&e, "text:style-name").and_then(|n| styles.get(&n).cloned()).unwrap_or_default();
                    spans.push(p);
                }
                b"text:a" if !empty => link_depth += 1,
                b"text:s" => {
                    let n = attr(&e, "text:c").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).min(200);
                    od_text(&mut cur, &spans, link_depth, &" ".repeat(n));
                }
                b"text:tab" => od_text(&mut cur, &spans, link_depth, "\t"),
                b"text:line-break" => od_text(&mut cur, &spans, link_depth, "\n"),
                b"draw:image" => od_text(&mut cur, &[], 0, "[imagen]"),
                b"table:table" if !empty => {
                    if b.table_depth == 0 && is_sheet {
                        if let Some(n) = attr(&e, "table:name") {
                            b.heading(2, &n);
                        }
                    }
                    b.table_start();
                }
                b"table:table-row" if !empty => b.row_start(),
                b"table:table-cell" => {
                    if empty {
                        b.cell_start();
                        b.cell_end();
                    } else {
                        b.cell_start();
                    }
                }
                _ => {}
            },
            Ok(Event::Text(t)) => {
                if let Ok(s) = t.decode() {
                    od_text(&mut cur, &spans, link_depth, &s);
                }
            }
            Ok(Event::GeneralRef(r)) => {
                if let Some(s) = general_ref_text(&r) {
                    od_text(&mut cur, &spans, link_depth, &s);
                }
            }
            Ok(Event::End(e)) => match e.name().as_ref() {
                b"style:style" => {
                    if let Some((n, p)) = cur_style.take() {
                        styles.insert(n, p);
                    }
                }
                b"text:list-style" => cur_ls = None,
                b"text:list" => {
                    lists.pop();
                }
                b"text:list-item" => item_pending = false,
                b"text:span" => {
                    spans.pop();
                }
                b"text:a" => link_depth = link_depth.saturating_sub(1),
                b"text:h" | b"text:p" => {
                    text_depth = text_depth.saturating_sub(1);
                    if text_depth == 0 {
                        if let Some(p) = cur.take() {
                            b.para(p);
                        }
                        spans.clear();
                    }
                }
                b"table:table-cell" => b.cell_end(),
                b"table:table-row" => b.row_end(),
                b"table:table" => b.table_end(true),
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    b.finish()
}

fn od_text(cur: &mut Option<Para>, spans: &[OdProps], link: u32, text: &str) {
    let Some(p) = cur.as_mut() else { return };
    let mut run = Run { text: text.to_string(), link: link > 0, underline: link > 0, ..Default::default() };
    for s in spans {
        od_apply(&mut run, s);
    }
    p.push(run);
}

// ───────────────────────── xlsx ─────────────────────────

fn col_index(cell_ref: &str) -> usize {
    let mut n = 0usize;
    for c in cell_ref.chars().take_while(|c| c.is_ascii_alphabetic()) {
        n = n * 26 + (c.to_ascii_uppercase() as usize - 'A' as usize + 1);
    }
    n.saturating_sub(1)
}

fn nice_number(v: &str) -> String {
    match v.parse::<f64>() {
        Ok(f) if f.is_finite() => {
            if f.fract() == 0.0 && f.abs() < 1e15 {
                format!("{}", f as i64)
            } else {
                let s = format!("{:.10}", f);
                s.trim_end_matches('0').trim_end_matches('.').to_string()
            }
        }
        _ => v.to_string(),
    }
}

fn xlsx_shared(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut r = reader(xml);
    let (mut cur, mut in_si, mut in_t) = (String::new(), false, false);
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                b"si" => {
                    in_si = true;
                    cur.clear();
                }
                b"t" => in_t = in_si,
                _ => {}
            },
            Ok(Event::Text(t)) if in_t => {
                if let Ok(s) = t.decode() {
                    cur.push_str(&s);
                }
            }
            Ok(Event::GeneralRef(rf)) if in_t => {
                if let Some(s) = general_ref_text(&rf) {
                    cur.push_str(&s);
                }
            }
            Ok(Event::End(e)) => match e.name().as_ref() {
                b"t" => in_t = false,
                b"si" => {
                    in_si = false;
                    out.push(std::mem::take(&mut cur));
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

fn xlsx_sheet(xml: &str, shared: &[String]) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut r = reader(xml);
    let mut row: Vec<String> = Vec::new();
    let (mut ctype, mut cidx, mut in_v, mut in_t) = (String::new(), 0usize, false, false);
    let mut val = String::new();
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                b"row" => row = Vec::new(),
                b"c" => {
                    ctype = attr(&e, "t").unwrap_or_default();
                    cidx = attr(&e, "r").map(|s| col_index(&s)).unwrap_or(row.len());
                    val.clear();
                }
                b"v" => in_v = true,
                b"t" => in_t = true,
                _ => {}
            },
            Ok(Event::Text(t)) if in_v || in_t => {
                if let Ok(s) = t.decode() {
                    val.push_str(&s);
                }
            }
            Ok(Event::GeneralRef(rf)) if in_v || in_t => {
                if let Some(s) = general_ref_text(&rf) {
                    val.push_str(&s);
                }
            }
            Ok(Event::End(e)) => match e.name().as_ref() {
                b"v" => in_v = false,
                b"t" => in_t = false,
                b"c" => {
                    let text = match ctype.as_str() {
                        "s" => val.trim().parse::<usize>().ok().and_then(|i| shared.get(i).cloned()).unwrap_or_default(),
                        "b" => (if val.trim() == "1" { "VERDADERO" } else { "FALSO" }).to_string(),
                        "inlineStr" | "str" | "e" => val.clone(),
                        _ => nice_number(val.trim()),
                    };
                    if cidx < MAX_TABLE_COLS {
                        while row.len() < cidx {
                            row.push(String::new());
                        }
                        row.push(text);
                    }
                }
                b"row" => {
                    while row.last().is_some_and(|c| c.is_empty()) {
                        row.pop();
                    }
                    if !row.is_empty() {
                        rows.push(std::mem::take(&mut row));
                    }
                    if rows.len() >= MAX_TABLE_ROWS {
                        break;
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    rows
}

fn parse_xlsx(z: &mut Zip) -> Option<RichDoc> {
    let shared = member(z, "xl/sharedStrings.xml").map(|x| xlsx_shared(&x)).unwrap_or_default();
    let mut names: Vec<String> = Vec::new();
    if let Some(wb) = member(z, "xl/workbook.xml") {
        let mut r = reader(&wb);
        loop {
            match r.read_event() {
                Ok(Event::Start(e)) | Ok(Event::Empty(e)) if e.name().as_ref() == b"sheet" => names.push(attr(&e, "name").unwrap_or_default()),
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
        }
    }
    let mut files: Vec<String> = member_names(z).into_iter().filter(|n| n.starts_with("xl/worksheets/sheet") && n.ends_with(".xml")).collect();
    files.sort_by_key(|n| n.trim_start_matches("xl/worksheets/sheet").trim_end_matches(".xml").parse::<u32>().unwrap_or(0));
    let mut b = Builder::default();
    for (i, f) in files.iter().take(8).enumerate() {
        let Some(xml) = member(z, f) else { continue };
        let rows = xlsx_sheet(&xml, &shared);
        if rows.is_empty() {
            continue;
        }
        b.heading(2, names.get(i).filter(|n| !n.is_empty()).map(|s| s.as_str()).unwrap_or("Hoja"));
        b.table_start();
        for row in rows {
            b.row_start();
            for c in row {
                b.cell_start();
                b.cell.push_str(&c);
                b.cell_end();
            }
            b.row_end();
        }
        b.table_end(true);
    }
    b.finish()
}

// ───────────────────────── pptx ─────────────────────────

fn parse_pptx(z: &mut Zip) -> Option<RichDoc> {
    let mut files: Vec<String> = member_names(z).into_iter().filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml")).collect();
    files.sort_by_key(|n| n.trim_start_matches("ppt/slides/slide").trim_end_matches(".xml").parse::<u32>().unwrap_or(0));
    let mut b = Builder::default();
    for (i, f) in files.iter().enumerate() {
        let Some(xml) = member(z, f) else { continue };
        b.push(Block::Rule);
        b.heading(3, &format!("Diapositiva {}", i + 1));
        let mut r = reader(&xml);
        let (mut is_title, mut in_t) = (false, false);
        let mut cur: Option<Para> = None;
        let mut run = Run::default();
        loop {
            let ev = r.read_event();
            let empty = matches!(ev, Ok(Event::Empty(_)));
            match ev {
                Ok(Event::Start(e)) | Ok(Event::Empty(e)) => match e.name().as_ref() {
                    b"p:sp" => is_title = false,
                    b"p:ph" => is_title = matches!(attr(&e, "type").as_deref(), Some("title") | Some("ctrTitle")),
                    b"a:p" if !empty => cur = Some(Para::default()),
                    b"a:pPr" => {
                        if let Some(p) = cur.as_mut() {
                            p.align = match attr(&e, "algn").as_deref() {
                                Some("ctr") => Align::Center,
                                Some("r") => Align::Right,
                                _ => Align::Left,
                            };
                            if let Some(l) = attr(&e, "lvl").and_then(|v| v.parse::<u8>().ok()).filter(|l| *l > 0) {
                                p.list = Some(ListItem { level: l, marker: String::new() });
                            }
                        }
                    }
                    b"a:r" => run = Run { bold: is_title, ..Default::default() },
                    b"a:rPr" => {
                        if attr(&e, "b").as_deref() == Some("1") {
                            run.bold = true;
                        }
                        if attr(&e, "i").as_deref() == Some("1") {
                            run.italic = true;
                        }
                        if attr(&e, "u").is_some_and(|u| u != "none") {
                            run.underline = true;
                        }
                    }
                    b"a:t" => in_t = !empty,
                    b"a:br" => {
                        if let Some(p) = cur.as_mut() {
                            p.push(Run { text: "\n".into(), ..Default::default() });
                        }
                    }
                    _ => {}
                },
                Ok(Event::Text(t)) if in_t => {
                    if let (Some(p), Ok(s)) = (cur.as_mut(), t.decode()) {
                        p.push(Run { text: s.into_owned(), ..run.clone() });
                    }
                }
                Ok(Event::GeneralRef(rf)) if in_t => {
                    if let (Some(p), Some(s)) = (cur.as_mut(), general_ref_text(&rf)) {
                        p.push(Run { text: s, ..run.clone() });
                    }
                }
                Ok(Event::End(e)) => match e.name().as_ref() {
                    b"a:t" => in_t = false,
                    b"a:p" => {
                        if let Some(mut p) = cur.take() {
                            if is_title {
                                p.heading = 2;
                            }
                            if !p.plain().trim().is_empty() {
                                b.para(p);
                            }
                        }
                    }
                    _ => {}
                },
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
        }
    }
    b.finish()
}

// ───────────────────────── markdown ─────────────────────────

fn md_flush(out: &mut Vec<Run>, cur: &mut String, base: &Run, bold: bool, italic: bool, strike: bool) {
    if cur.is_empty() {
        return;
    }
    out.push(Run { text: std::mem::take(cur), bold: base.bold || bold, italic: base.italic || italic, strike, ..base.clone() });
}

fn md_inline(s: &str, base: &Run) -> Vec<Run> {
    let c: Vec<char> = s.chars().collect();
    let (mut out, mut cur) = (Vec::new(), String::new());
    let (mut bold, mut italic, mut strike) = (false, false, false);
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        let next = c.get(i + 1).copied();
        let prev = if i > 0 { Some(c[i - 1]) } else { None };
        match ch {
            '\\' if next.is_some_and(|n| n.is_ascii_punctuation()) => {
                cur.push(next.unwrap());
                i += 2;
                continue;
            }
            '`' => {
                if let Some(end) = c[i + 1..].iter().position(|x| *x == '`') {
                    md_flush(&mut out, &mut cur, base, bold, italic, strike);
                    let code: String = c[i + 1..i + 1 + end].iter().collect();
                    out.push(Run { text: code, code: true, ..base.clone() });
                    i += end + 2;
                    continue;
                }
            }
            '*' | '_' if next == Some(ch) => {
                md_flush(&mut out, &mut cur, base, bold, italic, strike);
                bold = !bold;
                i += 2;
                continue;
            }
            '~' if next == Some('~') => {
                md_flush(&mut out, &mut cur, base, bold, italic, strike);
                strike = !strike;
                i += 2;
                continue;
            }
            '*' => {
                md_flush(&mut out, &mut cur, base, bold, italic, strike);
                italic = !italic;
                i += 1;
                continue;
            }
            '_' => {
                let inside_word = prev.is_some_and(|p| p.is_alphanumeric()) && next.is_some_and(|n| n.is_alphanumeric());
                if !inside_word {
                    md_flush(&mut out, &mut cur, base, bold, italic, strike);
                    italic = !italic;
                    i += 1;
                    continue;
                }
            }
            '!' | '[' => {
                let image = ch == '!' && next == Some('[');
                let open = if image { i + 1 } else { i };
                if c.get(open) == Some(&'[') {
                    if let Some(close) = c[open..].iter().position(|x| *x == ']').map(|p| p + open) {
                        if c.get(close + 1) == Some(&'(') {
                            if let Some(end) = c[close + 2..].iter().position(|x| *x == ')').map(|p| p + close + 2) {
                                md_flush(&mut out, &mut cur, base, bold, italic, strike);
                                let label: String = c[open + 1..close].iter().collect();
                                if image {
                                    out.push(Run { text: format!("[imagen: {label}]"), italic: true, ..base.clone() });
                                } else {
                                    out.push(Run { text: label, link: true, underline: true, bold: base.bold || bold, italic: base.italic || italic, ..base.clone() });
                                }
                                i = end + 1;
                                continue;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        cur.push(ch);
        i += 1;
    }
    md_flush(&mut out, &mut cur, base, bold, italic, strike);
    out
}

fn md_is_rule(l: &str) -> bool {
    let t: String = l.chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3 && (t.chars().all(|c| c == '-') || t.chars().all(|c| c == '*') || t.chars().all(|c| c == '_'))
}

fn md_split_row(l: &str) -> Vec<String> {
    let t = l.trim().trim_start_matches('|').trim_end_matches('|');
    t.split('|').map(|c| c.trim().replace("**", "").replace('`', "")).collect()
}

fn md_is_table_sep(l: &str) -> bool {
    let t = l.trim();
    t.contains('-') && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')) && t.contains('|')
}

pub fn markdown_doc(text: &str) -> Option<RichDoc> {
    let lines: Vec<&str> = text.lines().collect();
    let mut b = Builder::default();
    let mut i = 0;
    let mut para: Vec<String> = Vec::new();
    let mut after_list = false;
    // Bloque de metadatos al principio (--- ... ---).
    if lines.first().is_some_and(|l| l.trim() == "---") {
        if let Some(end) = lines.iter().skip(1).position(|l| l.trim() == "---") {
            let meta = lines[1..=end].join("\n");
            let mut p = Para { code_block: true, ..Default::default() };
            p.push(Run { text: meta, code: true, ..Default::default() });
            b.para(p);
            i = end + 2;
        }
    }
    let flush = |b: &mut Builder, para: &mut Vec<String>| {
        if !para.is_empty() {
            let joined = para.join(" ");
            let mut p = Para::default();
            for r in md_inline(&joined, &Run::default()) {
                p.push(r);
            }
            b.para(p);
            para.clear();
        }
    };
    while i < lines.len() {
        let line = lines[i];
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            flush(&mut b, &mut para);
            let fence = &t[..3];
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with(fence) {
                code.push(lines[i]);
                i += 1;
            }
            let mut p = Para { code_block: true, ..Default::default() };
            p.push(Run { text: code.join("\n"), code: true, ..Default::default() });
            b.para(p);
            i += 1;
            continue;
        }
        if line.trim().is_empty() {
            flush(&mut b, &mut para);
            after_list = false;
            i += 1;
            continue;
        }
        let was_list = after_list;
        after_list = false;
        if let Some(hashes) = t.split(' ').next().filter(|h| !h.is_empty() && h.len() <= 6 && h.chars().all(|c| c == '#')) {
            if t.len() > hashes.len() {
                flush(&mut b, &mut para);
                let mut p = Para { heading: hashes.len() as u8, ..Default::default() };
                for r in md_inline(t[hashes.len()..].trim().trim_end_matches('#').trim(), &Run { bold: true, ..Default::default() }) {
                    p.push(r);
                }
                b.para(p);
                i += 1;
                continue;
            }
        }
        if md_is_rule(t) && !t.starts_with("* ") && !t.starts_with("- ") {
            flush(&mut b, &mut para);
            b.push(Block::Rule);
            i += 1;
            continue;
        }
        if t.contains('|') && i + 1 < lines.len() && md_is_table_sep(lines[i + 1]) {
            flush(&mut b, &mut para);
            let mut rows = vec![md_split_row(t)];
            i += 2;
            while i < lines.len() && lines[i].contains('|') && !lines[i].trim().is_empty() {
                rows.push(md_split_row(lines[i]));
                i += 1;
            }
            b.push(Block::Table { rows, header: true });
            continue;
        }
        if let Some(q) = t.strip_prefix('>') {
            flush(&mut b, &mut para);
            let mut p = Para { quote: true, ..Default::default() };
            for r in md_inline(q.trim(), &Run { italic: true, ..Default::default() }) {
                p.push(r);
            }
            b.para(p);
            i += 1;
            continue;
        }
        // Listas: "- ", "* ", "+ ", "1. ", "1) ".
        let indent = line.len() - t.len();
        let list = if let Some(rest) = ["- ", "* ", "+ "].iter().find_map(|m| t.strip_prefix(m)) {
            Some((rest.to_string(), None))
        } else {
            let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() && digits.len() < 8 && (t[digits.len()..].starts_with(". ") || t[digits.len()..].starts_with(") ")) {
                Some((t[digits.len() + 2..].to_string(), Some(digits)))
            } else {
                None
            }
        };
        if let Some((rest, num)) = list {
            flush(&mut b, &mut para);
            let level = (indent / 2).min(4) as u8;
            let (rest, check) = if let Some(r) = rest.strip_prefix("[ ] ") {
                (r.to_string(), Some("☐ "))
            } else if let Some(r) = rest.strip_prefix("[x] ").or_else(|| rest.strip_prefix("[X] ")) {
                (r.to_string(), Some("☑ "))
            } else {
                (rest, None)
            };
            let marker = match num {
                Some(n) => format!("{n}."),
                None => marker_for("bullet", level, 0),
            };
            let mut p = Para { list: Some(ListItem { level, marker }), ..Default::default() };
            if let Some(c) = check {
                p.push(Run { text: c.to_string(), ..Default::default() });
            }
            for r in md_inline(rest.trim(), &Run::default()) {
                p.push(r);
            }
            b.para(p);
            after_list = true;
            i += 1;
            continue;
        }
        // Línea con sangría justo después de un ítem de lista: es la continuación de ese ítem.
        if indent >= 2 && para.is_empty() && was_list {
            if let Some(Block::Para(p)) = b.blocks.last_mut() {
                if p.list.is_some() {
                    p.push(Run { text: " ".into(), ..Default::default() });
                    for r in md_inline(t.trim_end(), &Run::default()) {
                        p.push(r);
                    }
                    after_list = true;
                    i += 1;
                    continue;
                }
            }
        }
        para.push(t.trim_end().to_string());
        i += 1;
    }
    flush(&mut b, &mut para);
    b.finish()
}

// ───────────────────────── csv / tsv ─────────────────────────

pub fn csv_doc(text: &str, delim: char) -> Option<RichDoc> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let (mut row, mut cell, mut quoted) = (Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    let mut truncated = false;
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cell.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                cell.push(c);
            }
            continue;
        }
        match c {
            '"' if cell.is_empty() => quoted = true,
            c if c == delim => row.push(std::mem::take(&mut cell)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
                if rows.len() >= MAX_TABLE_ROWS {
                    truncated = true;
                    break;
                }
            }
            c => cell.push(c),
        }
    }
    if !truncated && (!cell.is_empty() || !row.is_empty()) {
        row.push(cell);
        rows.push(row);
    }
    for r in rows.iter_mut() {
        if r.len() > MAX_TABLE_COLS {
            r.truncate(MAX_TABLE_COLS);
            truncated = true;
        }
    }
    rows.retain(|r| r.iter().any(|c| !c.trim().is_empty()));
    if rows.is_empty() {
        return None;
    }
    Some(RichDoc { blocks: vec![Block::Table { rows, header: true }], truncated })
}

// ───────────────────────── rtf ─────────────────────────

fn cp1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', ' ', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', ' ', 'Ž', ' ', ' ', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', ' ', 'ž', 'Ÿ',
    ];
    if (0x80..0xa0).contains(&b) {
        HIGH[(b - 0x80) as usize]
    } else {
        b as char
    }
}

pub fn rtf_doc(text: &str) -> Option<RichDoc> {
    if !text.trim_start().starts_with("{\\rtf") {
        return None;
    }
    #[derive(Clone, Default)]
    struct St {
        skip: bool,
        bold: bool,
        italic: bool,
        underline: bool,
        size: Option<f32>,
    }
    let skip_words = ["fonttbl", "colortbl", "stylesheet", "info", "pict", "header", "footer", "footnote", "fldinst", "generator", "listtable", "listoverridetable", "rsidtbl", "themedata", "colorschememapping", "datastore", "latentstyles", "xmlnstbl", "object", "headerl", "headerr", "footerl", "footerr"];
    let bytes: Vec<char> = text.chars().collect();
    let (mut stack, mut st): (Vec<St>, St) = (Vec::new(), St::default());
    let mut b = Builder::default();
    let mut cur = Para::default();
    let mut align = Align::Left;
    let mut buf = String::new();
    let mut i = 0;
    macro_rules! flush_text {
        () => {
            if !buf.is_empty() {
                cur.push(Run { text: std::mem::take(&mut buf), bold: st.bold, italic: st.italic, underline: st.underline, size: st.size, ..Default::default() });
            }
        };
    }
    while i < bytes.len() {
        let c = bytes[i];
        match c {
            '{' => {
                flush_text!();
                stack.push(st.clone());
                i += 1;
                if bytes.get(i) == Some(&'\\') && bytes.get(i + 1) == Some(&'*') {
                    st.skip = true;
                }
            }
            '}' => {
                flush_text!();
                if let Some(s) = stack.pop() {
                    st = s;
                }
                i += 1;
            }
            '\\' => {
                i += 1;
                let Some(&n) = bytes.get(i) else { break };
                if !n.is_ascii_alphabetic() {
                    i += 1;
                    match n {
                        '\\' | '{' | '}' if !st.skip => buf.push(n),
                        '~' if !st.skip => buf.push('\u{a0}'),
                        '\'' => {
                            let hex: String = bytes.iter().skip(i).take(2).collect();
                            i += 2;
                            if !st.skip {
                                if let Ok(v) = u8::from_str_radix(&hex, 16) {
                                    buf.push(cp1252(v));
                                }
                            }
                        }
                        _ => {}
                    }
                    continue;
                }
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let word: String = bytes[start..i].iter().collect();
                let mut num: Option<i32> = None;
                let ns = i;
                if bytes.get(i) == Some(&'-') {
                    i += 1;
                }
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                if i > ns {
                    num = bytes[ns..i].iter().collect::<String>().parse().ok();
                }
                if bytes.get(i) == Some(&' ') {
                    i += 1;
                }
                if skip_words.contains(&word.as_str()) {
                    st.skip = true;
                    continue;
                }
                if st.skip {
                    continue;
                }
                let on = num != Some(0);
                match word.as_str() {
                    "par" | "sect" => {
                        flush_text!();
                        cur.align = align;
                        let p = std::mem::take(&mut cur);
                        b.para(p);
                    }
                    "pard" => align = Align::Left,
                    "qc" => align = Align::Center,
                    "qr" => align = Align::Right,
                    "qj" => align = Align::Justify,
                    "ql" => align = Align::Left,
                    "line" => buf.push('\n'),
                    "tab" => buf.push('\t'),
                    "emdash" => buf.push('—'),
                    "endash" => buf.push('–'),
                    "bullet" => buf.push('•'),
                    "lquote" => buf.push('‘'),
                    "rquote" => buf.push('’'),
                    "ldblquote" => buf.push('“'),
                    "rdblquote" => buf.push('”'),
                    "b" => {
                        flush_text!();
                        st.bold = on;
                    }
                    "i" => {
                        flush_text!();
                        st.italic = on;
                    }
                    "ul" => {
                        flush_text!();
                        st.underline = on;
                    }
                    "ulnone" => {
                        flush_text!();
                        st.underline = false;
                    }
                    "fs" => {
                        flush_text!();
                        st.size = num.map(|n| n as f32 / 2.0);
                    }
                    "uc" => {}
                    "u" => {
                        if let Some(n) = num {
                            let code = if n < 0 { (n + 65536) as u32 } else { n as u32 };
                            if let Some(ch) = char::from_u32(code) {
                                buf.push(ch);
                            }
                            // El carácter de reemplazo que sigue (normalmente "?") se descarta.
                            if bytes.get(i) == Some(&'?') {
                                i += 1;
                            } else if bytes.get(i) == Some(&'\\') && bytes.get(i + 1) == Some(&'\'') {
                                i += 4;
                            }
                        }
                    }
                    _ => {}
                }
            }
            '\r' | '\n' => i += 1,
            _ => {
                if !st.skip {
                    buf.push(c);
                }
                i += 1;
            }
        }
    }
    flush_text!();
    b.para(cur);
    b.finish()
}

// ───────────────────────── punto de entrada ─────────────────────────

fn read_text(path: &str, max: usize) -> Option<String> {
    let f = std::fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    f.take(max as u64).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// ¿Esta extensión tiene una vista con formato propia (sin LibreOffice)?
pub fn is_rich_extension(ext: &str) -> bool {
    matches!(ext, "docx" | "odt" | "ods" | "odp" | "pptx" | "xlsx" | "rtf" | "md" | "markdown" | "csv" | "tsv")
}

/// Lee el documento a un modelo con formato. `None` si no se puede (archivo dañado, protegido...).
pub fn load(path: &str, ext: &str) -> Option<RichDoc> {
    match ext {
        "docx" => parse_docx(&mut open_zip(path)?),
        "odt" | "ods" | "odp" => parse_odf(&mut open_zip(path)?, ext),
        "xlsx" => parse_xlsx(&mut open_zip(path)?),
        "pptx" => parse_pptx(&mut open_zip(path)?),
        "rtf" => rtf_doc(&read_text(path, 4_000_000)?),
        "md" | "markdown" => markdown_doc(&read_text(path, 1_000_000)?),
        "csv" => {
            let t = read_text(path, 2_000_000)?;
            let first = t.lines().next().unwrap_or("");
            let delim = [',', ';', '\t', '|'].into_iter().max_by_key(|d| first.matches(*d).count()).unwrap_or(',');
            csv_doc(&t, delim)
        }
        "tsv" => csv_doc(&read_text(path, 2_000_000)?, '\t'),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_basico() {
        let d = markdown_doc("# Título\n\nHola **mundo** y `code`.\n\n- uno\n- dos\n\n| a | b |\n|---|---|\n| 1 | 2 |\n").unwrap();
        assert!(matches!(&d.blocks[0], Block::Para(p) if p.heading == 1));
        let Block::Para(p) = &d.blocks[1] else { panic!() };
        assert!(p.runs.iter().any(|r| r.bold && r.text == "mundo"));
        assert!(p.runs.iter().any(|r| r.code));
        assert!(d.blocks.iter().any(|b| matches!(b, Block::Table { rows, .. } if rows.len() == 2)));
        assert!(d.blocks.iter().any(|b| matches!(b, Block::Para(p) if p.list.is_some())));
    }

    #[test]
    fn csv_con_comillas() {
        let d = csv_doc("a,b\n\"x,y\",\"z\"\"w\"\n", ',').unwrap();
        let Block::Table { rows, .. } = &d.blocks[0] else { panic!() };
        assert_eq!(rows[1], vec!["x,y".to_string(), "z\"w".to_string()]);
    }

    #[test]
    fn rtf_simple() {
        let d = rtf_doc("{\\rtf1\\ansi{\\fonttbl{\\f0 Arial;}}\\pard Hola \\b mundo\\b0\\par Chao\\par}").unwrap();
        let Block::Para(p) = &d.blocks[0] else { panic!() };
        assert_eq!(p.plain(), "Hola mundo");
        assert!(p.runs.iter().any(|r| r.bold));
    }

    /// quick-xml 0.41 separó las entidades del texto en un evento aparte
    /// (`Event::GeneralRef`, ver `general_ref_text`): sin manejarlo, un "&" literal
    /// (siempre va como "&amp;" en el XML de office) desaparecía de la vista previa.
    #[test]
    fn entidades_y_referencias_numericas_no_se_pierden() {
        let shared = xlsx_shared("<sst><si><t>Tom &amp; Jerry</t></si><si><t>a &lt;b&gt; c &#38; &#x26; d</t></si></sst>");
        assert_eq!(shared, vec!["Tom & Jerry".to_string(), "a <b> c & & d".to_string()]);

        let rows = xlsx_sheet(r#"<sheetData><row><c r="A1" t="inlineStr"><t>uno &amp; dos</t></c></row></sheetData>"#, &[]);
        assert_eq!(rows[0][0], "uno & dos");
    }
}
