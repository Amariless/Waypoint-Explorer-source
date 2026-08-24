// Buscador de duplicados — ver src-tauri/src/duplicates.rs para el
// algoritmo (agrupa por tamaño primero, hashea sha256 en streaming solo lo
// que comparte tamaño con algo más).

import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { api } from "../lib/invoke";
import { formatBytes } from "../lib/format";
import { activeTab } from "../lib/store";
import { openModal, confirmDialog } from "./dialogs";
import type { DuplicateGroup } from "../lib/types";

export async function showDuplicatesDialog() {
  const body = document.createElement("div");
  body.style.minWidth = "540px";

  const desc = document.createElement("p");
  desc.className = "dim";
  desc.style.marginTop = "0";
  desc.textContent = "Busca archivos idénticos (mismo contenido, no solo mismo nombre) dentro de la carpeta elegida, recursivo.";
  body.appendChild(desc);

  const folderRow = document.createElement("div");
  folderRow.style.cssText = "display:flex; gap:6px; margin-bottom:12px;";
  const folderText = document.createElement("input");
  folderText.readOnly = true;
  folderText.style.flex = "1";
  let root = activeTab().path;
  folderText.value = root;
  const chooseBtn = document.createElement("button");
  chooseBtn.className = "btn";
  chooseBtn.textContent = "Elegir carpeta…";
  const searchBtn = document.createElement("button");
  searchBtn.className = "btn primary";
  searchBtn.textContent = "Buscar";
  folderRow.append(folderText, chooseBtn, searchBtn);
  body.appendChild(folderRow);

  const resultsEl = document.createElement("div");
  body.appendChild(resultsEl);

  chooseBtn.addEventListener("click", async () => {
    const chosen = await openDialog({ directory: true, multiple: false });
    if (!chosen || Array.isArray(chosen)) return;
    root = chosen;
    folderText.value = chosen;
  });

  function escapeHtml(s: string): string {
    const div = document.createElement("div");
    div.textContent = s;
    return div.innerHTML;
  }

  async function runSearch() {
    resultsEl.innerHTML = `<div class="dim">Buscando… puede tardar según cuántos archivos haya adentro.</div>`;
    searchBtn.disabled = true;
    try {
      const groups = await api.findDuplicates(root);
      renderResults(groups);
    } catch (e) {
      resultsEl.innerHTML = `<div class="dim">Error: ${escapeHtml(String(e))}</div>`;
    } finally {
      searchBtn.disabled = false;
    }
  }
  searchBtn.addEventListener("click", runSearch);

  function renderResults(groups: DuplicateGroup[]) {
    resultsEl.innerHTML = "";
    if (groups.length === 0) {
      resultsEl.innerHTML = `<div class="dim">No se encontraron duplicados.</div>`;
      return;
    }

    const totalWaste = groups.reduce((sum, g) => sum + g.size * (g.paths.length - 1), 0);
    const summary = document.createElement("div");
    summary.style.marginBottom = "10px";
    summary.innerHTML = `<b>${groups.length}</b> grupo(s) duplicados — hasta <b>${formatBytes(totalWaste)}</b> recuperables.`;
    resultsEl.appendChild(summary);

    const checkboxes: HTMLInputElement[] = [];
    const list = document.createElement("div");
    list.style.cssText = "max-height: 42vh; overflow-y: auto;";

    for (const group of groups) {
      const groupEl = document.createElement("div");
      groupEl.className = "rule-row";
      groupEl.style.cssText = "flex-direction: column; align-items: stretch;";
      const header = document.createElement("div");
      header.style.cssText = "font-weight: 600; margin-bottom: 4px;";
      header.textContent = `${formatBytes(group.size)} × ${group.paths.length} copias`;
      groupEl.appendChild(header);

      group.paths.forEach((p, idx) => {
        const row = document.createElement("label");
        row.style.cssText = "display:flex; align-items:center; gap:6px; font-size:12px; padding:2px 0; cursor:pointer;";
        const cb = document.createElement("input");
        cb.type = "checkbox";
        cb.checked = idx > 0; // deja la primera copia de cada grupo sin marcar
        cb.dataset.path = p;
        checkboxes.push(cb);
        const span = document.createElement("span");
        span.style.cssText = "overflow:hidden; text-overflow:ellipsis; white-space:nowrap;";
        span.textContent = p;
        span.title = p;
        row.append(cb, span);
        groupEl.appendChild(row);
      });
      list.appendChild(groupEl);
    }
    resultsEl.appendChild(list);

    const deleteBtn = document.createElement("button");
    deleteBtn.className = "btn danger";
    deleteBtn.style.marginTop = "10px";
    function updateDeleteLabel() {
      const checked = checkboxes.filter((c) => c.checked).length;
      deleteBtn.textContent = `Eliminar seleccionados (${checked})`;
      deleteBtn.disabled = checked === 0;
    }
    checkboxes.forEach((c) => c.addEventListener("change", updateDeleteLabel));
    updateDeleteLabel();

    deleteBtn.addEventListener("click", async () => {
      const paths = checkboxes.filter((c) => c.checked).map((c) => c.dataset.path!);
      const ok = await confirmDialog({
        title: "Eliminar duplicados",
        message: `${paths.length} archivo(s) van a la papelera. ¿Continuar?`,
        confirmLabel: "Eliminar",
        danger: true,
      });
      if (!ok) return;
      try {
        await api.deleteToTrash(paths);
        runSearch();
      } catch (e) {
        alert(String(e));
      }
    });
    resultsEl.appendChild(deleteBtn);
  }

  openModal(body, { title: "Buscar archivos duplicados" });
}
