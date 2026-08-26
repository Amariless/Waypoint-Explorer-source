import { icon } from "../lib/icons";
import {
  activeTab,
  canGoBackOnTab,
  canGoForwardOnTab,
  goBackOnTab,
  goForwardOnTab,
  goUpOnTab,
  navigateToTab,
  subscribe,
  TRASH_VIEW_PATH,
} from "../lib/store";
import type { Tab } from "../lib/store";

export interface ToolbarOptions {
  onRefresh: () => void;
  // Ausente en el panel secundario de pantalla dividida — el buscador y el
  // botón de dividir son cosas del panel principal nada más.
  onToggleSearch?: () => void;
  onToggleSplit?: () => void;
  isSplit?: () => boolean;
  // Ausente = opera sobre la pestaña activa global, de toda la vida. El
  // panel secundario pasa un getter fijo a su propia pestaña "suelta".
  getTab?: () => Tab;
}

export function createToolbar(opts: ToolbarOptions): HTMLElement {
  const getTab = opts.getTab ?? activeTab;
  const el = document.createElement("div");
  el.className = "toolbar";

  const backBtn = mkIconBtn("arrowLeft", "Atrás (Alt+Izquierda)", () => goBackOnTab(getTab()));
  const fwdBtn = mkIconBtn("arrowRight", "Adelante (Alt+Derecha)", () => goForwardOnTab(getTab()));
  const upBtn = mkIconBtn("arrowUp", "Subir un nivel", () => goUpOnTab(getTab()));
  const refreshBtn = mkIconBtn("refreshCw", "Actualizar (F5)", () => opts.onRefresh());

  const breadcrumb = document.createElement("div");
  breadcrumb.className = "breadcrumb";
  let editingPath = false;

  el.appendChild(backBtn);
  el.appendChild(fwdBtn);
  el.appendChild(upBtn);
  el.appendChild(refreshBtn);
  const sep1 = document.createElement("div");
  sep1.className = "toolbar-sep";
  el.appendChild(sep1);
  el.appendChild(breadcrumb);

  let searchToggleBtn: HTMLButtonElement | null = null;
  if (opts.onToggleSearch) {
    // La caja de búsqueda de siempre se reemplaza por este botón: abre/
    // cierra la barra animada del fondo de la ventana (ver search-bar.ts).
    searchToggleBtn = mkIconBtn("search", "Buscar en esta carpeta (Ctrl+F)", opts.onToggleSearch);
    el.appendChild(searchToggleBtn);
  }
  let splitBtn: HTMLButtonElement | null = null;
  if (opts.onToggleSplit) {
    splitBtn = mkIconBtn("columns2", "Pantalla dividida", opts.onToggleSplit);
    el.appendChild(splitBtn);
  }

  function mkIconBtn(name: Parameters<typeof icon>[0], title: string, onClick: () => void): HTMLButtonElement {
    const btn = document.createElement("button");
    btn.className = "icon-btn";
    btn.title = title;
    btn.innerHTML = icon(name, 16);
    btn.addEventListener("click", onClick);
    return btn;
  }

  // --- Barra de ubicación: clic para seleccionar/editar la ruta a mano
  // (pegar una ruta, copiarla, o borrar todo + Enter para volver a la
  // vista de "migas de pan" sin navegar a ningún lado). ---
  function enterEditMode() {
    if (editingPath || getTab().path === TRASH_VIEW_PATH) return;
    editingPath = true;
    breadcrumb.innerHTML = "";
    const input = document.createElement("input");
    input.className = "breadcrumb-input";
    input.value = getTab().path;
    breadcrumb.appendChild(input);
    input.focus();
    input.select();

    function exit() {
      editingPath = false;
      renderBreadcrumb();
    }
    input.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Enter") {
        const value = input.value.trim();
        if (value) navigateToTab(getTab(), value);
        exit();
      } else if (e.key === "Escape") {
        exit();
      }
    });
    input.addEventListener("blur", exit);
  }

  function renderBreadcrumb() {
    breadcrumb.innerHTML = "";
    const path = getTab().path;
    if (path === TRASH_VIEW_PATH) {
      breadcrumb.innerHTML = `<span class="crumb">Papelera</span>`;
      return;
    }
    const parts = path.split("/").filter(Boolean);
    let acc = "";
    const rootCrumb = document.createElement("button");
    rootCrumb.className = "crumb";
    rootCrumb.textContent = "/";
    rootCrumb.addEventListener("click", (e) => {
      e.stopPropagation();
      navigateToTab(getTab(), "/");
    });
    breadcrumb.appendChild(rootCrumb);
    for (const part of parts) {
      acc += "/" + part;
      const sep = document.createElement("span");
      sep.className = "crumb-sep";
      sep.textContent = "›";
      breadcrumb.appendChild(sep);
      const crumb = document.createElement("button");
      crumb.className = "crumb";
      crumb.textContent = part;
      const target = acc;
      crumb.addEventListener("click", (e) => {
        e.stopPropagation();
        navigateToTab(getTab(), target);
      });
      breadcrumb.appendChild(crumb);
    }
    breadcrumb.scrollLeft = breadcrumb.scrollWidth;
  }

  // Clic en el fondo de la barra (no en una miga puntual) entra en modo
  // edición — las migas individuales cortan la propagación, así que solo
  // llega acá un clic en el espacio "vacío" de la barra.
  breadcrumb.addEventListener("click", () => enterEditMode());

  function render() {
    const path = getTab().path;
    const isVirtual = path === TRASH_VIEW_PATH;
    backBtn.disabled = !canGoBackOnTab(getTab());
    fwdBtn.disabled = !canGoForwardOnTab(getTab());
    upBtn.disabled = isVirtual;
    if (searchToggleBtn) searchToggleBtn.style.display = isVirtual ? "none" : "flex";
    if (splitBtn) splitBtn.classList.toggle("active", opts.isSplit?.() ?? false);
    if (!editingPath) renderBreadcrumb();
  }

  subscribe(render);
  render();

  return el;
}
