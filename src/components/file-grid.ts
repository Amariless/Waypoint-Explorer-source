import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { convertFileSrc } from "@tauri-apps/api/core";
import { icon, iconForEntry, iconForExtension } from "../lib/icons";
import { api } from "../lib/invoke";
import { formatBytes, formatRelative, joinPath } from "../lib/format";
import { env } from "../lib/env";
import {
  activeTab,
  getState,
  navigateToTab,
  nudgeGridIconSizeOnTab,
  setClipboard,
  setSelectionOnTab,
  subscribe,
  TRASH_VIEW_PATH,
} from "../lib/store";
import type { Tab } from "../lib/store";
import type { EntryMeta, FileGroup, RelationRule } from "../lib/types";
import { computeGroups, loadRules } from "../lib/relations-store";
import { showContextMenu, type MenuEntry } from "./context-menu";
import { promptDialog, confirmDialog, textAreaDialog } from "./dialogs";
import { showPropertiesDialog } from "./properties-dialog";
import { showPreview, isPreviewable } from "./preview-modal";
import { showOpenWithMenu } from "./open-with";
import { createTrashView } from "./trash-view";
import { renderInstalledAppsSection } from "./installed-apps-section";
import { preloadIcons, getCachedIconDataUrl } from "../lib/icon-data-cache";
import { startFileDrag, getDraggingPaths, endDrag } from "../lib/drag-state";

export interface FileView {
  el: HTMLElement;
  refresh: () => void;
  search: (query: string | null, searchContent?: boolean) => void;
  pasteHere: () => void;
  renameSelected: () => void;
}

// Cuando "vista simple" está activo, estas extensiones (restos de
// descargas a medio bajar) se esconden en CUALQUIER carpeta — es la única
// parte del toggle que no depende de estar mirando Descargas.
const NOISE_EXTENSIONS = ["part", "crdownload", "download"];

// Carpetas de sistema en la raíz "/" que un usuario normal jamás
// necesitaría abrir a mano (son terreno de la distro, no de archivos
// propios) — solo se esconden con "vista simple" prendido y parado
// justo en "/", nunca en ningún otro lado.
const ROOT_SYSTEM_DIRS = new Set([
  "bin", "sbin", "lib", "lib32", "lib64", "libx32", "usr", "etc", "var",
  "proc", "sys", "dev", "run", "srv", "opt", "boot", "lost+found",
]);

// Formatos que se pueden mostrar tal cual como miniatura (el motor de
// renderizado del webview ya sabe decodificarlos) — más visual que el
// ícono genérico de "archivo de imagen" para todo. No es la spec de
// thumbnails de freedesktop (sin caché en disco, se recalcula cada vez que
// se lista la carpeta) — para carpetas con cientas de fotos eso sería el
// paso siguiente si hace falta, ver ROADMAP.md.
const THUMBNAIL_EXTENSIONS = ["jpg", "jpeg", "png", "gif", "webp", "bmp", "avif", "svg"];

