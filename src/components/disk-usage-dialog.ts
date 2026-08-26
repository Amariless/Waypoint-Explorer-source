// Analizador de espacio en disco — treemap clickeable con drill-down. El
// layout es un split binario recursivo por tamaño acumulado (no es el
// algoritmo "squarified" de verdad, que es bastante más código) — con
// pocos ítems por carpeta (el caso común) se ve prácticamente igual de
// bien y es mucho más simple de mantener.

import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { icon } from "../lib/icons";
import { api } from "../lib/invoke";
import { formatBytes } from "../lib/format";
import { navigateTo } from "../lib/store";
import { openModal } from "./dialogs";
import type { SizeEntry } from "../lib/types";

const PALETTE = ["#3b6fe0", "#e0a83c", "#4caf7d", "#c1558b", "#5c6bc0", "#e0673c", "#3ca7c1", "#8a5ce0", "#c14a4a", "#4fae4f"];

function hashStr(s: string): number {
  let h = 0;
  for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) | 0;
  return Math.abs(h);
}

function colorFor(entry: SizeEntry): string {
  return PALETTE[hashStr(entry.name) % PALETTE.length];
}

interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
  entry: SizeEntry;
}

/** Layout en porcentaje (0-100) sobre un rectángulo x,y,w,h — split binario
 * por tamaño acumulado, alternando el eje más largo en cada nivel. */
function layoutTreemap(entries: SizeEntry[], x: number, y: number, w: number, h: number): Rect[] {
  if (entries.length === 0 || w <= 0 || h <= 0) return [];
  if (entries.length === 1) return [{ x, y, w, h, entry: entries[0] }];

  const weight = (e: SizeEntry) => Math.max(e.size, 1);
  const total = entries.reduce((s, e) => s + weight(e), 0);
  let acc = 0;
  let splitIdx = 1;
  for (let i = 0; i < entries.length; i++) {
    acc += weight(entries[i]);
    if (acc >= total / 2) {
      splitIdx = i + 1;
      break;
    }
  }
  splitIdx = Math.max(1, Math.min(entries.length - 1, splitIdx));
  const groupA = entries.slice(0, splitIdx);
  const groupB = entries.slice(splitIdx);
  const fracA = groupA.reduce((s, e) => s + weight(e), 0) / total;

  if (w >= h) {
    const wa = w * fracA;
    return [...layoutTreemap(groupA, x, y, wa, h), ...layoutTreemap(groupB, x + wa, y, w - wa, h)];
  }
  const ha = h * fracA;
  return [...layoutTreemap(groupA, x, y, w, ha), ...layoutTreemap(groupB, x, y + ha, w, h - ha)];
}

export async function showDiskUsageDialog(initialPath: string) {
  const body = document.createElement("div");
  body.style.width = "760px";
  body.style.maxWidth = "82vw";

  const topRow = document.createElement("div");
  topRow.style.cssText = "display:flex; align-items:center; gap:6px; margin-bottom:8px;";
  const upBtn = document.createElement("button");
  upBtn.className = "icon-btn";
  upBtn.title = "Subir un nivel";
  upBtn.innerHTML = icon("arrowUp", 16);
  const pathLabel = document.createElement("div");
  pathLabel.style.cssText = "flex:1; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; font-size:12px; color:var(--text-dim);";
  const changeFolderBtn = document.createElement("button");
  changeFolderBtn.className = "btn";
  changeFolderBtn.textContent = "Elegir carpeta…";
  const openInExplorerBtn = document.createElement("button");
  openInExplorerBtn.className = "btn primary";
  openInExplorerBtn.textContent = "Abrir en el explorador";
  topRow.append(upBtn, pathLabel, changeFolderBtn, openInExplorerBtn);
  body.appendChild(topRow);

  const totalLabel = document.createElement("div");
  totalLabel.className = "dim";
  totalLabel.style.cssText = "margin-bottom:8px; font-size:12px; min-height:16px;";
  body.appendChild(totalLabel);

  const treemapEl = document.createElement("div");
  treemapEl.style.cssText = "position:relative; width:100%; height:460px; background:var(--bg); border-radius:8px; overflow:hidden;";
  body.appendChild(treemapEl);

  let stack: string[] = [initialPath];

  function currentPath(): string {
    return stack[stack.length - 1];
  }

  function escapeHtml(s: string): string {
    const div = document.createElement("div");
    div.textContent = s;
    return div.innerHTML;
  }

  async function load() {
    pathLabel.textContent = currentPath();
    pathLabel.title = currentPath();
    upBtn.disabled = stack.length <= 1;
    treemapEl.innerHTML = `<div class="empty-state" style="height:100%">Calculando tamaños…</div>`;
    let entries: SizeEntry[];
    try {
      entries = await api.getDirSizes(currentPath());
    } catch (e) {
      treemapEl.innerHTML = `<div class="empty-state" style="height:100%">No se pudo leer: ${escapeHtml(String(e))}</div>`;
      return;
    }
    const total = entries.reduce((s, e) => s + e.size, 0);
    totalLabel.textContent = entries.length
      ? `${entries.length} ítem(s) — ${formatBytes(total)} en total`
      : "Carpeta vacía.";
    render(entries);
  }

  function render(entries: SizeEntry[]) {
    treemapEl.innerHTML = "";
    if (entries.length === 0) return;
    const rects = layoutTreemap(entries, 0, 0, 100, 100);
    for (const r of rects) {
      const div = document.createElement("div");
      div.className = "treemap-rect" + (r.entry.is_dir ? "" : " is-file");
      div.style.left = `${r.x}%`;
      div.style.top = `${r.y}%`;
      div.style.width = `${r.w}%`;
      div.style.height = `${r.h}%`;
      div.style.background = colorFor(r.entry);
      div.title = `${r.entry.name} — ${formatBytes(r.entry.size)}`;
      // Umbral a ojo: adentro de un rectángulo angosto el texto no entra,
      // mejor dejarlo vacío (el title ya cubre el hover) que verlo cortado.
      if (r.w > 7 && r.h > 6) {
        div.innerHTML = `<div class="treemap-label">${r.entry.is_dir ? icon("folder", 13) : ""}<b>${escapeHtml(r.entry.name)}</b><span>${formatBytes(r.entry.size)}</span></div>`;
      }
      if (r.entry.is_dir) {
        div.addEventListener("click", () => {
          stack.push(r.entry.path);
          load();
        });
      }
      treemapEl.appendChild(div);
    }
  }

  upBtn.addEventListener("click", () => {
    if (stack.length > 1) {
      stack.pop();
      load();
    }
  });
  changeFolderBtn.addEventListener("click", async () => {
    const chosen = await openDialog({ directory: true, multiple: false });
    if (!chosen || Array.isArray(chosen)) return;
    stack = [chosen];
    load();
  });
  openInExplorerBtn.addEventListener("click", () => {
    navigateTo(currentPath());
    closeModal();
  });

  const closeModal = openModal(body, { title: "Analizar espacio en disco" });
  load();
}
