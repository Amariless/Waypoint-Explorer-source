import { icon, type IconName } from "../lib/icons";

export type MenuEntry =
  | { type: "item"; label: string; iconName?: IconName; danger?: boolean; onClick: () => void }
  | { type: "sep" };

export function showContextMenu(x: number, y: number, entries: MenuEntry[]) {
  document.querySelectorAll(".context-menu").forEach((el) => el.remove());

  const menu = document.createElement("div");
  menu.className = "context-menu";
  for (const entry of entries) {
    if (entry.type === "sep") {
      const sep = document.createElement("div");
      sep.className = "menu-sep";
      menu.appendChild(sep);
      continue;
    }
    const btn = document.createElement("button");
    btn.className = "menu-item" + (entry.danger ? " danger" : "");
    btn.innerHTML = `${entry.iconName ? icon(entry.iconName, 15) : ""}<span>${entry.label}</span>`;
    btn.addEventListener("click", () => {
      close();
      entry.onClick();
    });
    menu.appendChild(btn);
  }
  document.body.appendChild(menu);

  // Reubica si se sale de la ventana.
  const rect = menu.getBoundingClientRect();
  let left = x;
  let top = y;
  if (left + rect.width > window.innerWidth) left = window.innerWidth - rect.width - 6;
  if (top + rect.height > window.innerHeight) top = window.innerHeight - rect.height - 6;
  menu.style.left = `${Math.max(4, left)}px`;
  menu.style.top = `${Math.max(4, top)}px`;

  function close() {
    menu.remove();
    document.removeEventListener("mousedown", onOutside);
    document.removeEventListener("keydown", onKey);
  }
  function onOutside(e: MouseEvent) {
    if (!menu.contains(e.target as Node)) close();
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") close();
  }
  setTimeout(() => {
    document.addEventListener("mousedown", onOutside);
    document.addEventListener("keydown", onKey);
  }, 0);
}
