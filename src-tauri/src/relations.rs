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

#[tauri::command]
pub fn list_relation_rules() -> Vec<RelationRule> {
    store().lock().unwrap().clone()
}

#[tauri::command]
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

#[tauri::command]
pub fn delete_relation_rule(id: String) -> Result<(), String> {
    let mut list = store().lock().unwrap();
    list.retain(|r| r.id != id);
    persist(&list);
    Ok(())
}
