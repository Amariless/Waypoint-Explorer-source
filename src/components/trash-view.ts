import { icon } from "../lib/icons";
import { api } from "../lib/invoke";
import { formatDate } from "../lib/format";
import { confirmDialog } from "./dialogs";
import type { TrashEntry } from "../lib/types";

export function createTrashView(onChanged: () => void): HTMLElement {
  const el = document.createElement("div");
  el.className = "simple-view";

  async function load() {
    el.innerHTML = `<div class="empty-state">Cargando papelera…</div>`;
    let items: TrashEntry[] = [];
    try {
      items = await api.listTrash();
    } catch (e) {
      el.innerHTML = `<div class="empty-state">No se pudo leer la papelera del sistema: ${e}</div>`;
      return;
    }
    if (items.length === 0) {
      el.innerHTML = `<div class="empty-state">${icon("trash2", 40)}<span>La papelera está vacía</span></div>`;
      return;
    }
    el.innerHTML = `<h2>Papelera (${items.length})</h2>`;
    const list = document.createElement("div");
    list.className = "list-view";
    for (const it of items) {
      const row = document.createElement("div");
      row.className = "list-row";
      row.style.gridTemplateColumns = "1fr 200px 140px";
      row.innerHTML = `
        <span class="name-cell">${icon("file", 16)}<span>${escapeHtml(it.name)}</span></span>
        <span class="dim" style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${escapeHtml(it.original_path)}</span>
        <span class="dim">${formatDate(it.deleted_at)}</span>
      `;
      const restoreBtn = document.createElement("button");
      restoreBtn.className = "icon-btn";
      restoreBtn.title = "Restaurar";
      restoreBtn.innerHTML = icon("rotateCcw", 15);
      restoreBtn.addEventListener("click", async () => {
        try {
          await api.restoreTrashItem(it.name, it.original_path);
          onChanged();
          load();
        } catch (e) {
          alert(`No se pudo restaurar: ${e}`);
        }
      });
      row.appendChild(restoreBtn);
      list.appendChild(row);
    }
    el.appendChild(list);

    const note = document.createElement("div");
    note.className = "dim";
    note.style.cssText = "padding:10px 4px;font-size:11px;";
    note.textContent = "Vaciar la papelera por completo se hace desde el explorador del sistema (Nautilus/Files) — acá solo se puede restaurar.";
    el.appendChild(note);
  }

  function escapeHtml(s: string): string {
    const div = document.createElement("div");
    div.textContent = s;
    return div.innerHTML;
  }

  load();
  return el;
}
