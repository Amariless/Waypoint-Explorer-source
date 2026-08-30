import { icon, iconForExtension } from "../lib/icons";
import { api } from "../lib/invoke";
import { invalidateRulesCache } from "../lib/relations-store";
import { openModal, confirmDialog } from "./dialogs";
import { createChipInput } from "./chip-input";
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
  addBtn.addEventListener("click", () => editRuleDialog());
  body.appendChild(addBtn);

  async function render() {
    list.innerHTML = "";
    const rules = await api.listRelationRules();
    // Pedido explícito: "asegurate que todas las relaciones si o si esten
    // listadas" — antes, si UNA regla tenía una forma inesperada,
    // ruleRow() tiraba y el for cortaba ahí mismo, dejando el resto de la
    // lista (todo lo que venía después) invisible sin ningún aviso. Cada
    // fila ahora se arma aislada: si una falla, se ve como fila rota en
    // vez de tapar a las demás.
    for (const rule of rules) {
      try {
        list.appendChild(ruleRow(rule));
      } catch (err) {
        console.error("No se pudo mostrar la regla", rule, err);
        const broken = document.createElement("div");
        broken.className = "rule-row";
        broken.innerHTML = `<div class="rule-name"><div>${escapeHtml(rule?.name ?? rule?.id ?? "(sin nombre)")}</div><div class="rule-meta">Esta regla tiene un formato inesperado y no se pudo mostrar bien — revisala.</div></div>`;
        list.appendChild(broken);
      }
    }
  }

  // Ícono de la extensión principal antes del nombre — a pedido, para que
  // en un vistazo se sepa de qué tipo de archivo es la regla sin tener que
  // leer el texto entero.
  function mainExtension(rule: RelationRule): string | undefined {
    return rule.kind.kind === "SameStem" ? rule.kind.extensions[0] : undefined;
  }

  function ruleRow(rule: RelationRule): HTMLElement {
    const row = document.createElement("div");
    row.className = "rule-row";
    const kindDesc =
      rule.kind.kind === "SameStem"
        ? `archivo.{${rule.kind.extensions.join(", ")}}`
        : `Agrupa por sufijos: ${rule.kind.strip_suffixes.join(", ")}`;
    const ext = mainExtension(rule);
    const iconSpan = document.createElement("span");
    iconSpan.className = "rule-icon";
    iconSpan.innerHTML = icon(ext ? iconForExtension(ext) : "link2", 20);
    row.appendChild(iconSpan);
    const nameDiv = document.createElement("div");
    nameDiv.className = "rule-name";
    nameDiv.innerHTML = `
      <div>${escapeHtml(rule.name)}</div>
      <div class="rule-meta">${escapeHtml(kindDesc)}</div>
      <div class="rule-meta">Cascada: ${rule.cascade_delete ? "elimina" : "no elimina"} juntos · ${rule.cascade_move ? "mueve" : "no mueve"} juntos</div>
    `;
    row.appendChild(nameDiv);
    const editBtn = document.createElement("button");
    editBtn.className = "icon-btn";
    editBtn.title = "Editar";
    editBtn.innerHTML = icon("pencil", 14);
    editBtn.addEventListener("click", () => editRuleDialog(rule));
    row.appendChild(editBtn);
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

  // Reemplaza al viejo flujo de confirm()+promptDialog con texto separado
  // por comas — bug/pedido real: "el sistema de relación de archivos no es
  // tan intuitivo, que sean cajas distintas en vez de separar por coma, y
  // que al principio haya un 'archivo.' que no se pueda eliminar y esté
  // con menor contraste para dar a entender mejor".
  async function editRuleDialog(existing?: RelationRule) {
    const form = document.createElement("div");

    const nameField = document.createElement("div");
    nameField.className = "field";
    nameField.innerHTML = `<label>Nombre de la regla</label>`;
    const nameInput = document.createElement("input");
    nameInput.value = existing?.name ?? "";
    nameInput.placeholder = "ej. Modelos de Blender";
    nameField.appendChild(nameInput);
    form.appendChild(nameField);

    const kindField = document.createElement("div");
    kindField.className = "field";
    kindField.innerHTML = `<label>Tipo de agrupamiento</label>`;
    const kindRow = document.createElement("div");
    kindRow.style.cssText = "display:flex; gap:6px;";
    const sameStemBtn = document.createElement("button");
    sameStemBtn.type = "button";
    sameStemBtn.className = "btn";
    sameStemBtn.textContent = "Mismo nombre, otra extensión";
    const suffixBtn = document.createElement("button");
    suffixBtn.type = "button";
    suffixBtn.className = "btn";
    suffixBtn.textContent = "Agrupar por sufijo";
    kindRow.append(sameStemBtn, suffixBtn);
    kindField.appendChild(kindRow);
    form.appendChild(kindField);

    let kind: "SameStem" | "SuffixGroup" = existing?.kind.kind ?? "SameStem";

    const chipsField = document.createElement("div");
    chipsField.className = "field";
    form.appendChild(chipsField);

    // Referencia mutable al chip-input actual, para leerla al guardar —
    // se reconstruye entera cada vez que se cambia de tipo.
    let chipHandle = mountChips();

    function mountChips() {
      chipsField.innerHTML = "";
      if (kind === "SameStem") {
        chipsField.innerHTML = `<label>Extensiones — la primera es la principal, "archivo." es solo para mostrar el patrón</label>`;
        const initial = existing?.kind.kind === "SameStem" ? existing.kind.extensions : [];
        const handle = createChipInput({ lockedPrefix: "archivo.", placeholder: "extensión…", initial });
        chipsField.appendChild(handle.el);
        return handle;
      } else {
        chipsField.innerHTML = `<label>Sufijos a agrupar (antes de la extensión, ej. "_normal")</label>`;
        const initial = existing?.kind.kind === "SuffixGroup" ? existing.kind.strip_suffixes : [];
        const handle = createChipInput({ placeholder: "sufijo…", initial });
        chipsField.appendChild(handle.el);
        return handle;
      }
    }

    function renderKindButtons() {
      sameStemBtn.classList.toggle("primary", kind === "SameStem");
      suffixBtn.classList.toggle("primary", kind === "SuffixGroup");
    }
    renderKindButtons();

    sameStemBtn.addEventListener("click", () => {
      if (kind === "SameStem") return;
      kind = "SameStem";
      renderKindButtons();
      chipHandle = mountChips();
    });
    suffixBtn.addEventListener("click", () => {
      if (kind === "SuffixGroup") return;
      kind = "SuffixGroup";
      renderKindButtons();
      chipHandle = mountChips();
    });

    // Bug real reportado: acá abajo iban dos <label> con un textNode crudo
    // como hijo de flex ("display:flex" en el label mismo) — Chromium lo
    // banca (el texto envuelve solo), pero WebKitGTK (el motor real acá en
    // Linux, ver el comentario grande de "-webkit-user-select" en
    // global.css para el mismo patrón de bug) NO envuelve un textNode
    // suelto dentro de un flex item: el label queda angosto (del ancho del
    // checkbox nomás) y el texto entero se derrama afuera de la caja, sin
    // wrap y sin recortar → ilegible. Fix: el texto va en un <span> propio
    // con la clase .cascade-option (min-width:0 + flex:1 en global.css),
    // que es el override estándar para que un hijo de flex SÍ pueda
    // encogerse/envolver en vez de imponer su ancho completo.
    const cascadeField = document.createElement("div");
    cascadeField.className = "field cascade-options";
    const cascadeDeleteLabel = document.createElement("label");
    cascadeDeleteLabel.className = "cascade-option";
    const cascadeDeleteCheck = document.createElement("input");
    cascadeDeleteCheck.type = "checkbox";
    cascadeDeleteCheck.checked = existing?.cascade_delete ?? false;
    const cascadeDeleteText = document.createElement("span");
    cascadeDeleteText.textContent = "Eliminar los secundarios junto con el principal";
    cascadeDeleteLabel.append(cascadeDeleteCheck, cascadeDeleteText);
    const cascadeMoveLabel = document.createElement("label");
    cascadeMoveLabel.className = "cascade-option";
    const cascadeMoveCheck = document.createElement("input");
    cascadeMoveCheck.type = "checkbox";
    cascadeMoveCheck.checked = existing?.cascade_move ?? true;
    const cascadeMoveText = document.createElement("span");
    cascadeMoveText.textContent = "Mover/copiar los secundarios junto con el principal";
    cascadeMoveLabel.append(cascadeMoveCheck, cascadeMoveText);
    cascadeField.append(cascadeDeleteLabel, cascadeMoveLabel);
    form.appendChild(cascadeField);

    const actions = document.createElement("div");
    actions.style.cssText = "display:flex; justify-content:flex-end; gap:8px; margin-top:6px;";
    const cancelBtn = document.createElement("button");
    cancelBtn.className = "btn";
    cancelBtn.textContent = "Cancelar";
    const saveBtn = document.createElement("button");
    saveBtn.className = "btn primary";
    saveBtn.textContent = "Guardar";
    actions.append(cancelBtn, saveBtn);
    form.appendChild(actions);

    const close = openModal(form, { title: existing ? "Editar regla" : "Nueva regla" });
    cancelBtn.addEventListener("click", close);

    saveBtn.addEventListener("click", async () => {
      const name = nameInput.value.trim();
      if (!name) {
        nameInput.focus();
        return;
      }
      const values = chipHandle.getValues();
      if (values.length === 0) {
        return;
      }
      const ruleKind =
        kind === "SameStem" ? { kind: "SameStem" as const, extensions: values } : { kind: "SuffixGroup" as const, strip_suffixes: values };
      await api.saveRelationRule({
        id: existing?.id ?? crypto.randomUUID(),
        name,
        kind: ruleKind,
        cascade_delete: cascadeDeleteCheck.checked,
        cascade_move: cascadeMoveCheck.checked,
        enabled: existing?.enabled ?? true,
      });
      invalidateRulesCache();
      close();
      render();
    });
  }

  function escapeHtml(s: string): string {
    const div = document.createElement("div");
    div.textContent = s;
    return div.innerHTML;
  }

  render();
  openModal(body, { title: "Reglas de relación entre archivos" });
}
