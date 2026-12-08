// Reglas de "detección de relaciones" (agrupar .blend con .blend1, texturas
// roughness/metallic/normal con su base, etc). La regla se guarda acá; el
// AGRUPAMIENTO en sí (compute_groups, más abajo) se calcula sobre la lista
// que app/src/main.rs ya tiene en memoria después de leer la carpeta —
// evita una ida y vuelta aparte por cada carpeta que se abre.

use crate::sidecar;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};

const FILE: &str = "relations.json";

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "kind")]
pub enum RuleKind {
    /// Mismo nombre base, distinta extensión. La primera extensión de la
    /// lista que exista en la carpeta es la "principal"; el resto queda
    /// agrupado (fantasma) debajo. Ej: exts=["blend","blend1"].
    SameStem { extensions: Vec<String> },
    /// Agrupa por nombre base quitando sufijos conocidos (case-insensitive)
    /// antes de la extensión. Ej: strip=["_roughness","_metallic","_normal",
    /// "_basecolor","_ao","_height"] agrupa textura_basecolor.png +
    /// textura_roughness.png bajo "textura".
    SuffixGroup { strip_suffixes: Vec<String> },
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RelationRule {
    pub id: String,
    pub name: String,
    pub kind: RuleKind,
    pub cascade_delete: bool,
    pub cascade_move: bool,
    pub enabled: bool,
}

fn defaults() -> Vec<RelationRule> {
    vec![
        RelationRule {
            id: "builtin-blend".into(),
            name: "Blender (.blend + backups .blend1/.blend2)".into(),
            kind: RuleKind::SameStem {
                extensions: vec!["blend".into(), "blend1".into(), "blend2".into(), "blend3".into()],
            },
            cascade_delete: true,
            cascade_move: true,
            enabled: true,
        },
        RelationRule {
            id: "builtin-textures".into(),
            name: "Mapas de textura PBR (roughness/metallic/normal/etc)".into(),
            kind: RuleKind::SuffixGroup {
                strip_suffixes: vec![
                    "_basecolor".into(), "_albedo".into(), "_diffuse".into(),
                    "_roughness".into(), "_rough".into(),
                    "_metallic".into(), "_metalness".into(),
                    "_normal".into(), "_normalgl".into(), "_normaldx".into(),
                    "_ao".into(), "_occlusion".into(),
                    "_height".into(), "_displacement".into(), "_disp".into(),
                    "_emissive".into(), "_emission".into(),
                    "_opacity".into(), "_alpha".into(),
                ],
            },
            cascade_delete: false,
            cascade_move: true,
            enabled: true,
        },
    ]
}

/// Formato en disco — un WRAPPER y no la lista cruda para poder distinguir
/// "no hay archivo todavía" (aún no se tocó nada → defaults) de "el usuario
/// BORRÓ todas las reglas a propósito" ([] persistido). Antes ambas cosas
/// se veían igual (lista vacía) y borrar todas las reglas las RESUCITABA al
/// reiniciar (bug real).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct StoredRules {
    #[serde(default = "stored_version")]
    version: u32,
    rules: Vec<RelationRule>,
}
fn stored_version() -> u32 {
    1
}

fn store() -> &'static Mutex<Vec<RelationRule>> {
    static STORE: OnceLock<Mutex<Vec<RelationRule>>> = OnceLock::new();
    STORE.get_or_init(|| {
        let file = sidecar::data_dir().join(FILE);
        let loaded = if file.exists() {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            // Formato nuevo (wrapper con version) o viejo (lista cruda,
            // pre-wrapper) — el viejo se migra sin perder nada. Un archivo
            // corrupto cae en vacío (se avisa por stderr).
            serde_json::from_str::<StoredRules>(&text)
                .map(|s| s.rules)
                .unwrap_or_else(|_| {
                    eprintln!("waypoint: {FILE} en formato viejo o corrupto, se intenta migrar");
                    match serde_json::from_str::<Vec<RelationRule>>(&text) {
                        Ok(list) => {
                            // Se reescribe ya en el formato nuevo: el aviso salía en cada arranque.
                            persist(&list);
                            list
                        }
                        Err(_) => Vec::new(),
                    }
                })
        } else {
            // Aún no se tocó nada — defaults.
            defaults()
        };
        Mutex::new(loaded)
    })
}

fn persist(list: &Vec<RelationRule>) {
    let wrapper = StoredRules { version: 1, rules: list.clone() };
    let _ = sidecar::save(FILE, &wrapper);
}

pub fn list_relation_rules() -> Vec<RelationRule> {
    store().lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn save_relation_rule(rule: RelationRule) -> Result<(), String> {
    let mut list = store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = list.iter_mut().find(|r| r.id == rule.id) {
        *existing = rule;
    } else {
        list.push(rule);
    }
    persist(&list);
    Ok(())
}

pub fn delete_relation_rule(id: String) -> Result<(), String> {
    let mut list = store().lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|r| r.id != id);
    persist(&list);
    Ok(())
}

