// Reglas de "detección de relaciones" (agrupar .blend con .blend1, texturas
// roughness/metallic/normal con su base, etc). La regla se guarda acá; el
// AGRUPAMIENTO en sí se calcula en el frontend sobre la lista que ya tiene
// en memoria (evita ida y vuelta por cada carpeta que se abre) — ver
// src/lib/relations-store.ts.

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

fn store() -> &'static Mutex<Vec<RelationRule>> {
    static STORE: OnceLock<Mutex<Vec<RelationRule>>> = OnceLock::new();
    STORE.get_or_init(|| {
        let loaded: Vec<RelationRule> = sidecar::load(FILE);
        Mutex::new(if loaded.is_empty() { defaults() } else { loaded })
    })
}

fn persist(list: &Vec<RelationRule>) {
    let _ = sidecar::save(FILE, list);
}

pub fn list_relation_rules() -> Vec<RelationRule> {
    store().lock().unwrap().clone()
}

pub fn save_relation_rule(rule: RelationRule) -> Result<(), String> {
    let mut list = store().lock().unwrap();
    if let Some(existing) = list.iter_mut().find(|r| r.id == rule.id) {
        *existing = rule;
    } else {
        list.push(rule);
    }
    persist(&list);
    Ok(())
}

pub fn delete_relation_rule(id: String) -> Result<(), String> {
    let mut list = store().lock().unwrap();
    list.retain(|r| r.id != id);
    persist(&list);
    Ok(())
}

/// Un archivo "principal" con sus "fantasmas" agrupados debajo (o solo,
/// sin nada agrupado — rule_id queda None en ese caso). Portado de
/// src/lib/relations-store.ts (computeGroups) — en la versión web esto
/// vivía en el FRONTEND (nunca fue un comando de Tauri, por eso no había
/// quedado portado junto con el resto de fs_ops/etc en la primera pasada).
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
                    let (stem, ext) = stem_and_ext(&f.name);
                    if !wanted.contains(&ext) {
                        continue;
                    }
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

    for f in &files {
        if !used.contains(&f.path) {
            groups.push(FileGroup { primary: (*f).clone(), secondary: Vec::new(), rule_id: None, cascade_delete: false, cascade_move: false });
        }
    }
    for d in &dirs {
        groups.push(FileGroup { primary: (*d).clone(), secondary: Vec::new(), rule_id: None, cascade_delete: false, cascade_move: false });
    }

    groups
}


