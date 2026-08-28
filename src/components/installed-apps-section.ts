// Sección "Apps y juegos instalados" — ya no es una pestaña aparte, es un
// bloque que file-grid.ts agrega ABAJO del contenido real de la carpeta de
// Descargas cuando el modo "vista simple" está activo (ver toggle en la
// barra de título). Los datos se resuelven una sola vez al arrancar la app
// (ver env.installedGroups en main.ts) — no vuelve a escanear Steam/Heroic/
// Flatpak en cada carpeta que se abre.
//
// Antes era puramente visual (doble clic navegaba a la carpeta, clic
// derecho mostraba el mismo menú que el espacio en blanco de la carpeta) —
// ahora doble clic LANZA de verdad (cada launcher tiene su propio
// mecanismo, ver launch_installed_item en el backend) y tiene su propio
// menú contextual.

import { icon } from "../lib/icons";
import { api } from "../lib/invoke";
import { navigateTo, touch } from "../lib/store";
import { setInstalledGroups } from "../lib/env";
import { preloadIcons, getCachedIconDataUrl } from "../lib/icon-data-cache";
import { showContextMenu } from "./context-menu";
import { confirmDialogWithCheckbox } from "./dialogs";
import type { AppGroup, InstalledItem } from "../lib/types";

const SOURCE_ICON: Record<string, Parameters<typeof icon>[0]> = {
  Steam: "gamepad2",
  "Heroic (Epic/GOG)": "gamepad2",
  Flatpak: "package2",
  AppImage: "box",
};

// "No volver a preguntar por esta sesión" — vive en memoria nada más (se
// resetea al reiniciar la app), justo lo que pide "esta sesión" y no algo
// permanente guardado en disco.
let skipDeleteConfirmThisSession = false;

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

  // Íconos reales de los juegos (Steam ya los deja en el tema de íconos del
  // sistema; Heroic/Legendary los tiene cacheados aparte) — se precargan acá
  // como data: URL (mismo mecanismo que el resto de la app, ver
  // icon-data-cache.ts) y se pintan si están, si no se queda con el glifo
  // genérico de siempre.
  const allIconPaths = groups.flatMap((g) => g.items.map((it) => it.icon_path));
  preloadIcons(allIconPaths).then(() => {
    for (const g of groups) {
      for (const it of g.items) {
        if (!it.icon_path) continue;
        const dataUrl = getCachedIconDataUrl(it.icon_path);
        if (!dataUrl) continue;
        const iconEl = section.querySelector<HTMLElement>(`[data-installed-path="${CSS.escape(it.path)}"] .item-icon`);
        if (iconEl) iconEl.innerHTML = `<img src="${dataUrl}" alt="" width="30" height="30" style="object-fit:contain;" />`;
      }
    }
  });

  // env.installedGroups se resuelve una vez al arrancar (ver main.ts) — al
// esconder/eliminar algo desde acá hay que volver a pedirle la lista al
// backend y avisarle al store para que la próxima vez que file-grid.ts
// redibuje la carpeta actual (touch()) ya vea la lista actualizada.
async function refreshInstalledGroups() {
  const view = await api.getSimpleView().catch(() => null);
  if (view) setInstalledGroups(view.installed);
  touch();
}

async function launch(item: InstalledItem, source: string) {
    try {
      await api.launchInstalledItem(source, item.path, item.app_id);
    } catch (e) {
      alert(`No se pudo abrir: ${e}`);
    }
  }

  async function removeItem(item: InstalledItem, source: string, onDone: () => void) {
    if (!skipDeleteConfirmThisSession) {
      const { confirmed, checked } = await confirmDialogWithCheckbox({
        title: "Eliminar",
        message:
          source === "Steam"
            ? `Se abre Steam para desinstalar "${item.name}" de verdad ahí (así no queda nada suelto en su base de datos).`
            : source === "Flatpak"
              ? `Se desinstala "${item.name}" (Flatpak) del sistema.`
              : `"${item.name}" se manda a la papelera — es la carpeta/archivo COMPLETO, aunque tenga partes en otros lados esto solo cubre lo que está ahí.`,
        checkboxLabel: "No volver a preguntar por esta sesión",
        confirmLabel: "Eliminar",
        danger: true,
      });
      if (checked) skipDeleteConfirmThisSession = true;
      if (!confirmed) return;
    }
    try {
      const result = await api.uninstallInstalledItem(source, item.path, item.app_id);
      alert(result);
      onDone();
    } catch (e) {
      alert(`No se pudo eliminar: ${e}`);
    }
  }

  async function hideItem(item: InstalledItem, onDone: () => void) {
    await api.setAppHidden(item.path, true).catch((e) => alert(String(e)));
    onDone();
  }

  function showItemMenu(x: number, y: number, item: InstalledItem, source: string, isFlatpak: boolean, onDone: () => void) {
    showContextMenu(x, y, [
      { type: "item", label: "Abrir", iconName: "externalLink", onClick: () => launch(item, source) },
      ...(isFlatpak
        ? []
        : [{ type: "item" as const, label: "Abrir ubicación", iconName: "folderOpen" as const, onClick: () => navigateTo(item.path) }]),
      { type: "sep" },
      { type: "item", label: "Ocultar de esta lista", iconName: "eyeOff", onClick: () => hideItem(item, onDone) },
      { type: "item", label: "Eliminar…", iconName: "trash2", danger: true, onClick: () => removeItem(item, source, onDone) },
    ]);
  }

  for (const group of groups) {
    const title = document.createElement("div");
    title.className = "app-group-title";
    title.innerHTML = `${icon(SOURCE_ICON[group.source] ?? "packageIcon", 15)}<span>${escapeHtml(group.source)} (${group.items.length})</span>`;
    section.appendChild(title);

    const grid = document.createElement("div");
    grid.className = "grid-view";
    for (const it of group.items) {
      const isFlatpak = it.path.startsWith("flatpak://");
      const item = document.createElement("div");
      item.className = "item";
      item.dataset.installedPath = it.path;
      item.innerHTML = `
        <span class="item-icon">${icon(SOURCE_ICON[group.source] ?? "packageIcon", 30)}</span>
        <span class="item-name">${escapeHtml(it.name)}</span>
      `;
      item.title = isFlatpak ? "App de Flatpak" : it.path;
      item.addEventListener("dblclick", () => launch(it, group.source));
      item.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        e.stopPropagation();
        showItemMenu(e.clientX, e.clientY, it, group.source, isFlatpak, refreshInstalledGroups);
      });
      grid.appendChild(item);
    }
    section.appendChild(grid);
  }

  return section;
}
