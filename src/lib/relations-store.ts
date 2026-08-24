// Cálculo de agrupamiento visual ("archivo fantasma" que sigue al
// principal) a partir de las reglas guardadas en el backend. Se computa acá
// en el frontend, sobre la lista que list_dir ya trajo — no hay ida y
// vuelta extra por carpeta.

import type { EntryMeta, FileGroup, RelationRule } from "./types";
import { api } from "./invoke";

let cachedRules: RelationRule[] | null = null;

export async function loadRules(force = false): Promise<RelationRule[]> {
  if (cachedRules && !force) return cachedRules;
  cachedRules = await api.listRelationRules();
  return cachedRules;
}

export function invalidateRulesCache() {
  cachedRules = null;
}

function stemAndExt(name: string): { stem: string; ext: string } {
  const idx = name.lastIndexOf(".");
  if (idx <= 0) return { stem: name, ext: "" };
  return { stem: name.slice(0, idx), ext: name.slice(idx + 1).toLowerCase() };
}

export function computeGroups(entries: EntryMeta[], rules: RelationRule[]): FileGroup[] {
  const files = entries.filter((e) => !e.is_dir);
  const dirs = entries.filter((e) => e.is_dir);
  const used = new Set<string>(); // paths ya asignados a un grupo
  const groups: FileGroup[] = [];

  const enabledRules = rules.filter((r) => r.enabled);

  for (const rule of enabledRules) {
    if (rule.kind.kind === "SameStem") {
      const wantedExts = rule.kind.extensions.map((e) => e.toLowerCase());
      const byStem = new Map<string, EntryMeta[]>();
      for (const f of files) {
        if (used.has(f.path)) continue;
        const { stem, ext } = stemAndExt(f.name);
        if (!wantedExts.includes(ext)) continue;
        const key = stem.toLowerCase();
        if (!byStem.has(key)) byStem.set(key, []);
        byStem.get(key)!.push(f);
      }
      for (const siblings of byStem.values()) {
        if (siblings.length < 2) continue; // no hay nada que agrupar solo
        siblings.sort((a, b) => {
          const ea = stemAndExt(a.name).ext;
          const eb = stemAndExt(b.name).ext;
          return wantedExts.indexOf(ea) - wantedExts.indexOf(eb);
        });
        const [primary, ...secondary] = siblings;
        for (const s of siblings) used.add(s.path);
        groups.push({
          primary,
          secondary,
          ruleId: rule.id,
          ruleCascadeDelete: rule.cascade_delete,
          ruleCascadeMove: rule.cascade_move,
        });
      }
    } else if (rule.kind.kind === "SuffixGroup") {
      const suffixes = rule.kind.strip_suffixes.map((s) => s.toLowerCase());
      const byBase = new Map<string, { entry: EntryMeta; hasSuffix: boolean }[]>();
      for (const f of files) {
        if (used.has(f.path)) continue;
        const { stem } = stemAndExt(f.name);
        const stemLower = stem.toLowerCase();
        const matched = suffixes.find((suf) => stemLower.endsWith(suf));
        const base = matched ? stemLower.slice(0, stemLower.length - matched.length) : stemLower;
        if (!base) continue;
        if (!byBase.has(base)) byBase.set(base, []);
        byBase.get(base)!.push({ entry: f, hasSuffix: !!matched });
      }
      for (const siblings of byBase.values()) {
        if (siblings.length < 2) continue;
        const bare = siblings.find((s) => !s.hasSuffix);
        const primary = (bare ?? siblings[0]).entry;
        const secondary = siblings.filter((s) => s.entry.path !== primary.path).map((s) => s.entry);
        for (const s of siblings) used.add(s.entry.path);
        groups.push({
          primary,
          secondary,
          ruleId: rule.id,
          ruleCascadeDelete: rule.cascade_delete,
          ruleCascadeMove: rule.cascade_move,
        });
      }
    }
  }

  // Todo lo que no cayó en ninguna regla queda como grupo "solo" — la UI
  // los renderiza exactamente igual, solo que sin fantasmas debajo.
  for (const f of files) {
    if (!used.has(f.path)) {
      groups.push({ primary: f, secondary: [], ruleId: null, ruleCascadeDelete: false, ruleCascadeMove: false });
    }
  }
  for (const d of dirs) {
    groups.push({ primary: d, secondary: [], ruleId: null, ruleCascadeDelete: false, ruleCascadeMove: false });
  }

  return groups;
}
