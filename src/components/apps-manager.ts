import { icon } from "../lib/icons";
import { api } from "../lib/invoke";
import { openModal, promptDialog } from "./dialogs";
import type { AppEntry } from "../lib/types";

export async function showAppsManager() {
  const body = document.createElement("div");
  body.style.minWidth = "460px";

  const desc = document.createElement("p");
  desc.className = "dim";
  desc.style.marginTop = "0";
  desc.textContent =
    "Renombrá las apps instaladas para diferenciar rápido las que son tiendas, actualizadores, launchers, etc. El cambio es local (no toca el paquete original) y se puede deshacer.";
  body.appendChild(desc);

  const searchInput = document.createElement("input");
  searchInput.placeholder = "Filtrar…";
  searchInput.style.width = "100%";
  searchInput.style.marginBottom = "8px";
  body.appendChild(searchInput);

  const list = document.createElement("div");
  body.appendChild(list);

  let apps: AppEntry[] = [];

  async function load() {
    apps = await api.listApps();
    render();
  }

  function render() {
    list.innerHTML = "";
    const q = searchInput.value.trim().toLowerCase();
    for (const app of apps) {
      if (q && !app.name.toLowerCase().includes(q) && !app.original_name.toLowerCase().includes(q)) continue;
      const row = document.createElement("div");
      row.className = "app-row";
      row.innerHTML = `
        <div class="app-name">
          <div>${escapeHtml(app.name)}</div>
          ${app.is_user_override ? `<div class="app-original">originalmente "${escapeHtml(app.original_name)}"</div>` : ""}
        </div>
      `;
      const renameBtn = document.createElement("button");
      renameBtn.className = "icon-btn";
      renameBtn.title = "Renombrar";
      renameBtn.innerHTML = icon("pencil", 14);
      renameBtn.addEventListener("click", async () => {
        const newName = await promptDialog({ title: "Renombrar app", label: "Nuevo nombre", initialValue: app.name });
        if (!newName) return;
        await api.renameApp(app.id, newName);
        load();
      });
      row.appendChild(renameBtn);
      if (app.is_user_override) {
        const resetBtn = document.createElement("button");
        resetBtn.className = "icon-btn";
        resetBtn.title = "Restaurar nombre original";
        resetBtn.innerHTML = icon("rotateCcw", 14);
        resetBtn.addEventListener("click", async () => {
          await api.resetAppName(app.id);
          load();
        });
        row.appendChild(resetBtn);
      }
      list.appendChild(row);
    }
    if (list.children.length === 0) {
      list.innerHTML = `<div class="dim" style="padding:10px">Sin resultados.</div>`;
    }
  }

  searchInput.addEventListener("input", render);

  function escapeHtml(s: string): string {
    const div = document.createElement("div");
    div.textContent = s;
    return div.innerHTML;
  }

  load();
  openModal(body, { title: "Aplicaciones instaladas" });
}
