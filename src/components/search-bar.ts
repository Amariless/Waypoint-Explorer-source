// Barra de búsqueda animada — vive pegada al fondo del panel principal
// (ver .search-bar en global.css, con transition sobre "bottom") y se
// abre/cierra con el ícono de lupa de la barra de herramientas o Ctrl+F.
// Reemplaza a la caja de búsqueda fija de siempre: deja la barra de
// direcciones respirar y separa "buscar" de "navegar".

import { icon } from "../lib/icons";

export interface SearchBarHandle {
  el: HTMLElement;
  open: () => void;
  close: () => void;
  toggle: () => void;
  isOpen: () => boolean;
}

export function createSearchBar(onSearch: (query: string | null, searchContent: boolean) => void): SearchBarHandle {
  const el = document.createElement("div");
  el.className = "search-bar";

  el.innerHTML = icon("search", 15);

  const input = document.createElement("input");
  input.placeholder = "Buscar en esta carpeta y sus subcarpetas…";
  el.appendChild(input);

  const filterSelect = document.createElement("select");
  filterSelect.title = "Qué buscar";
  filterSelect.innerHTML = `
    <option value="name">Por nombre</option>
    <option value="content">Nombre y contenido</option>
  `;
  el.appendChild(filterSelect);

  const closeBtn = document.createElement("button");
  closeBtn.className = "icon-btn";
  closeBtn.title = "Cerrar búsqueda (Esc)";
  closeBtn.innerHTML = icon("x", 15);
  el.appendChild(closeBtn);

  let searchTimer: number | undefined;
  function fireSearch() {
    window.clearTimeout(searchTimer);
    const q = input.value.trim();
    searchTimer = window.setTimeout(() => onSearch(q || null, filterSelect.value === "content"), 250);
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
    onSearch(null, false);
  }
  function toggle() {
    if (el.classList.contains("open")) close();
    else open();
  }

  return { el, open, close, toggle, isOpen: () => el.classList.contains("open") };
}
