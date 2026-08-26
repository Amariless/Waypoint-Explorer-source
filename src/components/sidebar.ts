import { icon } from "../lib/icons";
import { api } from "../lib/invoke";
import { activeTab, navigateTo, subscribe, TRASH_VIEW_PATH } from "../lib/store";
import { env } from "../lib/env";
import { showContextMenu } from "./context-menu";
import { getDraggingPaths, endDrag } from "../lib/drag-state";
import type { Bookmark, DriveInfo } from "../lib/types";

export function createSidebar(): HTMLElement {
  const el = document.createElement("div");
  el.className = "sidebar";

  let bookmarks: Bookmark[] = [];
  let drives: DriveInfo[] = [];

  async function loadData() {
    [bookmarks, drives] = await Promise.all([
      api.listBookmarks().catch(() => []),
      api.listDrives().catch(() => []),
    ]);
    render();
  }

  function item(label: string, iconName: Parameters<typeof icon>[0], path: string, opts: { removable?: string } = {}) {
    const btn = document.createElement("button");
    const active = activeTab().path === path;
    btn.className = "sidebar-item" + (active ? " active" : "");
    btn.innerHTML = `${icon(iconName, 16)}<span class="grow">${label}</span>`;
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
      const dragging = getDraggingPaths();
      if (!dragging || dragging.includes(path)) return;
      e.preventDefault();
      e.dataTransfer!.dropEffect = path === TRASH_VIEW_PATH ? "move" : e.ctrlKey ? "copy" : "move";
      btn.classList.add("drop-target");
    });
    btn.addEventListener("dragleave", () => btn.classList.remove("drop-target"));
    btn.addEventListener("drop", async (e) => {
      e.preventDefault();
      btn.classList.remove("drop-target");
      const dragging = getDraggingPaths();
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
    quick.appendChild(item("Inicio", "home", env.home));
    if (env.userDirs?.download) quick.appendChild(item("Descargas", "folderDown", env.userDirs.download));
    if (env.userDirs?.documents) quick.appendChild(item("Documentos", "fileText", env.userDirs.documents));
    if (env.userDirs?.pictures) quick.appendChild(item("Imágenes", "image", env.userDirs.pictures));
    if (env.userDirs?.music) quick.appendChild(item("Música", "music", env.userDirs.music));
    if (env.userDirs?.videos) quick.appendChild(item("Vídeos", "video", env.userDirs.videos));
    if (env.userDirs?.desktop) quick.appendChild(item("Escritorio", "monitor", env.userDirs.desktop));
    quick.appendChild(item("Papelera", "trash2", TRASH_VIEW_PATH));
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
      const el2 = item(bm.name, "pin", bm.path, { removable: bm.id });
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
        driveSection.appendChild(item(d.label, "hardDrive", d.mount_point));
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