// `getTab` es opcional a propósito: el panel principal no lo pasa (usa
// siempre la pestaña activa global, comportamiento de toda la vida). El
// panel secundario de pantalla dividida (ver main.ts) le pasa un getter
// fijo a su propia pestaña "suelta" — así los dos navegan de verdad por
// separado sin que este archivo tenga que saber que existe el split.
export function createFileView(onSidebarChange: () => void, getTab: () => Tab = activeTab): FileView {
  const el = document.createElement("div");
  el.className = "content";

  let entries: EntryMeta[] = [];
  let currentNote: string | null = null;
  let currentRules: RelationRule[] = [];
  let searchQuery: string | null = null;
  let searchContent = false;
  let lastClickedIndex = -1;
  let currentPath = "";
  let hoverTimer: number | undefined;
  let tooltipEl: HTMLElement | null = null;
  // Se incrementa en cada load(): si al volver de un await ya no es el más
  // reciente, la respuesta es vieja (el usuario navegó a otro lado
  // mientras tanto) y se descarta en vez de pisar lo que se ve ahora.
  let requestId = 0;

  async function load() {
    const myId = ++requestId;
    const path = getTab().path;
    currentPath = path;

    if (path === TRASH_VIEW_PATH) {
      el.innerHTML = "";
      el.appendChild(createTrashView(() => load()));
      return;
    }

    let fetched: EntryMeta[];
    try {
      fetched = searchQuery ? await api.searchDir(path, searchQuery, true, searchContent) : await api.listDir(path);
    } catch (e) {
      if (myId !== requestId) return;
      el.innerHTML = `<div class="empty-state"><span>No se pudo abrir esta carpeta</span><span class="dim">${e}</span></div>`;
      return;
    }
    if (myId !== requestId) return;
    entries = fetched;

    currentNote = searchQuery ? null : await api.getNote(path).catch(() => null);
    if (myId !== requestId) return;

    currentRules = searchQuery ? [] : await loadRules();
    if (myId !== requestId) return;

    // Precarga los íconos del tema del sistema (data: URL, ver
    // icon-data-cache.ts) ANTES del dibujado síncrono — así iconMarkup no
    // tiene que lidiar con "todavía no llegó".
    await preloadIcons(fetched.map((e) => e.icon_path));
    if (myId !== requestId) return;

    renderSync();
  }

  // Todo lo de acá para abajo es SÍNCRONO a propósito — nada de awaits.
  // Antes `render()` era async y se podía disparar de nuevo (por un simple
  // cambio de selección) mientras una llamada anterior seguía esperando una
  // respuesta del backend; como las dos limpiaban el contenedor pero cada
  // una agregaba SU PROPIO contenido al terminar, un par de clics rápidos
  // en el fondo de la carpeta dejaban ítems duplicados apilados uno tras
  // otro (bug real reportado: "clic en espacio vacío muestra copias de las
  // carpetas"). Separar la carga (async, una sola vez por carpeta) del
  // dibujado (sync, se puede llamar todas las veces que haga falta) elimina
  // la carrera de raíz.
  function renderSync() {
    el.innerHTML = "";
    const { showHidden, simpleMode } = getState();
    let visible = entries.filter((e) => showHidden || (!e.dotfile_hidden && !e.app_hidden));
    if (simpleMode) {
      visible = visible.filter((e) => !e.extension || !NOISE_EXTENSIONS.includes(e.extension.toLowerCase()));
      // Carpetas a las que este usuario ni siquiera tiene permiso de
      // entrar (/boot, /lost+found...) — un usuario normal nunca las
      // necesita y solo le devuelven un error al hacer doble clic.
      visible = visible.filter((e) => !e.is_dir || e.accessible);
      if (currentPath === "/") {
        visible = visible.filter((e) => !ROOT_SYSTEM_DIRS.has(e.name));
      }
    }

    if (!searchQuery && currentPath !== TRASH_VIEW_PATH && currentNote) {
      el.appendChild(buildNoteBanner(currentPath, currentNote));
    }

    if (visible.length === 0) {
      const empty = document.createElement("div");
      empty.className = "empty-state";
      empty.innerHTML = `${icon("folder", 40)}<span>${searchQuery ? "Sin resultados" : "Carpeta vacía"}</span>`;
      el.appendChild(empty);
    } else {
      const groups = searchQuery
        ? visible.map((e): FileGroup => ({ primary: e, secondary: [], ruleId: null, ruleCascadeDelete: false, ruleCascadeMove: false }))
        : computeGroups(visible, currentRules);

      const mode = getTab().viewMode;
      const container = document.createElement("div");
      container.className = mode === "grid" ? "grid-view" : "list-view";

      if (mode === "grid") {
        const colPx = getState().gridIconSize;
        container.style.gridTemplateColumns = `repeat(auto-fill, minmax(${colPx}px, 1fr))`;
      }
      if (mode === "list") {
        const header = document.createElement("div");
        header.className = "list-header";
        header.innerHTML = `<span>Nombre</span><span>Tamaño</span><span>Modificado</span><span></span>`;
        container.appendChild(header);
      }

      groups.forEach((group, idx) => {
        container.appendChild(mode === "grid" ? renderGridItem(group, idx) : renderListRow(group, idx));
      });
      el.appendChild(container);
    }

    // "Vista simple": no es una pestaña aparte, es este agregado que
    // aparece debajo de la carpeta de Descargas real cuando el toggle está
    // prendido — los datos ya están resueltos desde el arranque de la app
    // (env.installedGroups), no dispara ningún escaneo nuevo acá.
    if (simpleMode && !searchQuery && env.userDirs?.download && currentPath === env.userDirs.download) {
      el.appendChild(renderInstalledAppsSection(env.installedGroups));
    }
  }

  function buildNoteBanner(path: string, note: string): HTMLElement {
    const banner = document.createElement("div");
    banner.className = "folder-note-banner";
    banner.innerHTML = `${icon("info", 16)}<span>${escapeHtml(note)}</span>`;
    const editBtn = document.createElement("button");
    editBtn.className = "icon-btn edit-note-btn";
    editBtn.innerHTML = icon("pencil", 14);
    editBtn.addEventListener("click", () => editNote(path, note));
    banner.appendChild(editBtn);
    return banner;
  }

  function isCut(path: string): boolean {
    const clip = getState().clipboard;
    return !!clip && clip.mode === "cut" && clip.paths.includes(path);
  }

  function isSelected(path: string): boolean {
    return getTab().selection.includes(path);
  }

  function handleClick(e: MouseEvent, group: FileGroup, idx: number) {
    e.stopPropagation();
    const allPaths = visibleGroupPaths();
    let sel = [...getTab().selection];
    if (e.shiftKey && lastClickedIndex >= 0) {
      const [from, to] = [lastClickedIndex, idx].sort((a, b) => a - b);
      sel = allPaths.slice(from, to + 1);
    } else if (e.ctrlKey || e.metaKey) {
      if (sel.includes(group.primary.path)) sel = sel.filter((p) => p !== group.primary.path);
      else sel.push(group.primary.path);
      lastClickedIndex = idx;
    } else {
      sel = [group.primary.path];
      lastClickedIndex = idx;
    }
    setSelectionOnTab(getTab(), sel);
  }

  function visibleGroupPaths(): string[] {
    return Array.from(el.querySelectorAll<HTMLElement>("[data-path]")).map((n) => n.dataset.path!);
  }

  function attachHoverNote(node: HTMLElement, entry: EntryMeta) {
    if (!entry.note) return;
    node.addEventListener("mouseenter", (e) => {
      hoverTimer = window.setTimeout(() => showTooltip(entry.note!, e.clientX, e.clientY), 1000);
    });
    node.addEventListener("mousemove", (e) => {
      if (tooltipEl) positionTooltip(e.clientX, e.clientY);
    });
    node.addEventListener("mouseleave", hideTooltip);
  }

  function showTooltip(text: string, x: number, y: number) {
    hideTooltip();
    tooltipEl = document.createElement("div");
    tooltipEl.className = "note-tooltip";
    tooltipEl.textContent = text;
    document.body.appendChild(tooltipEl);
    positionTooltip(x, y);
  }
  function positionTooltip(x: number, y: number) {
    if (!tooltipEl) return;
    tooltipEl.style.left = `${x + 14}px`;
    tooltipEl.style.top = `${y + 14}px`;
  }
  function hideTooltip() {
    window.clearTimeout(hoverTimer);
    tooltipEl?.remove();
    tooltipEl = null;
  }

  /** Orden: ícono elegido a mano (carpeta o archivo) > miniatura real
   * (imágenes) > glifo genérico/especial. */
  function iconMarkup(entry: EntryMeta, size: number): string {
    if (entry.custom_icon) {
      return `<img src="${convertFileSrc(entry.custom_icon)}" alt="" width="${size}" height="${size}" />`;
    }
    if (!entry.is_dir && entry.extension && THUMBNAIL_EXTENSIONS.includes(entry.extension.toLowerCase())) {
      return `<img class="thumb" src="${convertFileSrc(entry.path)}" alt="" loading="lazy" />`;
    }
    // Ícono real del tema instalado (Breeze), resuelto en el backend por
    // mimetype/carpeta especial — reemplaza al glifo lucide genérico salvo
    // que la máquina no tenga ningún tema de íconos instalado. Servido
    // como data: URL (precargado en load()), no por convertFileSrc — ver
    // el comentario grande en icon_resolve.rs.
    if (entry.icon_path) {
      const dataUrl = getCachedIconDataUrl(entry.icon_path);
      if (dataUrl) {
        return `<img src="${dataUrl}" alt="" width="${size}" height="${size}" />`;
      }
    }
    return icon(iconForEntry(entry), size);
  }

  function renderGridItem(group: FileGroup, idx: number): HTMLElement {
    const { primary, secondary } = group;
    const node = document.createElement("div");
    node.className =
      "item" +
      (isSelected(primary.path) ? " selected" : "") +
      (primary.app_hidden ? " app-hidden" : "") +
      (isCut(primary.path) ? " cut" : "");
    node.dataset.path = primary.path;
    // Ctrl+Scroll (ver wheel listener más abajo) cambia gridIconSize —
    // el ícono escala proporcional a eso, no queda un tamaño fijo.
    const iconPx = Math.round(getState().gridIconSize * 0.4);
    node.style.setProperty("--icon-px", `${iconPx}px`);
    node.innerHTML = `
      ${primary.note ? `<span class="note-dot"></span>` : ""}
      ${secondary.length > 0 ? `<span class="ghost-badge">${icon("ghost", 10)}${secondary.length}</span>` : ""}
      <span class="item-icon ${primary.is_dir ? "is-dir" : ""}">${iconMarkup(primary, iconPx)}</span>
      <span class="item-name">${escapeHtml(primary.name)}</span>
    `;
    if (secondary.length > 0) {
      const chips = document.createElement("div");
      chips.className = "ghost-children";
      for (const s of secondary.slice(0, 3)) {
        const chip = document.createElement("span");
        chip.className = "ghost-chip";
        chip.textContent = s.extension ? `.${s.extension}` : s.name;
        chips.appendChild(chip);
      }
      node.appendChild(chips);
    }
    wireItem(node, group, idx);
    attachHoverNote(node, primary);
    return node;
  }

  function renderListRow(group: FileGroup, idx: number): HTMLElement {
    const { primary, secondary } = group;
    const node = document.createElement("div");
    node.className =
      "list-row" +
      (isSelected(primary.path) ? " selected" : "") +
      (primary.app_hidden ? " app-hidden" : "") +
      (isCut(primary.path) ? " cut" : "");
    node.dataset.path = primary.path;
    node.innerHTML = `
      <span class="name-cell">${iconMarkup(primary, 18)}<span>${escapeHtml(primary.name)}</span>${
        secondary.length > 0 ? `<span class="dim">+${secondary.length}</span>` : ""
      }${primary.note ? `<span class="note-dot" style="position:static"></span>` : ""}</span>
      <span class="dim">${primary.is_dir ? "—" : formatBytes(primary.size)}</span>
      <span class="dim">${formatRelative(primary.modified)}</span>
      <span></span>
    `;
    wireItem(node, group, idx);
    attachHoverNote(node, primary);
    return node;
  }

  function wireItem(node: HTMLElement, group: FileGroup, idx: number) {
    const { primary } = group;
    node.addEventListener("click", (e) => handleClick(e, group, idx));
    node.addEventListener("dblclick", (e) => {
      e.stopPropagation();
      openEntry(primary);
    });
    node.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      e.stopPropagation();
      if (!isSelected(primary.path)) setSelectionOnTab(getTab(), [primary.path]);
      showEntryMenu(e.clientX, e.clientY, group);
    });

    // --- Arrastrar para copiar/mover: agarra la selección actual (o este
    // ítem solo si no estaba seleccionado). Ctrl mientras se suelta = copiar
    // en vez de mover, igual que en cualquier explorador de escritorio. ---
    node.draggable = true;
    node.addEventListener("dragstart", (e) => {
      if (!isSelected(primary.path)) setSelectionOnTab(getTab(), [primary.path]);
      const paths = getTab().selection.length ? [...getTab().selection] : [primary.path];
      startFileDrag(paths);
      e.dataTransfer!.effectAllowed = "copyMove";
      e.dataTransfer!.setData("text/plain", paths.join("\n"));
    });
    node.addEventListener("dragend", () => endDrag());

    if (primary.is_dir) {
      node.addEventListener("dragover", (e) => {
        const dragging = getDraggingPaths();
        if (!dragging || dragging.includes(primary.path)) return;
        e.preventDefault();
        e.dataTransfer!.dropEffect = e.ctrlKey ? "copy" : "move";
        node.classList.add("drop-target");
      });
      node.addEventListener("dragleave", () => node.classList.remove("drop-target"));
      node.addEventListener("drop", async (e) => {
        e.preventDefault();
        node.classList.remove("drop-target");
        const dragging = getDraggingPaths();
        endDrag();
        if (!dragging || dragging.includes(primary.path)) return;
        try {
          if (e.ctrlKey) await api.copyPaths(dragging, primary.path);
          else await api.movePaths(dragging, primary.path);
          load();
        } catch (err) {
          alert(`No se pudo mover a "${primary.name}": ${err}`);
        }
      });
    }
  }

  async function openEntry(entry: EntryMeta) {
    if (entry.is_dir) {
      navigateToTab(getTab(), entry.path);
    } else {
      await api.openPath(entry.path).catch((e) => alert(`No se pudo abrir: ${e}`));
    }
  }

  // Compartido entre el menú contextual y F2: cambiar nombre y cambiar
  // extensión son la MISMA acción (la extensión es parte del nombre) — F2
  // dos veces (ver dialogs.ts) alterna entre seleccionar el nombre sin la
  // extensión o solo la extensión, sin dos entradas de menú separadas.
  async function renameEntry(entry: EntryMeta) {
    const name = await promptDialog({ title: "Cambiar nombre", label: "Nuevo nombre", initialValue: entry.name, selectStem: true });
    if (!name) return;
    try {
      await api.renamePath(entry.path, name);
      load();
    } catch (e) {
      alert(`No se pudo renombrar: ${e}`);
    }
  }

  async function editNote(path: string, current: string | null) {
    const text = await textAreaDialog({ title: "Nota", label: "Descripción", initialValue: current ?? "" });
    if (text === null) return;
    await api.setNote(path, text);
    load();
  }

  function collectForCascade(group: FileGroup, cascade: boolean): string[] {
    return cascade ? [group.primary.path, ...group.secondary.map((s) => s.path)] : [group.primary.path];
  }

  function showEntryMenu(x: number, y: number, group: FileGroup) {
    const sel = getTab().selection;
    if (sel.length > 1) {
      showMultiMenu(x, y, sel);
      return;
    }
    const { primary } = group;
    const menuEntries: MenuEntry[] = [];
    if (!primary.is_dir && isPreviewable(primary.extension)) {
      menuEntries.push({ type: "item", label: "Vista previa", iconName: "eye", onClick: () => showPreview(primary) });
    }
    menuEntries.push({
      type: "item",
      label: "Abrir",
      iconName: primary.is_dir ? "folderOpen" : "externalLink",
      onClick: () => openEntry(primary),
    });
    if (!primary.is_dir) {
      menuEntries.push({
        type: "item",
        label: "Abrir con…",
        iconName: "appWindow",
        onClick: () => showOpenWithMenu(x + 12, y + 12, primary),
      });
    }
    menuEntries.push({ type: "sep" });
    menuEntries.push({
      type: "item",
      label: "Cortar",
      iconName: "scissors",
      onClick: () => setClipboard({ mode: "cut", paths: collectForCascade(group, group.ruleCascadeMove) }),
    });
    menuEntries.push({
      type: "item",
      label: "Copiar",
      iconName: "copy",
      onClick: () => setClipboard({ mode: "copy", paths: collectForCascade(group, group.ruleCascadeMove) }),
    });
    menuEntries.push({ type: "sep" });
    menuEntries.push({
      type: "item",
      label: "Cambiar nombre (F2)",
      iconName: "pencil",
      onClick: () => renameEntry(primary),
    });
    menuEntries.push({
      type: "item",
      label: primary.note ? "Editar nota…" : "Agregar nota…",
      iconName: "tag",
      onClick: () => editNote(primary.path, primary.note),
    });
    menuEntries.push({
      type: "item",
      label: primary.app_hidden ? "Dejar de ocultar" : "Ocultar",
      iconName: primary.app_hidden ? "eye" : "eyeOff",
      onClick: async () => {
        await api.setAppHidden(primary.path, !primary.app_hidden);
        load();
      },
    });
    if (primary.is_dir) {
      menuEntries.push({
        type: "item",
        label: "Agregar a marcadores",
        iconName: "pin",
        onClick: async () => {
          const name = await promptDialog({ title: "Agregar marcador", label: "Nombre", initialValue: primary.name });
          if (!name) return;
          await api.addBookmark(name, primary.path);
          onSidebarChange();
        },
      });
      menuEntries.push({
        type: "item",
        label: "Cambiar ícono de la carpeta…",
        iconName: "image",
        onClick: async () => {
          const chosen = await openDialog({ multiple: false, filters: [{ name: "Íconos", extensions: ["png", "ico", "svg", "jpg", "jpeg"] }] });
          if (!chosen || Array.isArray(chosen)) return;
          try {
            await api.setFolderIcon(primary.path, chosen);
            load();
          } catch (e) {
            alert(`No se pudo cambiar el ícono (¿está 'gio' instalado?): ${e}`);
          }
        },
      });
      if (primary.custom_icon) {
        menuEntries.push({
          type: "item",
          label: "Quitar ícono personalizado",
          iconName: "xCircle",
          onClick: async () => {
            await api.clearFolderIcon(primary.path).catch((e) => alert(String(e)));
            load();
          },
        });
      }
      menuEntries.push({
        type: "item",
        label: "Abrir terminal acá",
        iconName: "squareTerminal",
        onClick: () => api.openTerminal(primary.path).catch((e) => alert(String(e))),
      });
    }
    // El ícono de archivos sueltos se cambia desde Propiedades, no acá
    // (a pedido: este menú ya tenía demasiadas entradas de "ícono").
    menuEntries.push({
      type: "item",
      label: "Crear acceso directo en el escritorio",
      iconName: "externalLink",
      onClick: async () => {
        const name = await promptDialog({ title: "Crear acceso directo", label: "Nombre", initialValue: primary.name });
        if (!name) return;
        try {
          await api.createShortcut(primary.path, name, joinPath(env.home, "Escritorio"));
        } catch (e) {
          alert(`No se pudo crear el acceso directo: ${e}`);
        }
      },
    });
    menuEntries.push({ type: "sep" });
    menuEntries.push({
      type: "item",
      label: "Propiedades",
      iconName: "info",
      onClick: () => showPropertiesDialog(primary, load),
    });
    menuEntries.push({ type: "sep" });
    menuEntries.push({
      type: "item",
      label: "Eliminar",
      iconName: "trash2",
      danger: true,
      onClick: async () => {
        const cascade = group.secondary.length > 0 && group.ruleCascadeDelete;
        const paths = collectForCascade(group, cascade);
        const ok = await confirmDialog({
          title: "Eliminar",
          message: cascade
            ? `"${primary.name}" y ${group.secondary.length} archivo(s) relacionado(s) van a la papelera. ¿Continuar?`
            : `"${primary.name}" va a la papelera. ¿Continuar?`,
          confirmLabel: "Eliminar",
          danger: true,
        });
        if (!ok) return;
        try {
          await api.deleteToTrash(paths);
          load();
        } catch (e) {
          alert(`No se pudo eliminar: ${e}`);
        }
      },
    });
    showContextMenu(x, y, menuEntries);
  }

  function showMultiMenu(x: number, y: number, paths: string[]) {
    const menuEntries: MenuEntry[] = [
      { type: "item", label: `Copiar (${paths.length})`, iconName: "copy", onClick: () => setClipboard({ mode: "copy", paths }) },
      { type: "item", label: `Cortar (${paths.length})`, iconName: "scissors", onClick: () => setClipboard({ mode: "cut", paths }) },
      { type: "sep" },
      {
        type: "item",
        label: `Eliminar (${paths.length})`,
        iconName: "trash2",
        danger: true,
        onClick: async () => {
          const ok = await confirmDialog({ title: "Eliminar", message: `${paths.length} ítems van a la papelera. ¿Continuar?`, confirmLabel: "Eliminar", danger: true });
          if (!ok) return;
          await api.deleteToTrash(paths).catch((e) => alert(`No se pudo eliminar: ${e}`));
          load();
        },
      },
    ];
    showContextMenu(x, y, menuEntries);
  }

  function templatesDir(): string {
    return env.userDirs?.templates ?? joinPath(env.home, "Plantillas");
  }

  async function createFromTemplate(template: EntryMeta) {
    const name = await promptDialog({ title: `Nuevo: ${template.name}`, label: "Nombre del archivo", initialValue: template.name, selectStem: true });
    if (!name) return;
    try {
      await api.newFromTemplate(template.path, currentPath, name);
      load();
    } catch (e) {
      alert(`No se pudo crear el archivo: ${e}`);
    }
  }

  async function addTemplate() {
    const chosen = await openDialog({ multiple: false });
    if (!chosen || Array.isArray(chosen)) return;
    const suggested = chosen.split("/").pop() ?? chosen;
    const name = await promptDialog({
      title: "Agregar plantilla",
      label: "Nombre con el que va a aparecer en \"Nuevo\"",
      initialValue: suggested,
    });
    if (!name) return;
    try {
      await api.addTemplate(chosen, name);
    } catch (e) {
      alert(`No se pudo agregar la plantilla: ${e}`);
    }
  }

  // No hay carpeta "Nueva carpeta"/"Nuevo archivo" fija en la barra de
  // herramientas a propósito — vive acá, junto con las plantillas, que es
  // donde un explorador de archivos de verdad la pone. Las plantillas son
  // la convención real de Nautilus/freedesktop: cualquier archivo que el
  // usuario tenga en ~/Plantillas aparece como opción de "Nuevo: <nombre>"
  // — así "un .blend vacío" es simplemente un .blend vacío GUARDADO DE
  // VERDAD desde Blender una vez y agregado acá, no un archivo de 0 bytes
  // inventado por esta app (que Blender no podría abrir).
  async function showEmptyAreaMenu(x: number, y: number) {
    let templates: EntryMeta[] = [];
    try {
      templates = (await api.listDir(templatesDir())).filter((t) => !t.is_dir);
    } catch {
      templates = [];
    }

    const clip = getState().clipboard;
    const menuEntries: MenuEntry[] = [];
    if (clip) {
      menuEntries.push({ type: "item", label: `Pegar (${clip.paths.length})`, iconName: "clipboardPaste", onClick: () => pasteHere() });
      menuEntries.push({ type: "sep" });
    }
    menuEntries.push({
      type: "item",
      label: "Nueva carpeta",
      iconName: "folderPlus",
      onClick: async () => {
        const name = await promptDialog({ title: "Nueva carpeta", label: "Nombre", initialValue: "Nueva carpeta" });
        if (!name) return;
        await api.createDir(currentPath, name).catch((e) => alert(String(e)));
        load();
      },
    });
    menuEntries.push({
      type: "item",
      label: "Nuevo archivo en blanco",
      iconName: "filePlus",
      onClick: async () => {
        const name = await promptDialog({ title: "Nuevo archivo", label: "Nombre", initialValue: "nuevo.txt" });
        if (!name) return;
        await api.createFile(currentPath, name).catch((e) => alert(String(e)));
        load();
      },
    });
    if (templates.length > 0) {
      menuEntries.push({ type: "sep" });
      for (const t of templates) {
        menuEntries.push({
          type: "item",
          label: `Nuevo: ${t.name}`,
          iconName: iconForExtension(t.extension),
          onClick: () => createFromTemplate(t),
        });
      }
    }
    menuEntries.push({ type: "sep" });
    menuEntries.push({ type: "item", label: "Agregar plantilla personalizada…", iconName: "plus", onClick: () => addTemplate() });
    menuEntries.push({ type: "sep" });
    menuEntries.push({
      type: "item",
      label: "Abrir terminal acá",
      iconName: "squareTerminal",
      onClick: () => api.openTerminal(currentPath).catch((e) => alert(String(e))),
    });
    menuEntries.push({ type: "item", label: "Actualizar", iconName: "refreshCw", onClick: () => load() });
    showContextMenu(x, y, menuEntries);
  }

  async function pasteHere() {
    const clip = getState().clipboard;
    if (!clip || currentPath === TRASH_VIEW_PATH) return;
    try {
      if (clip.mode === "copy") {
        await api.copyPaths(clip.paths, currentPath);
      } else {
        await api.movePaths(clip.paths, currentPath);
        setClipboard(null);
      }
      load();
    } catch (e) {
      alert(`No se pudo pegar: ${e}`);
    }
  }

  // Se atan UNA sola vez (no en cada render): antes vivían adentro de
  // render() y se re-agregaban en cada llamada sin sacar las anteriores,
  // acumulando decenas de listeners duplicados con el uso normal — la otra
  // mitad del bug de "clic en espacio vacío" de arriba. `closest` filtra
  // los clics que ya maneja un ítem puntual (que corta la propagación
  // solo, esto es una red de seguridad).
  el.addEventListener("contextmenu", (e) => {
    if ((e.target as HTMLElement).closest("[data-path]")) return;
    e.preventDefault();
    showEmptyAreaMenu(e.clientX, e.clientY);
  });
  el.addEventListener("mousedown", (e) => {
    if ((e.target as HTMLElement).closest("[data-path]")) return;
    setSelectionOnTab(getTab(), []);
  });

  // Ctrl+Scroll: agranda/achica los íconos (como cualquier explorador de
  // verdad). `passive:false` es necesario para poder cancelar el zoom
  // nativo de la página que WebKitGTK dispara solo con Ctrl+rueda.
  el.addEventListener(
    "wheel",
    (e) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      nudgeGridIconSizeOnTab(getTab(), e.deltaY < 0 ? 12 : -12);
    },
    { passive: false }
  );

  subscribe(() => {
    if (getTab().path !== currentPath) {
      // Cambió de carpeta o de pestaña activa: recarga completa (limpia
      // la búsqueda anterior, que era relativa a la carpeta vieja).
      searchQuery = null;
      load();
    } else {
      // Misma carpeta: solo cambió selección/showHidden/simpleMode/vista/
      // portapapeles — no hace falta volver a pedirle nada al backend.
      renderSync();
    }
  });

  function escapeHtml(s: string): string {
    const div = document.createElement("div");
    div.textContent = s;
    return div.innerHTML;
  }

  return {
    el,
    refresh: load,
    search: (q, content = false) => {
      searchQuery = q;
      searchContent = content;
      load();
    },
    pasteHere,
    renameSelected: () => {
      const sel = getTab().selection;
      if (sel.length !== 1) return;
      const entry = entries.find((e) => e.path === sel[0]);
      if (entry) renameEntry(entry);
    },
  };
}
