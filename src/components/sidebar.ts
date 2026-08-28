import { icon } from "../lib/icons";
import { api } from "../lib/invoke";
import { activeTab, navigateTo, subscribe, TRASH_VIEW_PATH } from "../lib/store";
import { env } from "../lib/env";
import { showContextMenu } from "./context-menu";
import { dragHasFiles, pathsFromDropEvent, endDrag } from "../lib/drag-state";
import { preloadIcons, getCachedIconDataUrl } from "../lib/icon-data-cache";
import type { Bookmark, DriveInfo } from "../lib/types";

// Nombres de ícono del tema (spec de íconos de Freedesktop, mismos que usa
// Dolphin/Nautilus para estas carpetas) — reemplazan a los glifos lucide
// coloreados a mano en el acceso rápido (reporte real: "no me gustan los
// íconos de las carpetas predeterminadas, quiero íconos reales con
// colores, no unos svgs coloreados").
const SPECIAL_THEME_ICON: Record<string, string> = {
  home: "user-home",
  download: "folder-download",
  documents: "folder-documents",
  pictures: "folder-pictures",
  music: "folder-music",
  videos: "folder-videos",
  desktop: "user-desktop",
  trash: "user-trash",
  bookmark: "folder",
  drive: "drive-harddisk",
};

export function createSidebar(): HTMLElement {
  const el = document.createElement("div");
  el.className = "sidebar";

  let bookmarks: Bookmark[] = [];
  let drives: DriveInfo[] = [];
  // path del ícono ya RESUELTO (no el nombre) para cada entrada especial,
  // así item() puede pintar la data: URL de una vez que loadData()
  // terminó — mismo patrón de precarga que file-grid.ts.
  const resolvedIconPaths = new Map<string, string>();

  async function resolveSpecialIcons() {
    const entries = Object.entries(SPECIAL_THEME_ICON);
    const resolved = await Promise.all(entries.map(([key, name]) => api.resolveIcon(name, 24).catch(() => null)));
    const paths: string[] = [];
    entries.forEach(([key], i) => {
      const p = resolved[i];
      if (p) {
        resolvedIconPaths.set(key, p);
        paths.push(p);
      }
    });
    await preloadIcons(paths);
  }

  async function loadData() {
    const [bm, dr] = await Promise.all([
      api.listBookmarks().catch(() => []),
      api.listDrives().catch(() => []),
      resolveSpecialIcons(),
    ]);
    bookmarks = bm;
    drives = dr;
    render();
  }

  /** Ícono real del tema si se pudo resolver, si no el glifo lucide de
   * siempre (nunca se rompe por esto, solo se ve menos lindo). */
  function specialIconMarkup(themeKey: string, fallback: Parameters<typeof icon>[0]): string {
    const path = resolvedIconPaths.get(themeKey);
    const dataUrl = path ? getCachedIconDataUrl(path) : null;
    if (dataUrl) return `<img src="${dataUrl}" alt="" width="16" height="16" style="object-fit:contain;flex-shrink:0;" />`;
    return icon(fallback, 16);
  }

  function item(
    label: string,
    iconName: Parameters<typeof icon>[0],
    path: string,
    opts: { removable?: string; themeKey?: string } = {}
  ) {
    const btn = document.createElement("button");
    const active = activeTab().path === path;
    btn.className = "sidebar-item" + (active ? " active" : "");
    btn.innerHTML = `${opts.themeKey ? specialIconMarkup(opts.themeKey, iconName) : icon(iconName, 16)}<span class="grow">${label}</span>`;
    btn.addEventListener("click", () => navigateTo(path));
    if (opts.removable) {
      const rm = document.createElement("span");
      rm.className = "icon-btn remove-bm";
      rm.style.width = "18px";
      rm.style.height = "18px";
      rm.innerHTML = icon("x", 12);
      rm.addEventListener("click", async (e) => {
        e.stopPropagation();
        await api.removeBookmark(opts.removable!);
        loadData();
      });
      btn.appendChild(rm);
    }

    // Soltar archivos arrastrados desde el explorador acá — a la papelera
    // los manda a la papelera de verdad, al resto los mueve (o copia con
    // Ctrl) a esa carpeta.
    btn.addEventListener("dragover", (e) => {
      if (!dragHasFiles(e)) return;
      e.preventDefault();
      e.dataTransfer!.dropEffect = path === TRASH_VIEW_PATH ? "move" : e.ctrlKey ? "copy" : "move";
      btn.classList.add("drop-target");
    });
    btn.addEventListener("dragleave", () => btn.classList.remove("drop-target"));
    btn.addEventListener("drop", async (e) => {
      e.preventDefault();
      btn.classList.remove("drop-target");
      const dragging = pathsFromDropEvent(e);
      endDrag();
      if (!dragging || dragging.includes(path)) return;
      try {
        if (path === TRASH_VIEW_PATH) {
          await api.deleteToTrash(dragging);
        } else if (e.ctrlKey) {
          await api.copyPaths(dragging, path);
        } else {
          await api.movePaths(dragging, path);
        }
      } catch (err) {
        alert(`No se pudo completar la operación: ${err}`);
      }
    });
    return btn;
  }

  function render() {
    el.innerHTML = "";

    const quick = document.createElement("div");
    quick.className = "sidebar-section";
    quick.appendChild(item("Inicio", "home", env.home, { themeKey: "home" }));
    if (env.userDirs?.download) quick.appendChild(item("Descargas", "folderDown", env.userDirs.download, { themeKey: "download" }));
    if (env.userDirs?.documents) quick.appendChild(item("Documentos", "fileText", env.userDirs.documents, { themeKey: "documents" }));
    if (env.userDirs?.pictures) quick.appendChild(item("Imágenes", "image", env.userDirs.pictures, { themeKey: "pictures" }));
    if (env.userDirs?.music) quick.appendChild(item("Música", "music", env.userDirs.music, { themeKey: "music" }));
    if (env.userDirs?.videos) quick.appendChild(item("Vídeos", "video", env.userDirs.videos, { themeKey: "videos" }));
    if (env.userDirs?.desktop) quick.appendChild(item("Escritorio", "monitor", env.userDirs.desktop, { themeKey: "desktop" }));
    quick.appendChild(item("Papelera", "trash2", TRASH_VIEW_PATH, { themeKey: "trash" }));
    el.appendChild(quick);

    const bmSection = document.createElement("div");
    bmSection.className = "sidebar-section";
    const bmTitle = document.createElement("div");
    bmTitle.className = "sidebar-title";
    bmTitle.textContent = "Marcadores";
    bmSection.appendChild(bmTitle);
    if (bookmarks.length === 0) {
      const empty = document.createElement("div");
      empty.className = "sidebar-title";
      empty.style.opacity = "0.6";
      empty.textContent = "Click derecho en una carpeta para agregar";
      bmSection.appendChild(empty);
    }
    for (const bm of bookmarks) {
      const el2 = item(bm.name, "pin", bm.path, { removable: bm.id, themeKey: "bookmark" });
      el2.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        showContextMenu(e.clientX, e.clientY, [
          {
            type: "item",
            label: "Quitar marcador",
            iconName: "x",
            danger: true,
            onClick: async () => {
              await api.removeBookmark(bm.id);
              loadData();
            },
          },
        ]);
      });
      bmSection.appendChild(el2);
    }
    el.appendChild(bmSection);

    if (drives.length > 0) {
      const driveSection = document.createElement("div");
      driveSection.className = "sidebar-section";
      const title = document.createElement("div");
      title.className = "sidebar-title";
      title.textContent = "Unidades";
      driveSection.appendChild(title);
      for (const d of drives) {
        driveSection.appendChild(item(d.label, "hardDrive", d.mount_point, { themeKey: "drive" }));
      }
      el.appendChild(driveSection);
    }
  }

  // Re-dibuja al navegar (para que el ítem activo se resalte) y cuando
  // cambia el estado global — antes esta barra solo se pintaba una vez.
  subscribe(render);
  loadData();
  return Object.assign(el, { refreshSidebar: loadData });
}
