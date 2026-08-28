// Barra de búsqueda animada — vive PEGADA A LA BARRA DE DIRECCIONES (justo
// debajo suyo, dentro del panel de cada carpeta) y se abre/cierra con el
// ícono de lupa de la barra de herramientas o Ctrl+F. Reemplaza a la caja
// de búsqueda fija de siempre: deja la barra de direcciones respirar y
// separa "buscar" de "navegar". Se abre en flujo normal (max-height
// animado, no position:absolute) — así empuja el contenido para abajo en
// vez de taparlo, y funciona igual de bien en el panel principal como en
// el secundario de pantalla dividida.

import { icon } from "../lib/icons";

export interface SearchBarHandle {
  el: HTMLElement;
  open: () => void;
  close: () => void;
  toggle: () => void;
  isOpen: () => boolean;
}

export function createSearchBar(onSearch: (query: string | null, searchContent: boolean, wholeDevice: boolean) => void): SearchBarHandle {
  const el = document.createElement("div");
  el.className = "search-bar";

  const inner = document.createElement("div");
  inner.className = "search-bar-inner";
  el.appendChild(inner);

  inner.innerHTML = icon("search", 15);

  const input = document.createElement("input");
  input.placeholder = "Buscar…";
  inner.appendChild(input);

  const filterSelect = document.createElement("select");
  filterSelect.title = "Qué buscar";
  filterSelect.innerHTML = `
    <option value="name">Por nombre</option>
    <option value="content">Nombre y contenido</option>
  `;
  inner.appendChild(filterSelect);

  // Alcance: esta carpeta (y subcarpetas, de toda la vida) o el equipo
  // entero — a pedido, para no tener que abrir cada unidad a mano.
  let wholeDevice = false;
  const scopeBtn = document.createElement("button");
  scopeBtn.className = "icon-btn";
  inner.appendChild(scopeBtn);

  const closeBtn = document.createElement("button");
  closeBtn.className = "icon-btn";
  closeBtn.title = "Cerrar búsqueda (Esc)";
  closeBtn.innerHTML = icon("x", 15);
  inner.appendChild(closeBtn);

  function renderScopeBtn() {
    scopeBtn.classList.toggle("active", wholeDevice);
    scopeBtn.innerHTML = icon("hardDrive", 15);
    scopeBtn.title = wholeDevice ? "Buscando en todo el equipo — clic para volver a esta carpeta" : "Buscar en todo el equipo, no solo acá";
  }
  renderScopeBtn();
  scopeBtn.addEventListener("click", () => {
    wholeDevice = !wholeDevice;
    renderScopeBtn();
    fireSearch();
  });

  let searchTimer: number | undefined;
  function fireSearch() {
    window.clearTimeout(searchTimer);
    const q = input.value.trim();
    searchTimer = window.setTimeout(() => onSearch(q || null, filterSelect.value === "content", wholeDevice), 250);
  }
  input.addEventListener("input", fireSearch);
  filterSelect.addEventListener("change", fireSearch);
  input.addEventListener("keydown", (e) => {
    if (e.key === "Escape") close();
  });
  closeBtn.addEventListener("click", () => close());

  function open() {
    el.classList.add("open");
    input.focus();
  }
  function close() {
    el.classList.remove("open");
    input.value = "";
    wholeDevice = false;
    renderScopeBtn();
    onSearch(null, false, false);
  }
  function toggle() {
    if (el.classList.contains("open")) close();
    else open();
  }

  return { el, open, close, toggle, isOpen: () => el.classList.contains("open") };
}
