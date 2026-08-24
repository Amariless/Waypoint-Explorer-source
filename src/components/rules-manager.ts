import { icon } from "../lib/icons";
import { api } from "../lib/invoke";
import { invalidateRulesCache } from "../lib/relations-store";
import { openModal, promptDialog, confirmDialog } from "./dialogs";
import type { RelationRule } from "../lib/types";

export async function showRulesManager() {
  const body = document.createElement("div");
  body.style.minWidth = "420px";

  const desc = document.createElement("p");
  desc.className = "dim";
  desc.style.marginTop = "0";
  desc.textContent =
    "Reglas para agrupar archivos relacionados visualmente (ej. .blend con sus backups, o mapas de textura con su base). El archivo secundario queda como 'fantasma' debajo del principal.";
  body.appendChild(desc);

  const list = document.createElement("div");
  body.appendChild(list);

  const addBtn = document.createElement("button");
  addBtn.className = "btn";
  addBtn.style.marginTop = "8px";
  addBtn.innerHTML = `${icon("plus", 14)} Nueva regla`;
  addBtn.addEventListener("click", () => addRule());
  body.appendChild(addBtn);

  async function render() {
    list.innerHTML = "";
    const rules = await api.listRelationRules();
    for (const rule of rules) {
      list.appendChild(ruleRow(rule));
    }
  }

  function ruleRow(rule: RelationRule): HTMLElement {
    const row = document.createElement("div");
    row.className = "rule-row";
    const kindDesc =
      rule.kind.kind === "SameStem"
        ? `Mismo nombre, extensiones: ${rule.kind.extensions.join(", ")}`
        : `Agrupa por sufijos: ${rule.kind.strip_suffixes.join(", ")}`;
    row.innerHTML = `
      <div class="rule-name">
        <div>${escapeHtml(rule.name)}</div>
        <div class="rule-meta">${escapeHtml(kindDesc)}</div>
        <div class="rule-meta">Cascada: ${rule.cascade_delete ? "elimina" : "no elimina"} juntos · ${rule.cascade_move ? "mueve" : "no mueve"} juntos</div>
      </div>
    `;
    const toggleBtn = document.createElement("button");
    toggleBtn.className = "icon-btn" + (rule.enabled ? " active" : "");
    toggleBtn.title = rule.enabled ? "Activa" : "Desactivada";
    toggleBtn.innerHTML = icon(rule.enabled ? "check" : "x", 14);
    toggleBtn.addEventListener("click", async () => {
      await api.saveRelationRule({ ...rule, enabled: !rule.enabled });
      invalidateRulesCache();
      render();
    });
    row.appendChild(toggleBtn);
    const delBtn = document.createElement("button");
    delBtn.className = "icon-btn";
    delBtn.title = "Eliminar regla";
    delBtn.innerHTML = icon("trash2", 14);
    delBtn.addEventListener("click", async () => {
      const ok = await confirmDialog({ title: "Eliminar regla", message: `¿Eliminar "${rule.name}"?`, danger: true });
      if (!ok) return;
      await api.deleteRelationRule(rule.id);
      invalidateRulesCache();
      render();
    });
    row.appendChild(delBtn);
    return row;
  }

  async function addRule() {
    const name = await promptDialog({ title: "Nueva regla", label: "Nombre de la regla" });
    if (!name) return;
    const kindChoice = confirm("¿Es del tipo 'mismo nombre, distinta extensión' (ej. .blend/.blend1)?\nCancelar = agrupar por sufijos (ej. texturas _roughness/_normal).");
    let kind: RelationRule["kind"];
    if (kindChoice) {
      const exts = await promptDialog({ title: "Extensiones", label: "Extensiones separadas por coma (la primera es la principal)", initialValue: "ext1,ext2" });
      if (!exts) return;
      kind = { kind: "SameStem", extensions: exts.split(",").map((s) => s.trim()).filter(Boolean) };
    } else {
      const suf = await promptDialog({ title: "Sufijos", label: "Sufijos separados por coma (ej. _roughness,_normal)", initialValue: "_suffix1,_suffix2" });
      if (!suf) return;
      kind = { kind: "SuffixGroup", strip_suffixes: suf.split(",").map((s) => s.trim()).filter(Boolean) };
    }
    await api.saveRelationRule({
      id: crypto.randomUUID(),
      name,
      kind,
      cascade_delete: false,
      cascade_move: true,
      enabled: true,
    });
    invalidateRulesCache();
    render();
  }

  function escapeHtml(s: string): string {
    const div = document.createElement("div");
    div.textContent = s;
    return div.innerHTML;
  }

  render();
  openModal(body, { title: "Reglas de relación entre archivos" });
}
