import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { writeText as writeClipboardText } from "@tauri-apps/plugin-clipboard-manager";
import { icon, iconForEntry, iconForExtension } from "../lib/icons";
import { api } from "../lib/invoke";
import { formatBytes, formatRelative, joinPath } from "../lib/format";
import { env } from "../lib/env";
import {
  activeTab,
  getState,
  MAX_GRID_ICON_SIZE,
  MIN_GRID_ICON_SIZE,
  navigateToTab,
  nudgeGridIconSizeOnTab,
  setClipboard,
  setGridIconSize,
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
import { getOpenWithEntries } from "./open-with";
import { getShareEntries } from "./share-menu";
import { createTrashView } from "./trash-view";
import { renderInstalledAppsSection } from "./installed-apps-section";
import { preloadIcons, getCachedIconDataUrl } from "../lib/icon-data-cache";
import { getCachedListing, setCachedListing } from "../lib/dir-cache";
import { startFileDrag, setFileDragData, dragHasFiles, pathsFromDropEvent, endDrag } from "../lib/drag-state";

export interface FileView {
  el: HTMLElement;
  refresh: () => void;
  search: (query: string | null, searchContent?: boolean, wholeDevice?: boolean) => void;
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
const THUMBNAIL_EXTENSIONS = ["jpg", "jpeg", "png", "gif", "webp", "bmp", "avif", "svg", "ico"];

// Miniaturas/portadas se sirven como data: URL (ver icon-data-cache.ts) —
// para no mandar por IPC una foto de 40MB en base64 solo para mostrarla de
// 40x40px, si el archivo pesa más que esto se deja el ícono genérico.
const THUMBNAIL_MAX_BYTES = 8 * 1024 * 1024;

// Portada embebida (ID3v2/flac/m4a) — se busca bajo demanda, una canción a
// la vez, solo para las que entran en pantalla (ver IntersectionObserver
// más abajo), nunca para la carpeta entera de una — sería carísimo en una
// biblioteca con miles de canciones.
const AUDIO_EXTENSIONS = ["mp3", "wav", "flac", "ogg", "m4a", "opus", "aac"];

// Mismo set que fileArchive en icons.ts — "extraer" en el menú contextual
// se ofrece para estas. Para comprimidos dobles (archivo.tar.gz) alcanza
// con mirar la ÚLTIMA extensión ("gz") — 7z entiende el archivo entero
// igual, esto es solo para decidir si mostrar el ítem del menú.
const ARCHIVE_EXTENSIONS = ["zip", "rar", "tar", "gz", "7z", "xz", "bz2"];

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
  let searchWholeDevice = false;
  let lastClickedIndex = -1;
  let currentPath = "";
  // Ítem que se está renombrando in-line ahora mismo (como en Windows/
  // Nautilus: el nombre se vuelve un <input> encima suyo, no un diálogo
  // aparte) — ver renderGridItem/renderListRow/mountRenameInput.
  let renamingPath: string | null = null;
  let hoverTimer: number | undefined;
  let tooltipEl: HTMLElement | null = null;
  // Se incrementa en cada load(): si al volver de un await ya no es el más
  // reciente, la respuesta es vieja (el usuario navegó a otro lado
  // mientras tanto) y se descarta en vez de pisar lo que se ve ahora.
  let requestId = 0;
  // Carpetas con miles de archivos se sentían trabadas al abrirlas: armar
  // TODOS los nodos del DOM (con sus listeners de click/drag/etc) de una
  // sola pasada síncrona bloqueaba el hilo principal un buen rato. Se
  // arma en tandas (primero un puñado ya mismo, el resto en cuadros
  // siguientes vía requestAnimationFrame) — `renderGen` se incrementa en
  // cada renderSync() nuevo para que una tanda vieja (de una carpeta que
  // ya no es la que se ve) no siga apendeando nodos por su cuenta.
  const RENDER_CHUNK_SIZE = 150;
  let renderGen = 0;

  // `skipCache`: lo usan las acciones que YA SABEN que algo cambió (crear,
  // borrar, renombrar, refrescar a mano...) para no mostrar por un
  // instante el listado viejo antes de que llegue el nuevo. La navegación
  // de todos los días (cambiar de pestaña, volver a una carpeta ya
  // visitada, abrir la pantalla dividida sobre la misma carpeta del panel
  // principal) SÍ puede pintar de la caché de una — ver dir-cache.ts.
  async function load(opts: { skipCache?: boolean } = {}) {
    const myId = ++requestId;
    const path = getTab().path;
    currentPath = path;

    if (path === TRASH_VIEW_PATH) {
      el.innerHTML = "";
      el.appendChild(createTrashView(() => load()));
      return;
    }

    const cached = !searchQuery && !opts.skipCache ? getCachedListing(path) : undefined;
    if (cached) {
      entries = cached;
      currentNote = await api.getNote(path).catch(() => null);
      if (myId !== requestId) return;
      currentRules = await loadRules();
      if (myId !== requestId) return;
      await preloadEntryIcons(cached);
      if (myId !== requestId) return;
      renderSync();
      // Sigue de largo: aunque ya se pintó de la caché, se refresca de
      // fondo por si cambió algo desde la última vez que se leyó esta
      // carpeta (nadie está observando TODAS las carpetas con caché, solo
      // la que está activa — ver syncWatch en main.ts).
    }

    let fetched: EntryMeta[];
    try {
      const searchRoot = searchWholeDevice ? "/" : path;
      fetched = searchQuery ? await api.searchDir(searchRoot, searchQuery, true, searchContent) : await api.listDir(path);
    } catch (e) {
      if (myId !== requestId) return;
      if (!cached) {
        el.innerHTML = `<div class="empty-state"><span>No se pudo abrir esta carpeta</span><span class="dim">${e}</span></div>`;
      }
      return;
    }
    if (myId !== requestId) return;
    entries = fetched;
    if (!searchQuery) setCachedListing(path, fetched);

    currentNote = searchQuery ? null : await api.getNote(path).catch(() => null);
    if (myId !== requestId) return;

    currentRules = searchQuery ? [] : await loadRules();
    if (myId !== requestId) return;

    await preloadEntryIcons(fetched);
    if (myId !== requestId) return;

    renderSync();
  }

  // Precarga TODO lo que va a hacer falta para dibujar de una (íconos del
  // tema, íconos elegidos a mano, miniaturas de imagen chicas) como data:
  // URL antes del dibujado síncrono — así iconMarkup no tiene que lidiar
  // con "todavía no llegó". Todo pasa por acá (no por convertFileSrc) por
  // el mismo motivo que los íconos del tema: ver el comentario grande en
  // icon_resolve.rs.
  function preloadEntryIcons(list: EntryMeta[]): Promise<void> {
    return preloadIcons([
      ...list.map((e) => e.icon_path),
      ...list.map((e) => e.custom_icon),
      ...list
        .filter((e) => !e.is_dir && e.extension && THUMBNAIL_EXTENSIONS.includes(e.extension.toLowerCase()) && e.size <= THUMBNAIL_MAX_BYTES)
        .map((e) => e.path),
    ]);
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
    const myGen = ++renderGen;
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

      el.appendChild(container);
      renderGroupsChunked(container, groups, mode, myGen);
    }

    // "Vista simple": no es una pestaña aparte, es este agregado que
    // aparece debajo de la carpeta de Descargas real cuando el toggle está
    // prendido — los datos ya están resueltos desde el arranque de la app
    // (env.installedGroups), no dispara ningún escaneo nuevo acá.
    if (simpleMode && !searchQuery && env.userDirs?.download && currentPath === env.userDirs.download) {
      el.appendChild(renderInstalledAppsSection(env.installedGroups));
    }
  }

  function renderGroupsChunked(container: HTMLElement, groups: FileGroup[], mode: "grid" | "list", gen: number) {
    // La primera tanda entra YA MISMO (sin esperar un frame) — así la
    // carpeta se ve al toque incluso si tiene miles de ítems; el resto se
    // sigue apendeando en cuadros siguientes para no trabar el hilo
    // principal con una sola pasada gigante.
    let idx = 0;
    function step() {
      if (gen !== renderGen) return; // esta carpeta ya no es la que se ve
      const frag = document.createDocumentFragment();
      const end = Math.min(idx + RENDER_CHUNK_SIZE, groups.length);
      for (; idx < end; idx++) {
        frag.appendChild(mode === "grid" ? renderGridItem(groups[idx], idx) : renderListRow(groups[idx], idx));
      }
      container.appendChild(frag);
      if (idx < groups.length) {
        requestAnimationFrame(step);
      }
    }
    step();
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
   * (imágenes, si no pesa demasiado) > ícono del tema por mimetype > glifo
   * genérico/especial. Todo como data: URL precargada en load() — ver el
   * comentario grande en icon_resolve.rs sobre por qué no convertFileSrc. */
  function iconMarkup(entry: EntryMeta, size: number): string {
    if (entry.custom_icon) {
      const dataUrl = getCachedIconDataUrl(entry.custom_icon);
      if (dataUrl) {
        return `<img src="${dataUrl}" alt="" width="${size}" height="${size}" />`;
      }
    }
    if (
      !entry.is_dir &&
      entry.extension &&
      THUMBNAIL_EXTENSIONS.includes(entry.extension.toLowerCase()) &&
      entry.size <= THUMBNAIL_MAX_BYTES
    ) {
      const dataUrl = getCachedIconDataUrl(entry.path);
      if (dataUrl) {
        return `<img class="thumb" src="${dataUrl}" alt="" />`;
      }
    }
    // Ícono real del tema instalado (Breeze), resuelto en el backend por
    // mimetype/carpeta especial — reemplaza al glifo lucide genérico salvo
    // que la máquina no tenga ningún tema de íconos instalado.
    if (entry.icon_path) {
      const dataUrl = getCachedIconDataUrl(entry.icon_path);
      if (dataUrl) {
        return `<img src="${dataUrl}" alt="" width="${size}" height="${size}" />`;
      }
    }
    return icon(iconForEntry(entry), size);
  }

  // --- Portadas de canciones: bajo demanda, una por una, solo para las
  // filas que de verdad están a la vista (IntersectionObserver) — pedirle
  // al backend que abra y decodifique CADA canción de una carpeta entera
  // apenas se lista sería lento y un desperdicio si el usuario ni las
  // scrollea. Mientras no se sabe (o no hay portada) se queda con el ícono
  // de música de siempre. ---
  const audioCoverCache = new Map<string, string | null>();
  let coverObserver: IntersectionObserver | null = null;

  function ensureCoverObserver(): IntersectionObserver {
    if (coverObserver) return coverObserver;
    coverObserver = new IntersectionObserver(
      (obsEntries) => {
        for (const obsEntry of obsEntries) {
          if (!obsEntry.isIntersecting) continue;
          const node = obsEntry.target as HTMLElement;
          coverObserver!.unobserve(node);
          const path = node.dataset.coverPath;
          const slotSelector = node.dataset.coverSlot;
          if (path && slotSelector) loadCover(path, node, slotSelector);
        }
      },
      { root: el, rootMargin: "300px" }
    );
    return coverObserver;
  }

  async function loadCover(path: string, node: HTMLElement, slotSelector: string) {
    let dataUrl = audioCoverCache.get(path);
    if (dataUrl === undefined) {
      try {
        dataUrl = (await api.getAudioCover(path)) ?? null;
      } catch {
        dataUrl = null;
      }
      audioCoverCache.set(path, dataUrl);
    }
    if (!dataUrl) return; // sin portada (o no se pudo leer): se queda con el glifo de música
    if (!node.isConnected) return; // la carpeta cambió mientras se esperaba la respuesta
    const slot = node.querySelector<HTMLElement>(slotSelector);
    if (slot) slot.innerHTML = `<img class="thumb cover-thumb" src="${dataUrl}" alt="" />`;
  }

  function maybeObserveCover(node: HTMLElement, entry: EntryMeta, slotSelector: string) {
    if (entry.custom_icon || entry.is_dir || !entry.extension) return;
    if (!AUDIO_EXTENSIONS.includes(entry.extension.toLowerCase())) return;
    node.dataset.coverPath = entry.path;
    node.dataset.coverSlot = slotSelector;
    ensureCoverObserver().observe(node);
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
    const renaming = primary.path === renamingPath;
    // El ícono del archivo relacionado (el primero, si hay varios) se
    // superpone un poco arriba a la derecha del ícono principal — a
    // pedido, para ver de un vistazo CON QUÉ está relacionado sin abrir el
    // menú contextual. El numerito extra (si hay más de uno) se queda
    // como antes, sobre esa misma insignia.
    const linkedBadge =
      secondary.length > 0
        ? `<span class="linked-badge">${iconMarkup(secondary[0], Math.round(iconPx * 0.55))}${
            secondary.length > 1 ? `<span class="linked-count">${secondary.length}</span>` : ""
          }</span>`
        : "";
    node.innerHTML = `
      ${primary.note ? `<span class="note-dot"></span>` : ""}
      <span class="item-icon ${primary.is_dir ? "is-dir" : ""}">${iconMarkup(primary, iconPx)}${linkedBadge}</span>
      ${renaming ? "" : `<span class="item-name">${escapeHtml(primary.name)}</span>`}
    `;
    if (renaming) {
      node.appendChild(buildRenameInput(primary));
    }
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
    maybeObserveCover(node, primary, ".item-icon");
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
    const renaming = primary.path === renamingPath;
    node.innerHTML = `
      <span class="name-cell"><span class="name-icon">${iconMarkup(primary, 18)}</span>${
        renaming ? "" : `<span>${escapeHtml(primary.name)}</span>`
      }${secondary.length > 0 ? `<span class="dim">+${secondary.length}</span>` : ""}${
        primary.note ? `<span class="note-dot" style="position:static"></span>` : ""
      }</span>
      <span class="dim">${primary.is_dir ? "—" : formatBytes(primary.size)}</span>
      <span class="dim">${formatRelative(primary.modified)}</span>
      <span></span>
    `;
    if (renaming) {
      node.querySelector(".name-cell")!.appendChild(buildRenameInput(primary));
    }
    wireItem(node, group, idx);
    attachHoverNote(node, primary);
    maybeObserveCover(node, primary, ".name-icon");
    return node;
  }

  function wireItem(node: HTMLElement, group: FileGroup, idx: number) {
    const { primary } = group;
    if (primary.path === renamingPath) return; // el <input> de renombrar maneja sus propios eventos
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

    // --- Arrastrar para copiar/mover: SIEMPRE agarra este ítem (o, si ya
    // formaba parte de una selección múltiple, esa selección entera) — a
    // propósito no depende de tenerlo seleccionado primero (bug real
    // reportado: antes solo se podía arrastrar lo ya clickeado, porque
    // seleccionar-en-el-dragstart disparaba un re-render síncrono que
    // borraba el propio nodo que el navegador estaba arrastrando). Ctrl
    // mientras se suelta = copiar en vez de mover.
    node.draggable = true;
    node.addEventListener("dragstart", (e) => {
      const sel = getTab().selection;
      const paths = sel.includes(primary.path) && sel.length > 0 ? [...sel] : [primary.path];
      startFileDrag(paths);
      setFileDragData(e.dataTransfer!, paths);
    });
    node.addEventListener("dragend", () => endDrag());

    if (primary.is_dir) {
      node.addEventListener("dragover", (e) => {
        if (!dragHasFiles(e)) return;
        e.preventDefault();
        e.dataTransfer!.dropEffect = e.ctrlKey ? "copy" : "move";
        node.classList.add("drop-target");
      });
      node.addEventListener("dragleave", () => node.classList.remove("drop-target"));
      node.addEventListener("drop", async (e) => {
        e.preventDefault();
        node.classList.remove("drop-target");
        const dragging = pathsFromDropEvent(e);
        endDrag();
        if (!dragging || dragging.includes(primary.path)) return;
        try {
          if (e.ctrlKey) await api.copyPaths(dragging, primary.path);
          else await api.movePaths(dragging, primary.path);
          load({ skipCache: true });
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
  // Cambiar nombre y cambiar extensión son la MISMA acción (la extensión es
  // parte del nombre) — como en Windows, edita el nombre in-line encima del
  // ítem en vez de abrir un diálogo aparte. F2 de nuevo mientras ya se está
  // editando alterna entre seleccionar el nombre sin la extensión o solo la
  // extensión (ver buildRenameInput).
  function renameEntry(entry: EntryMeta) {
    renamingPath = entry.path;
    renderSync();
  }

  function buildRenameInput(entry: EntryMeta): HTMLInputElement {
    const input = document.createElement("input");
    input.className = "inline-rename";
    input.value = entry.name;
    input.spellcheck = false;

    const dot = entry.name.lastIndexOf(".");
    const hasExt = dot > 0;
    let selectingExt = false;
    const selectStem = () => input.setSelectionRange(0, hasExt ? dot : entry.name.length);
    const selectExt = () => input.setSelectionRange(hasExt ? dot + 1 : 0, entry.name.length);

    let settled = false;
    async function commit() {
      if (settled) return;
      settled = true;
      renamingPath = null;
      const value = input.value.trim();
      if (!value || value === entry.name) {
        renderSync();
        return;
      }
      try {
        await api.renamePath(entry.path, value);
        load({ skipCache: true });
      } catch (e) {
        alert(`No se pudo renombrar: ${e}`);
        renderSync();
      }
    }
    function cancel() {
      if (settled) return;
      settled = true;
      renamingPath = null;
      renderSync();
    }

    input.addEventListener("keydown", (e) => {
      // No dejar que esto también dispare los atajos globales (F2 de
      // nuevo reabriría el diálogo/reiniciaría el modo en vez de alternar
      // qué parte del nombre está seleccionada).
      e.stopPropagation();
      if (e.key === "Enter") {
        e.preventDefault();
        commit();
      } else if (e.key === "Escape") {
        e.preventDefault();
        cancel();
      } else if (e.key === "F2") {
        e.preventDefault();
        selectingExt = !selectingExt;
        if (selectingExt) selectExt();
        else selectStem();
      }
    });
    // Como en Nautilus/Explorer: perder el foco confirma el cambio (si hay
    // uno de verdad), no lo descarta silenciosamente.
    input.addEventListener("blur", () => commit());
    input.addEventListener("click", (e) => e.stopPropagation());
    input.addEventListener("dblclick", (e) => e.stopPropagation());

    // Foco + selección inicial recién cuando el input ya está en el DOM.
    requestAnimationFrame(() => {
      input.focus();
      selectStem();
    });
    return input;
  }

  async function editNote(path: string, current: string | null) {
    const text = await textAreaDialog({ title: "Nota", label: "Descripción", initialValue: current ?? "" });
    if (text === null) return;
    await api.setNote(path, text);
    load({ skipCache: true });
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
        type: "submenu",
        label: "Abrir con",
        iconName: "appWindow",
        getEntries: () => getOpenWithEntries(primary),
      });
    }
    // Archivo(s) relacionado(s) (regla de agrupamiento) — abrirlos
    // directo desde acá, sin tener que ir a buscarlos a mano en la
    // carpeta. Uno por entrada, no hay submenús en este menú contextual.
    for (const s of group.secondary.slice(0, 5)) {
      menuEntries.push({
        type: "item",
        label: `Abrir también: ${s.name}`,
        iconName: "link2",
        onClick: () => openEntry(s),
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
    menuEntries.push({
      type: "item",
      label: "Duplicar aquí",
      iconName: "copy",
      onClick: async () => {
        try {
          // copy_paths ya sabe generar "(copia)"/"(copia 2)" cuando el
          // destino es la MISMA carpeta que el origen — no hace falta
          // ningún comando aparte para esto.
          await api.copyPaths([primary.path], currentPath);
          load({ skipCache: true });
        } catch (e) {
          alert(`No se pudo duplicar: ${e}`);
        }
      },
    });
    menuEntries.push({
      type: "item",
      label: "Copiar dirección",
      iconName: "clipboardPaste",
      // navigator.clipboard (Web API) no es confiable en WebKitGTK sin un
      // gesto de usuario reconocido de cierta forma — el plugin oficial de
      // Tauri sí funciona siempre, incluso escribe en Wayland de verdad
      // (usa wl-clipboard-rs por dentro, sin depender de tener wl-copy
      // instalado en el sistema).
      onClick: () => writeClipboardText(primary.path).catch((e) => alert(String(e))),
    });
    if (primary.executable) {
      menuEntries.push({
        type: "item",
        label: "Ejecutar en la consola",
        iconName: "squareTerminal",
        onClick: () => api.runInTerminal(primary.path).catch((e) => alert(String(e))),
      });
    }
    if (!primary.is_dir && primary.extension && ARCHIVE_EXTENSIONS.includes(primary.extension.toLowerCase())) {
      menuEntries.push({
        type: "submenu",
        label: "Extraer",
        iconName: "fileArchive",
        getEntries: () => [
          {
            type: "item",
            label: "Extraer aquí",
            iconName: "folderOpen",
            onClick: async () => {
              try {
                await api.extractArchiveHere(primary.path);
                load({ skipCache: true });
              } catch (e) {
                alert(`No se pudo extraer: ${e}`);
              }
            },
          },
          {
            type: "item",
            label: "Extraer y tirar el archivador a la papelera",
            iconName: "trash2",
            onClick: async () => {
              try {
                await api.extractArchiveHere(primary.path);
                await api.deleteToTrash([primary.path]);
                load({ skipCache: true });
              } catch (e) {
                alert(`No se pudo extraer: ${e}`);
              }
            },
          },
          {
            type: "item",
            label: "Extraer en…",
            iconName: "folderPlus",
            onClick: async () => {
              const chosen = await openDialog({ directory: true, multiple: false });
              if (!chosen || Array.isArray(chosen)) return;
              try {
                await api.extractArchiveTo(primary.path, chosen);
              } catch (e) {
                alert(`No se pudo extraer: ${e}`);
              }
            },
          },
        ],
      });
    }
    if (!primary.is_dir) {
      menuEntries.push({
        type: "submenu",
        label: "Compartir",
        iconName: "externalLink",
        getEntries: () => getShareEntries(primary.path),
      });
    }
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
        load({ skipCache: true });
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
      // El cambio de ícono (de carpeta o de archivo) se hace desde
      // Propiedades, no acá — ver properties-dialog.ts.
      menuEntries.push({
        type: "item",
        label: "Abrir terminal acá",
        iconName: "squareTerminal",
        onClick: () => api.openTerminal(primary.path).catch((e) => alert(String(e))),
      });
    }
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
          load({ skipCache: true });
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
          load({ skipCache: true });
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
      load({ skipCache: true });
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
        load({ skipCache: true });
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
        load({ skipCache: true });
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
    menuEntries.push({ type: "item", label: "Actualizar", iconName: "refreshCw", onClick: () => load({ skipCache: true }) });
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
      load({ skipCache: true });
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
    if (getTab().path === TRASH_VIEW_PATH) return; // la papelera no tiene selección propia
    if ((e.target as HTMLElement).closest("[data-path]")) return;
    setSelectionOnTab(getTab(), []);
  });

  // Ctrl+Scroll: agranda/achica los íconos (como cualquier explorador de
  // verdad). `passive:false` es necesario para poder cancelar el zoom
  // nativo de la página que WebKitGTK dispara solo con Ctrl+rueda.
  //
  // Bug real reportado ("da saltos muy altos y no se siente fluido, lagea
  // con carpetas grandes"): cada tick de la rueda llamaba al store, que
  // notify()'ea, que dispara un renderSync() COMPLETO — reconstruye todos
  // los nodos (con sus listeners de drag/click/etc) para cambiar un solo
  // número de tamaño. Con una carpeta grande, y la rueda disparando varios
  // ticks por segundo, eso es reconstruir la carpeta entera varias veces
  // por segundo. Ahora: los ticks se acumulan y se aplican de a UNO por
  // frame (requestAnimationFrame, nunca más rápido de lo que se puede
  // pintar), el paso es más chico (más fluido), y mientras se sigue
  // scrolleando el resize es 100% en vivo sobre los nodos que YA EXISTEN
  // (variable CSS + ancho de columna) — nada de reconstruir. Recién
  // cuando el usuario para de scrollear (debounce) se "asienta" el valor
  // de verdad en el store (persistido + un solo renderSync final).
  const ZOOM_STEP = 6;
  const ZOOM_SETTLE_MS = 180;
  let zoomPending = 0;
  let zoomFrame: number | null = null;
  let zoomSettleTimer: number | undefined;

  function liveResizeIcons(newSize: number) {
    const container = el.querySelector<HTMLElement>(".grid-view");
    if (!container) return;
    container.style.gridTemplateColumns = `repeat(auto-fill, minmax(${newSize}px, 1fr))`;
    const iconPx = Math.round(newSize * 0.4);
    for (const node of container.querySelectorAll<HTMLElement>(".item")) {
      node.style.setProperty("--icon-px", `${iconPx}px`);
    }
  }

  function flushZoom() {
    zoomFrame = null;
    const steps = zoomPending;
    zoomPending = 0;
    if (steps === 0) return;
    const tab = getTab();
    if (tab.viewMode === "list") {
      if (steps > 0) nudgeGridIconSizeOnTab(tab, ZOOM_STEP); // pasa a grilla, sí reconstruye — es cambio de modo real
      return;
    }
    const next = getState().gridIconSize + steps * ZOOM_STEP;
    if (next < MIN_GRID_ICON_SIZE) {
      nudgeGridIconSizeOnTab(tab, next - getState().gridIconSize); // se va a lista
      return;
    }
    const clamped = Math.min(MAX_GRID_ICON_SIZE, next);
    liveResizeIcons(clamped);
    window.clearTimeout(zoomSettleTimer);
    zoomSettleTimer = window.setTimeout(() => setGridIconSize(clamped), ZOOM_SETTLE_MS);
  }

  el.addEventListener(
    "wheel",
    (e) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      zoomPending += e.deltaY < 0 ? 1 : -1;
      if (zoomFrame === null) zoomFrame = requestAnimationFrame(flushZoom);
    },
    { passive: false }
  );

  subscribe(() => {
    if (getTab().path !== currentPath) {
      // Cambió de carpeta o de pestaña activa: recarga completa (limpia
      // la búsqueda anterior, que era relativa a la carpeta vieja).
      searchQuery = null;
      load();
    } else if (currentPath !== TRASH_VIEW_PATH) {
      // Misma carpeta: solo cambió selección/showHidden/simpleMode/vista/
      // portapapeles — no hace falta volver a pedirle nada al backend.
      renderSync();
    }
    // Si seguimos en la papelera (mismo "path"), no hay nada que
    // renderSync() sepa dibujar — no gestiona `entries` para esa vista, así
    // que llamarla acá pisaba la papelera con lo último que se había
    // listado en una carpeta real (bug real reportado: "hacer clic en la
    // papelera me lleva a la última carpeta que abrí"). La vista de
    // papelera ya se redibuja sola cuando hace falta (ver createTrashView).
  });

  function escapeHtml(s: string): string {
    const div = document.createElement("div");
    div.textContent = s;
    return div.innerHTML;
  }

  return {
    el,
    refresh: () => load({ skipCache: true }),
    search: (q, content = false, wholeDevice = false) => {
      searchQuery = q;
      searchContent = content;
      searchWholeDevice = wholeDevice;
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
