import { icon, type IconName } from "../lib/icons";

export type MenuEntry =
  | { type: "item"; label: string; iconName?: IconName; danger?: boolean; onClick: () => void }
  | { type: "submenu"; label: string; iconName?: IconName; getEntries: () => MenuEntry[] | Promise<MenuEntry[]> }
  | { type: "sep" };

// Soporta submenús de verdad (ver "Abrir con…" en open-with.ts) — se abren
// con el mouse encima (después de un instante) O con un clic, pegados al
// costado del ítem, SIN cerrar el menú de atrás. `allMenus[i]` es el menú
// abierto en la profundidad `i`; hover en un hermano del mismo nivel corta
// cualquier submenú más profundo que hubiera quedado abierto, como
// cualquier menú de sistema de verdad.
export function showContextMenu(x: number, y: number, entries: MenuEntry[]) {
  document.querySelectorAll(".context-menu").forEach((el) => el.remove());
  const allMenus: HTMLElement[] = [];
  let hoverTimer: number | undefined;

  function closeAll() {
    window.clearTimeout(hoverTimer);
    for (const m of allMenus) m.remove();
    allMenus.length = 0;
    document.removeEventListener("mousedown", onOutside);
    document.removeEventListener("keydown", onKey);
  }
  function onOutside(e: MouseEvent) {
    if (allMenus.some((m) => m.contains(e.target as Node))) return;
    closeAll();
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") closeAll();
  }

  function truncateTo(depth: number) {
    while (allMenus.length > depth) {
      allMenus.pop()!.remove();
    }
  }

  async function openSubmenuFor(entry: Extract<MenuEntry, { type: "submenu" }>, anchorBtn: HTMLElement, depth: number) {
    const subEntries = await entry.getEntries();
    // Por si en el medio de la espera (async) el usuario ya cerró todo o
    // se movió a otro ítem del mismo nivel.
    if (allMenus.length < depth) return;
    truncateTo(depth);
    const rect = anchorBtn.getBoundingClientRect();
    renderMenu(subEntries, rect.right - 2, rect.top - 4, depth);
  }

  function renderMenu(menuEntries: MenuEntry[], mx: number, my: number, depth: number) {
    const menu = document.createElement("div");
    menu.className = "context-menu";
    for (const entry of menuEntries) {
      if (entry.type === "sep") {
        const sep = document.createElement("div");
        sep.className = "menu-sep";
        menu.appendChild(sep);
        continue;
      }
      const btn = document.createElement("button");
      btn.className = "menu-item" + (entry.type === "item" && entry.danger ? " danger" : "");
      const trailing = entry.type === "submenu" ? `<span class="menu-chevron">${icon("chevronRight", 13)}</span>` : "";
      btn.innerHTML = `${entry.iconName ? icon(entry.iconName, 15) : ""}<span class="menu-label">${entry.label}</span>${trailing}`;

      if (entry.type === "item") {
        btn.addEventListener("mouseenter", () => {
          window.clearTimeout(hoverTimer);
          truncateTo(depth + 1);
        });
        btn.addEventListener("click", () => {
          closeAll();
          entry.onClick();
        });
      } else {
        btn.addEventListener("mouseenter", () => {
          window.clearTimeout(hoverTimer);
          truncateTo(depth + 1);
          hoverTimer = window.setTimeout(() => openSubmenuFor(entry, btn, depth + 1), 150);
        });
        btn.addEventListener("click", (e) => {
          e.stopPropagation();
          window.clearTimeout(hoverTimer);
          openSubmenuFor(entry, btn, depth + 1);
        });
      }
      menu.appendChild(btn);
    }
    document.body.appendChild(menu);
    allMenus[depth] = menu;
    allMenus.length = depth + 1;

    // Reubica si se sale de la ventana — un submenú que no entra a la
    // derecha se abre para la izquierda del ítem que lo disparó en vez de
    // cortarse contra el borde.
    const rect = menu.getBoundingClientRect();
    let left = mx;
    let top = my;
    if (left + rect.width > window.innerWidth) {
      left = depth > 0 ? mx - rect.width - 4 : window.innerWidth - rect.width - 6;
    }
    if (top + rect.height > window.innerHeight) top = window.innerHeight - rect.height - 6;
    menu.style.left = `${Math.max(4, left)}px`;
    menu.style.top = `${Math.max(4, top)}px`;
  }

  renderMenu(entries, x, y, 0);
  setTimeout(() => {
    document.addEventListener("mousedown", onOutside);
    document.addEventListener("keydown", onKey);
  }, 0);
}