/// Un archivo "principal" con sus "fantasmas" agrupados debajo (o solo,
/// sin nada agrupado — rule_id queda None en ese caso). compute_groups,
/// más abajo, recibe la lista completa de una carpeta y arma esto.
#[derive(Serialize, Clone, Debug)]
pub struct FileGroup {
    pub primary: crate::fs_ops::EntryMeta,
    pub secondary: Vec<crate::fs_ops::EntryMeta>,
    pub rule_id: Option<String>,
    pub cascade_delete: bool,
    pub cascade_move: bool,
}

fn stem_and_ext(name: &str) -> (String, String) {
    match name.rfind('.') {
        Some(idx) if idx > 0 => (name[..idx].to_string(), name[idx + 1..].to_lowercase()),
        _ => (name.to_string(), String::new()),
    }
}

/// `stem_and_ext` sin copiar nada, para descartar rápido.
fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(idx) if idx > 0 => (&name[..idx], &name[idx + 1..]),
        _ => (name, ""),
    }
}

pub fn compute_groups(entries: &[crate::fs_ops::EntryMeta], rules: &[RelationRule]) -> Vec<FileGroup> {
    let files: Vec<&crate::fs_ops::EntryMeta> = entries.iter().filter(|e| !e.is_dir).collect();
    let dirs: Vec<&crate::fs_ops::EntryMeta> = entries.iter().filter(|e| e.is_dir).collect();
    let mut used: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut groups: Vec<FileGroup> = Vec::new();

    for rule in rules.iter().filter(|r| r.enabled) {
        match &rule.kind {
            RuleKind::SameStem { extensions } => {
                let wanted: Vec<String> = extensions.iter().map(|e| e.to_lowercase()).collect();
                let mut by_stem: std::collections::HashMap<String, Vec<&crate::fs_ops::EntryMeta>> = std::collections::HashMap::new();
                for f in &files {
                    if used.contains(&f.path) {
                        continue;
                    }
                    let ext = split_name(&f.name).1.to_lowercase();
                    if !wanted.contains(&ext) {
                        continue;
                    }
                    let stem = split_name(&f.name).0;
                    by_stem.entry(stem.to_lowercase()).or_default().push(f);
                }
                for mut siblings in by_stem.into_values() {
                    if siblings.len() < 2 {
                        continue;
                    }
                    siblings.sort_by_key(|f| {
                        let (_, ext) = stem_and_ext(&f.name);
                        wanted.iter().position(|w| w == &ext).unwrap_or(usize::MAX)
                    });
                    let (primary, secondary) = siblings.split_first().unwrap();
                    for s in &siblings {
                        used.insert(s.path.clone());
                    }
                    groups.push(FileGroup {
                        primary: (*primary).clone(),
                        secondary: secondary.iter().map(|e| (**e).clone()).collect(),
                        rule_id: Some(rule.id.clone()),
                        cascade_delete: rule.cascade_delete,
                        cascade_move: rule.cascade_move,
                    });
                }
            }
            RuleKind::SuffixGroup { strip_suffixes } => {
                let suffixes: Vec<String> = strip_suffixes.iter().map(|s| s.to_lowercase()).collect();
                // Sin ningún archivo con sufijo no puede haber grupo (ver más abajo): se evita
                // armar el índice de toda la carpeta, que en 100.000 archivos se nota.
                let any_suffixed = files.iter().filter(|f| !used.contains(&f.path)).any(|f| {
                    let stem = split_name(&f.name).0.to_lowercase();
                    suffixes.iter().any(|suf| stem.ends_with(suf.as_str()))
                });
                if !any_suffixed {
                    continue;
                }
                let mut by_base: std::collections::HashMap<String, Vec<(&crate::fs_ops::EntryMeta, bool)>> = std::collections::HashMap::new();
                for f in &files {
                    if used.contains(&f.path) {
                        continue;
                    }
                    let (stem, _) = stem_and_ext(&f.name);
                    let stem_lower = stem.to_lowercase();
                    let matched = suffixes.iter().find(|suf| stem_lower.ends_with(suf.as_str()));
                    let base = match matched {
                        Some(suf) => stem_lower[..stem_lower.len() - suf.len()].to_string(),
                        None => stem_lower.clone(),
                    };
                    if base.is_empty() {
                        continue;
                    }
                    by_base.entry(base).or_default().push((f, matched.is_some()));
                }
                for siblings in by_base.into_values() {
                    if siblings.len() < 2 {
                        continue;
                    }
                    // Bug real reportado: "dice que mi cactus.png está
                    // relacionado a mi cactus.blend, pero no tengo
                    // ninguna regla así" — el problema: si NINGUNO de
                    // los archivos con el mismo nombre base (sin
                    // extensión) tiene en realidad un sufijo de textura
                    // (_basecolor, _roughness...), esto los agrupaba
                    // igual, solo por compartir nombre — dos archivos
                    // sueltos sin ninguna relación real (un .blend y un
                    // .png que casualmente se llaman "cactus" los dos)
                    // terminaban "relacionados" sin que exista ninguna
                    // regla que diga eso. Un grupo de texturas de VERDAD
                    // necesita que AL MENOS UNO tenga el sufijo — si
                    // nadie lo tiene, no es un grupo, es una coincidencia
                    // de nombre.
                    if !siblings.iter().any(|(_, has_suffix)| *has_suffix) {
                        continue;
                    }
                    let bare = siblings.iter().find(|(_, has_suffix)| !has_suffix);
                    let primary = bare.map(|(e, _)| *e).unwrap_or(siblings[0].0);
                    let secondary: Vec<crate::fs_ops::EntryMeta> = siblings
                        .iter()
                        .filter(|(e, _)| e.path != primary.path)
                        .map(|(e, _)| (*e).clone())
                        .collect();
                    for (e, _) in &siblings {
                        used.insert(e.path.clone());
                    }
                    groups.push(FileGroup {
                        primary: primary.clone(),
                        secondary,
                        rule_id: Some(rule.id.clone()),
                        cascade_delete: rule.cascade_delete,
                        cascade_move: rule.cascade_move,
                    });
                }
            }
        }
    }

    groups.reserve(files.len() + dirs.len());
    for f in &files {
        if used.is_empty() || !used.contains(&f.path) {
            groups.push(FileGroup { primary: (*f).clone(), secondary: Vec::new(), rule_id: None, cascade_delete: false, cascade_move: false });
        }
    }
    for d in &dirs {
        groups.push(FileGroup { primary: (*d).clone(), secondary: Vec::new(), rule_id: None, cascade_delete: false, cascade_move: false });
    }

    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs_ops::EntryMeta;

    fn entry(name: &str, is_dir: bool) -> EntryMeta {
        EntryMeta {
            name: name.to_string(),
            path: format!("/carpeta/{name}"),
            is_dir,
            is_symlink: false,
            symlink_target: None,
            size: 0,
            modified: 0,
            extension: name.rfind('.').map(|i| name[i + 1..].to_lowercase()),
            mime: None,
            dotfile_hidden: name.starts_with('.'),
            app_hidden: false,
            note: None,
            tags: Vec::new(),
            custom_icon: None,
            icon_path: None,
            inner_icon_path: None,
            accessible: true,
            executable: false,
        }
    }

    #[test]
    fn agrupa_blend_con_sus_backups_el_blend_queda_primario() {
        let entries = vec![entry("escena.blend", false), entry("escena.blend1", false), entry("otro.txt", false)];
        let groups = compute_groups(&entries, &defaults());
        let blend_group = groups.iter().find(|g| g.primary.name == "escena.blend").expect("debería agrupar el .blend");
        assert_eq!(blend_group.secondary.len(), 1);
        assert_eq!(blend_group.secondary[0].name, "escena.blend1");
        assert_eq!(blend_group.rule_id.as_deref(), Some("builtin-blend"));
        // "otro.txt" no matchea la regla — tiene que quedar solo, sin agrupar.
        let lone = groups.iter().find(|g| g.primary.name == "otro.txt").expect("otro.txt debería seguir estando");
        assert!(lone.secondary.is_empty());
        assert!(lone.rule_id.is_none());
    }

    #[test]
    fn agrupa_texturas_pbr_por_sufijo_y_el_nombre_sin_sufijo_es_primario() {
        let entries = vec![
            entry("piso_basecolor.png", false),
            entry("piso_roughness.png", false),
            entry("piso_normal.png", false),
        ];
        let groups = compute_groups(&entries, &defaults());
        assert_eq!(groups.len(), 1);
        // Ninguno de los tres se llama "piso.png" a secas — sin ese
        // "bare" de referencia, compute_groups cae al primero que
        // encuentre como primario (no hay un criterio más específico).
        assert_eq!(groups[0].secondary.len(), 2);
    }

    #[test]
    fn archivo_sin_ninguna_regla_matcheable_queda_solo() {
        let entries = vec![entry("informe.docx", false)];
        let groups = compute_groups(&entries, &defaults());
        assert_eq!(groups.len(), 1);
        assert!(groups[0].secondary.is_empty());
        assert!(groups[0].rule_id.is_none());
    }

    #[test]
    fn las_carpetas_nunca_se_agrupan_ni_se_usan_como_secundarias() {
        let entries = vec![entry("Proyectos", true), entry("escena.blend", false), entry("escena.blend1", false)];
        let groups = compute_groups(&entries, &defaults());
        let dir_group = groups.iter().find(|g| g.primary.name == "Proyectos").expect("la carpeta debería seguir en la lista");
        assert!(dir_group.secondary.is_empty());
    }

    #[test]
    fn regla_deshabilitada_no_agrupa_nada() {
        let mut rules = defaults();
        for r in rules.iter_mut() {
            r.enabled = false;
        }
        let entries = vec![entry("escena.blend", false), entry("escena.blend1", false)];
        let groups = compute_groups(&entries, &rules);
        assert_eq!(groups.len(), 2);
        assert!(groups.iter().all(|g| g.secondary.is_empty()));
    }
}

