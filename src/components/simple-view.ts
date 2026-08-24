import { icon, iconForEntry } from "../lib/icons";
import { api } from "../lib/invoke";
import { formatBytes, formatRelative } from "../lib/format";
import { showPreview } from "./preview-modal";
import { navigateTo } from "../lib/store";

const SOURCE_ICON: Record<string, Parameters<typeof icon>[0]> = {
  Steam: "gamepad2",
  "Heroic (Epic/GOG)": "gamepad2",
  Flatpak: "package2",
  AppImage: "box",
};

export function createSimpleView(): HTMLElement {
  const el = document.createElement("div");
  el.className = "simple-view";
  el.innerHTML = `<div class="empty-state">Escaneando…</div>`;

  api
    .getSimpleView()
    .then((view) => {
      el.innerHTML = "";

      const dlSection = document.createElement("div");
      dlSection.className = "simple-section";
      dlSection.innerHTML = `<h2>${icon("download", 14)} Descargas${view.downloads_dir ? "" : " (no se encontró la carpeta)"}</h2>`;
      if (view.downloads.length === 0) {
        dlSection.innerHTML += `<div class="dim" style="padding:6px 4px">No hay nada nuevo por revisar.</div>`;
      } else {
        const grid = document.createElement("div");
        grid.className = "grid-view";
        for (const entry of view.downloads) {
          const item = document.createElement("div");
          item.className = "item";
          item.innerHTML = `
            <span class="item-icon ${entry.is_dir ? "is-dir" : ""}">${icon(iconForEntry(entry), 32)}</span>
            <span class="item-name">${escapeHtml(entry.name)}</span>
          `;
          item.title = `${formatBytes(entry.size)} · ${formatRelative(entry.modified)}`;
          item.addEventListener("dblclick", () => {
            if (entry.is_dir) navigateTo(entry.path);
            else if (["jpg", "jpeg", "png", "gif", "webp", "pdf", "mp3", "mp4", "txt"].includes(entry.extension ?? "")) showPreview(entry);
            else api.openPath(entry.path);
          });
          grid.appendChild(item);
        }
        dlSection.appendChild(grid);
      }
      el.appendChild(dlSection);

      if (view.installed.length > 0) {
        const appsSection = document.createElement("div");
        appsSection.className = "simple-section";
        appsSection.innerHTML = `<h2>Apps y juegos instalados</h2>`;
        for (const group of view.installed) {
          const title = document.createElement("div");
          title.className = "app-group-title";
          title.innerHTML = `${icon(SOURCE_ICON[group.source] ?? "packageIcon", 15)}<span>${escapeHtml(group.source)} (${group.items.length})</span>`;
          appsSection.appendChild(title);
          const grid = document.createElement("div");
          grid.className = "grid-view";
          for (const it of group.items) {
            const item = document.createElement("div");
            item.className = "item";
            item.innerHTML = `
              <span class="item-icon">${icon(SOURCE_ICON[group.source] ?? "packageIcon", 30)}</span>
              <span class="item-name">${escapeHtml(it.name)}</span>
            `;
            if (!it.path.startsWith("flatpak://")) {
              item.addEventListener("dblclick", () => navigateTo(it.path));
              item.title = it.path;
            } else {
              item.title = "App de Flatpak";
            }
            grid.appendChild(item);
          }
          appsSection.appendChild(grid);
        }
        el.appendChild(appsSection);
      } else {
        const empty = document.createElement("div");
        empty.className = "dim";
        empty.style.padding = "6px 4px";
        empty.textContent = "No se detectaron juegos/apps de Steam, Heroic, Flatpak o AppImage instalados.";
        el.appendChild(empty);
      }
    })
    .catch((e) => {
      el.innerHTML = `<div class="empty-state">No se pudo armar la vista simple: ${e}</div>`;
    });

  function escapeHtml(s: string): string {
    const div = document.createElement("div");
    div.textContent = s;
    return div.innerHTML;
  }

  return el;
}
