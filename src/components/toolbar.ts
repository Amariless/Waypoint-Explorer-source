import { icon } from "../lib/icons";
import { api } from "../lib/invoke";
import {
  activeTab,
  canGoBack,
  canGoForward,
  goBack,
  goForward,
  goUp,
  navigateTo,
  SIMPLE_VIEW_PATH,
  setViewMode,
  subscribe,
  toggleShowHidden,
  TRASH_VIEW_PATH,
  getState,
} from "../lib/store";
import { promptDialog } from "./dialogs";

export function createToolbar(opts: { onSearch: (query: string | null) => void; onRefresh: () => void }): HTMLElement {
  const el = document.createElement("div");
  el.className = "toolbar";

  const backBtn = mkIconBtn("arrowLeft", "Atrás (Alt+Izquierda)", () => goBack());
  const fwdBtn = mkIconBtn("arrowRight", "Adelante (Alt+Derecha)", () => goForward());
  const upBtn = mkIconBtn("arrowUp", "Subir un nivel", () => goUp());
  const refreshBtn = mkIconBtn("refreshCw", "Actualizar (F5)", () => opts.onRefresh());

  const breadcrumb = document.createElement("div");
  breadcrumb.className = "breadcrumb";

  const searchBox = document.createElement("div");
  searchBox.className = "search-box";
  searchBox.innerHTML = icon("search", 15);
  const searchInput = document.createElement("input");
  searchInput.placeholder = "Buscar en esta carpeta…";
  searchBox.appendChild(searchInput);
  let searchTimer: number | undefined;
  searchInput.addEventListener("input", () => {
    window.clearTimeout(searchTimer);
    const q = searchInput.value.trim();
    searchTimer = window.setTimeout(() => opts.onSearch(q || null), 250);
  });
  searchInput.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      searchInput.value = "";
      opts.onSearch(null);
      searchInput.blur();
    }
  });

  const newFolderBtn = mkIconBtn("folderPlus", "Nueva carpeta", async () => {
    const name = await promptDialog({ title: "Nueva carpeta", label: "Nombre", initialValue: "Nueva carpeta" });
    if (!name) return;
    try {
      await api.createDir(activeTab().path, name);
      opts.onRefresh();
    } catch (e) {
      alert(`No se pudo crear la carpeta: ${e}`);
    }
  });

  const newFileBtn = mkIconBtn("filePlus", "Nuevo archivo", async () => {
    const name = await promptDialog({ title: "Nuevo archivo", label: "Nombre", initialValue: "nuevo.txt" });
    if (!name) return;
    try {
      await api.createFile(activeTab().path, name);
      opts.onRefresh();
    } catch (e) {
      alert(`No se pudo crear el archivo: ${e}`);
    }
  });

  const hiddenBtn = mkIconBtn("eye", "Mostrar ocultos (Ctrl+H)", () => toggleShowHidden());
  const gridBtn = mkIconBtn("grid2x2", "Vista en cuadrícula", () => setViewMode("grid"));
  const listBtn = mkIconBtn("list", "Vista en lista", () => setViewMode("list"));

  el.appendChild(backBtn);
  el.appendChild(fwdBtn);
  el.appendChild(upBtn);
  el.appendChild(refreshBtn);
  const sep1 = document.createElement("div");
  sep1.className = "toolbar-sep";
  el.appendChild(sep1);
  el.appendChild(breadcrumb);
  el.appendChild(searchBox);
  const sep2 = document.createElement("div");
  sep2.className = "toolbar-sep";
  el.appendChild(sep2);
  el.appendChild(newFolderBtn);
  el.appendChild(newFileBtn);
  el.appendChild(hiddenBtn);
  el.appendChild(gridBtn);
  el.appendChild(listBtn);

  function mkIconBtn(name: Parameters<typeof icon>[0], title: string, onClick: () => void): HTMLButtonElement {
    const btn = document.createElement("button");
    btn.className = "icon-btn";
    btn.title = title;
    btn.innerHTML = icon(name, 16);
    btn.addEventListener("click", onClick);
    return btn;
  }

  function renderBreadcrumb() {
    breadcrumb.innerHTML = "";
    const path = activeTab().path;
    if (path === SIMPLE_VIEW_PATH) {
      breadcrumb.innerHTML = `<span class="crumb">Vista simple</span>`;
      return;
    }
    if (path === TRASH_VIEW_PATH) {
      breadcrumb.innerHTML = `<span class="crumb">Papelera</span>`;
      return;
    }
    const parts = path.split("/").filter(Boolean);
    let acc = "";
    const rootCrumb = document.createElement("button");
    rootCrumb.className = "crumb";
    rootCrumb.textContent = "/";
    rootCrumb.addEventListener("click", () => navigateTo("/"));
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
      crumb.addEventListener("click", () => navigateTo(target));
      breadcrumb.appendChild(crumb);
    }
    breadcrumb.scrollLeft = breadcrumb.scrollWidth;
  }

  function render() {
    const path = activeTab().path;
    const isVirtual = path === SIMPLE_VIEW_PATH || path === TRASH_VIEW_PATH;
    backBtn.disabled = !canGoBack();
    fwdBtn.disabled = !canGoForward();
    upBtn.disabled = isVirtual;
    newFolderBtn.style.display = isVirtual ? "none" : "flex";
    newFileBtn.style.display = isVirtual ? "none" : "flex";
    searchBox.style.display = isVirtual ? "none" : "flex";
    hiddenBtn.classList.toggle("active", getState().showHidden);
    const mode = activeTab().viewMode;
    gridBtn.classList.toggle("active", mode === "grid");
    listBtn.classList.toggle("active", mode === "list");
    renderBreadcrumb();
  }

  subscribe(render);
  render();

  return el;
}
