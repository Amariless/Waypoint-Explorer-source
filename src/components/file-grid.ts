import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { icon } from "../lib/icons";
import { iconForEntry } from "../lib/icons";
import { api } from "../lib/invoke";
import { formatBytes, formatRelative, joinPath } from "../lib/format";
import { env } from "../lib/env";
import {
  activeTab,
  getState,
  navigateTo,
  setClipboard,
  setSelection,
  subscribe,
  SIMPLE_VIEW_PATH,
  TRASH_VIEW_PATH,
} from "../lib/store";
import type { EntryMeta, FileGroup } from "../lib/types";
import { computeGroups, loadRules } from "../lib/relations-store";
import { showContextMenu, type MenuEntry } from "./context-menu";
import { promptDialog, confirmDialog, textAreaDialog } from "./dialogs";
import { showPropertiesDialog } from "./properties-dialog";
import { showPreview } from "./preview-modal";
import { createTrashView } from "./trash-view";
import { createSimpleView } from "./simple-view";

export interface FileView {
  el: HTMLElement;
  refresh: () => void;
  search: (query: string | null) => void;
  pasteHere: () => void;
}

export function createFileView(onSidebarChange: () => void): FileView {
  const el = document.createElement("div");
  el.className = "content";

  let entries: EntryMeta[] = [];
  let searchQuery: string | null = null;
  let lastClickedIndex = -1;
  let currentPath = "";
  let hoverTimer: number | undefined;
  let tooltipEl: HTMLElement | null = null;

  async function load() {
    const path = activeTab().path;
    currentPath = path;

    if (path === SIMPLE_VIEW_PATH) {
      el.innerHTML = "";
      el.appendChild(createSimpleView());
      return;
    }
    if (path === TRASH_VIEW_PATH) {
      el.innerHTML = "";
      el.appendChild(createTrashView(() => load()));
      return;
    }

    try {
      entries = searchQuery
        ? await api.searchDir(path, searchQuery, true)
        : await api.listDir(path);
    } catch (e) {
      el.innerHTML = `<div class="empty-state"><span>No se pudo abrir esta carpeta</span><span class="dim">${e}</span></div>`;
      return;
    }
    render();
  }

  async function render() {
    el.innerHTML = "";
    const showHidden = getState().showHidden;
    const visible = entries.filter((e) => showHidden || (!e.dotfile_hidden && !e.app_hidden));

    if (!searchQuery && currentPath !== SIMPLE_VIEW_PATH && currentPath !== TRASH_VIEW_PATH) {
      const note = await api.getNote(currentPath).catch(() => null);
      if (note) {
        const banner = document.createElement("div");
        banner.className = "folder-note-banner";
        banner.innerHTML = `${icon("info", 16)}<span>${escapeHtml(note)}</span>`;
        const editBtn = document.createElement("button");
        editBtn.className = "icon-btn edit-note-btn";
        editBtn.innerHTML = icon("pencil", 14);
        editBtn.addEventListener("click", () => editNote(currentPath, note));
        banner.appendChild(editBtn);
        el.appendChild(banner);
      }
    }

    if (visible.length === 0) {
      const empty = document.createElement("div");
      empty.className = "empty-state";
      empty.innerHTML = `${icon("folder", 40)}<span>${searchQuery ? "Sin resultados" : "Carpeta vacía"}</span>`;
      el.appendChild(empty);
      return;
    }

    const rules = searchQuery ? [] : await loadRules();
    const groups = searchQuery
      ? visible.map((e) => ({ primary: e, secondary: [], ruleId: null, ruleCascadeDelete: false, ruleCascadeMove: false } as FileGroup))
      : computeGroups(visible, rules);

    const mode = activeTab().viewMode;
    const container = document.createElement("div");
    container.className = mode === "grid" ? "grid-view" : "list-view";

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

    el.addEventListener("contextmenu", (e) => {
      if (e.target !== el && e.target !== container) return;
      e.preventDefault();
      showEmptyAreaMenu(e.clientX, e.clientY);
    });
    el.addEventListener("mousedown", (e) => {
      if (e.target === el || e.target === container) {
        setSelection([]);
      }
    });
  }

  function isSelected(path: string): boolean {
    return activeTab().selection.includes(path);
  }

  function handleClick(e: MouseEvent, group: FileGroup, idx: number) {
    e.stopPropagation();
    const allPaths = visibleGroupPaths();
    let sel = [...activeTab().selection];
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
    setSelection(sel);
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

  function renderGridItem(group: FileGroup, idx: number): HTMLElement {
    const { primary, secondary } = group;
    const node = document.createElement("div");
    node.className = "item" + (isSelected(primary.path) ? " selected" : "") + (primary.app_hidden ? " app-hidden" : "");
    node.dataset.path = primary.path;
    const iconName = iconForEntry(primary);
    node.innerHTML = `
      ${primary.note ? `<span class="note-dot"></span>` : ""}
      ${secondary.length > 0 ? `<span class="ghost-badge">${icon("ghost", 10)}${secondary.length}</span>` : ""}
      <span class="item-icon ${primary.is_dir ? "is-dir" : ""}">${icon(iconName, 32)}</span>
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
    node.className = "list-row" + (isSelected(primary.path) ? " selected" : "") + (primary.app_hidden ? " app-hidden" : "");
    node.dataset.path = primary.path;
    const iconName = iconForEntry(primary);
    node.innerHTML = `
      <span class="name-cell">${icon(iconName, 18)}<span>${escapeHtml(primary.name)}</span>${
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
      if (!isSelected(primary.path)) setSelection([primary.path]);
      showEntryMenu(e.clientX, e.clientY, group);
    });
  }

  async function openEntry(entry: EntryMeta) {
    if (entry.is_dir) {
      navigateTo(entry.path);
    } else {
      await api.openPath(entry.path).catch((e) => alert(`No se pudo abrir: ${e}`));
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
    const sel = activeTab().selection;
    if (sel.length > 1) {
      showMultiMenu(x, y, sel);
      return;
    }
    const { primary } = group;
    const entries: MenuEntry[] = [];
    if (!primary.is_dir) {
      entries.push({ type: "item", label: "Vista previa", iconName: "eye", onClick: () => showPreview(primary) });
    }
    entries.push({
      type: "item",
      label: primary.is_dir ? "Abrir" : "Abrir con la app predeterminada",
      iconName: primary.is_dir ? "folderOpen" : "externalLink",
      onClick: () => openEntry(primary),
    });
    entries.push({ type: "sep" });
    entries.push({
      type: "item",
      label: "Cortar",
      iconName: "scissors",
      onClick: () => setClipboard({ mode: "cut", paths: collectForCascade(group, group.ruleCascadeMove) }),
    });
    entries.push({
      type: "item",
      label: "Copiar",
      iconName: "copy",
      onClick: () => setClipboard({ mode: "copy", paths: collectForCascade(group, group.ruleCascadeMove) }),
    });
    entries.push({ type: "sep" });
    entries.push({
      type: "item",
      label: "Cambiar nombre",
      iconName: "pencil",
      onClick: async () => {
        const name = await promptDialog({ title: "Cambiar nombre", label: "Nuevo nombre", initialValue: primary.name, selectStem: true });
        if (!name) return;
        try {
          await api.renamePath(primary.path, name);
          load();
        } catch (e) {
          alert(`No se pudo renombrar: ${e}`);
        }
      },
    });
    if (!primary.is_dir) {
      entries.push({
        type: "item",
        label: "Cambiar extensión",
        iconName: "type",
        onClick: async () => {
          const ext = await promptDialog({ title: "Cambiar extensión", label: "Nueva extensión (sin el punto)", initialValue: primary.extension ?? "" });
          if (ext === null) return;
          try {
            await api.changeExtension(primary.path, ext);
            load();
          } catch (e) {
            alert(`No se pudo cambiar la extensión: ${e}`);
          }
        },
      });
    }
    entries.push({
      type: "item",
      label: primary.note ? "Editar nota…" : "Agregar nota…",
      iconName: "tag",
      onClick: () => editNote(primary.path, primary.note),
    });
    entries.push({
      type: "item",
      label: primary.app_hidden ? "Dejar de ocultar" : "Ocultar",
      iconName: primary.app_hidden ? "eye" : "eyeOff",
      onClick: async () => {
        await api.setAppHidden(primary.path, !primary.app_hidden);
        load();
      },
    });
    if (primary.is_dir) {
      entries.push({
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
      entries.push({
        type: "item",
        label: "Cambiar ícono de la carpeta…",
        iconName: "image",
        onClick: async () => {
          const chosen = await openDialog({ multiple: false, filters: [{ name: "Íconos", extensions: ["png", "ico", "svg", "jpg", "jpeg"] }] });
          if (!chosen || Array.isArray(chosen)) return;
          try {
            await api.setFolderIcon(primary.path, chosen);
          } catch (e) {
            alert(`No se pudo cambiar el ícono (¿está 'gio' instalado?): ${e}`);
          }
        },
      });
    }
    entries.push({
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
    entries.push({ type: "sep" });
    entries.push({
      type: "item",
      label: "Propiedades",
      iconName: "info",
      onClick: () => showPropertiesDialog(primary.path),
    });
    entries.push({ type: "sep" });
    entries.push({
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
    showContextMenu(x, y, entries);
  }

  function showMultiMenu(x: number, y: number, paths: string[]) {
    const entries: MenuEntry[] = [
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
    showContextMenu(x, y, entries);
  }

  function showEmptyAreaMenu(x: number, y: number) {
    const clip = getState().clipboard;
    const entries: MenuEntry[] = [];
    if (clip) {
      entries.push({ type: "item", label: `Pegar (${clip.paths.length})`, iconName: "clipboardPaste", onClick: () => pasteHere() });
      entries.push({ type: "sep" });
    }
    entries.push({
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
    entries.push({ type: "item", label: "Actualizar", iconName: "refreshCw", onClick: () => load() });
    showContextMenu(x, y, entries);
  }

  async function pasteHere() {
    const clip = getState().clipboard;
    if (!clip || currentPath === SIMPLE_VIEW_PATH || currentPath === TRASH_VIEW_PATH) return;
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

  subscribe(() => {
    if (activeTab().path !== currentPath) {
      // Cambió de carpeta o de pestaña activa: recarga completa (limpia
      // la búsqueda anterior, que era relativa a la carpeta vieja).
      searchQuery = null;
      load();
    } else {
      // Misma carpeta: solo cambió selección/showHidden/vista/portapapeles.
      render();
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
    search: (q) => {
      searchQuery = q;
      load();
    },
    pasteHere,
  };
}
