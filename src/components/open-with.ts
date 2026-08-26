// "Abrir con..." — lista las apps que declaran soportar el mimetype del
// archivo (MimeType= en su .desktop) y deja buscar cualquier otro
// ejecutable no listado.

import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { api } from "../lib/invoke";
import { showContextMenu, type MenuEntry } from "./context-menu";
import type { EntryMeta } from "../lib/types";

export async function showOpenWithMenu(x: number, y: number, entry: EntryMeta) {
  const apps = entry.mime ? await api.listAppsForMime(entry.mime).catch(() => []) : [];

  const menuEntries: MenuEntry[] = apps.map((app) => ({
    type: "item",
    label: app.name,
    // Los íconos reales de apps no son parte del set de IconName (son
    // rutas resueltas dinámicamente) — el menú genérico solo soporta
    // glifos fijos, así que estas entradas van sin ícono puntual.
    onClick: () => api.openWith(app.exec, entry.path).catch((e) => alert(String(e))),
  }));

  if (menuEntries.length > 0) {
    menuEntries.push({ type: "sep" });
  }
  menuEntries.push({
    type: "item",
    label: "Buscar otra aplicación…",
    iconName: "search",
    onClick: async () => {
      const chosen = await openDialog({ multiple: false });
      if (!chosen || Array.isArray(chosen)) return;
      await api.openWithCustomBinary(chosen, entry.path).catch((e) => alert(String(e)));
    },
  });

  showContextMenu(x, y, menuEntries);
}
