// Sección "Apps y juegos instalados" — ya no es una pestaña aparte, es un
// bloque que file-grid.ts agrega ABAJO del contenido real de la carpeta de
// Descargas cuando el modo "vista simple" está activo (ver toggle en la
// barra de título). Los datos se resuelven una sola vez al arrancar la app
// (ver env.installedGroups en main.ts) — no vuelve a escanear Steam/Heroic/
// Flatpak en cada carpeta que se abre.

import { icon } from "../lib/icons";
import { navigateTo } from "../lib/store";
import type { AppGroup } from "../lib/types";

const SOURCE_ICON: Record<string, Parameters<typeof icon>[0]> = {
  Steam: "gamepad2",
  "Heroic (Epic/GOG)": "gamepad2",
  Flatpak: "package2",
  AppImage: "box",
};

function escapeHtml(s: string): string {
  const div = document.createElement("div");
  div.textContent = s;
  return div.innerHTML;
}

export function renderInstalledAppsSection(groups: AppGroup[]): HTMLElement {
  const section = document.createElement("div");
  section.className = "simple-view simple-section installed-apps-section";

  if (groups.length === 0) {
    section.innerHTML = `<h2>${icon("layers", 14)} Apps y juegos instalados</h2>
      <div class="dim" style="padding:4px">No se detectaron juegos/apps de Steam, Heroic, Flatpak o AppImage.</div>`;
    return section;
  }

  const heading = document.createElement("h2");
  heading.innerHTML = `${icon("layers", 14)} Apps y juegos instalados`;
  section.appendChild(heading);

  for (const group of groups) {
    const title = document.createElement("div");
    title.className = "app-group-title";
    title.innerHTML = `${icon(SOURCE_ICON[group.source] ?? "packageIcon", 15)}<span>${escapeHtml(group.source)} (${group.items.length})</span>`;
    section.appendChild(title);

    const grid = document.createElement("div");
    grid.className = "grid-view";
    for (const it of group.items) {
      const item = document.createElement("div");
      item.className = "item";
      item.innerHTML = `
        <span class="item-icon">${icon(SOURCE_ICON[group.source] ?? "packageIcon", 30)}</span>
        <span class="item-name">${escapeHtml(it.name)}</span>
      `;
      const isFlatpak = it.path.startsWith("flatpak://");
      item.title = isFlatpak ? "App de Flatpak" : it.path;
      if (!isFlatpak) {
        item.addEventListener("dblclick", () => navigateTo(it.path));
      }
      grid.appendChild(item);
    }
    section.appendChild(grid);
  }

  return section;
}
