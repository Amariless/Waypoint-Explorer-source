import { icon } from "../lib/icons";
import { activeTab, canGoBack, canGoForward, goBack, goForward, goUp, navigateTo, subscribe, TRASH_VIEW_PATH } from "../lib/store";

export function createToolbar(opts: { onSearch: (query: string | null) => void; onRefresh: () => void }): HTMLElement {
  const el = document.createElement("div");
  el.className = "toolbar";

  const backBtn = mkIconBtn("arrowLeft", "Atrás (Alt+Izquierda)", () => goBack());
  const fwdBtn = mkIconBtn("arrowRight", "Adelante (Alt+Derecha)", () => goForward());
  const upBtn = mkIconBtn("arrowUp", "Subir un nivel", () => goUp());
  const refreshBtn = mkIconBtn("refreshCw", "Actualizar (F5)", () => opts.onRefresh());

  const breadcrumb = document.createElement("div");
  breadcrumb.className = "breadcrumb";
  let editingPath = false;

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

  el.appendChild(backBtn);
  el.appendChild(fwdBtn);
  el.appendChild(upBtn);
  el.appendChild(refreshBtn);
  const sep1 = document.createElement("div");
  sep1.className = "toolbar-sep";
  el.appendChild(sep1);
  el.appendChild(breadcrumb);
  el.appendChild(searchBox);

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
    if (editingPath || activeTab().path === TRASH_VIEW_PATH) return;
    editingPath = true;
    breadcrumb.innerHTML = "";
    const input = document.createElement("input");
    input.className = "breadcrumb-input";
    input.value = activeTab().path;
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
        if (value) navigateTo(value);
        exit();
      } else if (e.key === "Escape") {
        exit();
      }
    });
    input.addEventListener("blur", exit);
  }

  function renderBreadcrumb() {
    breadcrumb.innerHTML = "";
    const path = activeTab().path;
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
      navigateTo("/");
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
        navigateTo(target);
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
    const path = activeTab().path;
    const isVirtual = path === TRASH_VIEW_PATH;
    backBtn.disabled = !canGoBack();
    fwdBtn.disabled = !canGoForward();
    upBtn.disabled = isVirtual;
    searchBox.style.display = isVirtual ? "none" : "flex";
    if (!editingPath) renderBreadcrumb();
  }

  subscribe(render);
  render();

  return el;
}
