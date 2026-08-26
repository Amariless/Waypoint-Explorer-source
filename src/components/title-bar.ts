// Barra de título propia — la ventana corre con decorations:false (ver
// tauri.conf.json), así que el arrastre y los botones de minimizar/
// maximizar/cerrar los armamos acá a mano. El título del medio se adapta
// sola a la carpeta que esté abierta en la pestaña activa (nombre corto vía
// store.pathLabel — "Inicio"/"Papelera"/nombre de carpeta).

import { getCurrentWindow } from "@tauri-apps/api/window";
import { icon, type IconName } from "../lib/icons";
import { activeTab, getState, pathLabel, setViewMode, subscribe, toggleShowHidden, toggleSimpleMode, TRASH_VIEW_PATH } from "../lib/store";
import { env } from "../lib/env";
import { showContextMenu } from "./context-menu";
import { showRulesManager } from "./rules-manager";
import { showAppsManager } from "./apps-manager";
import { showDevUpdaterDialog } from "./dev-updater-dialog";
import { showDuplicatesDialog } from "./duplicates-dialog";
import { showGeneralSettingsDialog } from "./general-settings-dialog";
import { showDiskUsageDialog } from "./disk-usage-dialog";

export function createTitleBar(): HTMLElement {
  const win = getCurrentWindow();
  const el = document.createElement("div");
  el.className = "title-bar";

  function mkActionBtn(name: IconName, tooltip: string, onClick: () => void): HTMLButtonElement {
    const btn = document.createElement("button");
    btn.className = "icon-btn";
    btn.title = tooltip;
    btn.innerHTML = icon(name, 16);
    btn.addEventListener("click", onClick);
    return btn;
  }

  function mkWinBtn(name: IconName, tooltip: string, onClick: () => void): HTMLButtonElement {
    const btn = document.createElement("button");
    btn.className = "window-btn";
    btn.title = tooltip;
    btn.innerHTML = icon(name, 14);
    btn.addEventListener("click", onClick);
    return btn;
  }

  const appIcon = document.createElement("span");
  appIcon.className = "title-bar-app-icon";
  appIcon.style.color = "var(--accent)";
  appIcon.innerHTML = icon("folder", 17);

  const title = document.createElement("span");
  title.className = "title-bar-title";

  const drag = document.createElement("div");
  drag.className = "title-bar-drag";
  drag.setAttribute("data-tauri-drag-region", "");
  drag.addEventListener("dblclick", () => win.toggleMaximize());

  const actions = document.createElement("div");
  actions.className = "title-bar-actions";

  const hiddenBtn = mkActionBtn("eye", "Mostrar ocultos (Ctrl+H)", () => toggleShowHidden());
  const simpleBtn = mkActionBtn("layers", "Vista simple: declutter en todas las carpetas", () => toggleSimpleMode());
  const viewBtn = mkActionBtn("grid2x2", "Cambiar vista", () => {
    const mode = activeTab().viewMode;
    setViewMode(mode === "grid" ? "list" : "grid");
  });
  const settingsBtn = mkActionBtn("settings", "Preferencias", () => {
    const rect = settingsBtn.getBoundingClientRect();
    showContextMenu(rect.left, rect.bottom + 4, [
      { type: "item", label: "Reglas de relación entre archivos", iconName: "link2", onClick: () => showRulesManager() },
      { type: "item", label: "Aplicaciones instaladas (renombrar)", iconName: "appWindow", onClick: () => showAppsManager() },
      { type: "item", label: "Buscar archivos duplicados…", iconName: "layoutTable", onClick: () => showDuplicatesDialog() },
      {
        type: "item",
        label: "Analizar espacio en disco…",
        iconName: "hardDrive",
        onClick: () => {
          const path = activeTab().path;
          showDiskUsageDialog(path === TRASH_VIEW_PATH ? env.home : path);
        },
      },
      { type: "sep" },
      { type: "item", label: "Preferencias generales (atajo, explorador predeterminado)…", iconName: "slidersHorizontal", onClick: () => showGeneralSettingsDialog() },
      { type: "item", label: "Actualizar desde desarrollo…", iconName: "refreshCw", onClick: () => showDevUpdaterDialog() },
    ]);
  });
  actions.append(hiddenBtn, simpleBtn, viewBtn, settingsBtn);

  const windowControls = document.createElement("div");
  windowControls.className = "window-controls";
  const minBtn = mkWinBtn("minus", "Minimizar", () => win.minimize());
  const maxBtn = mkWinBtn("square", "Maximizar / restaurar", () => win.toggleMaximize());
  const closeBtn = mkWinBtn("x", "Cerrar", () => win.close());
  closeBtn.classList.add("close-btn");
  windowControls.append(minBtn, maxBtn, closeBtn);

  el.append(appIcon, title, drag, actions, windowControls);

  function render() {
    const label = pathLabel(activeTab().path);
    title.textContent = label;
    win.setTitle(`${label} — Explorador`).catch(() => {});
    hiddenBtn.classList.toggle("active", getState().showHidden);
    simpleBtn.classList.toggle("active", getState().simpleMode);
    const mode = activeTab().viewMode;
    viewBtn.innerHTML = icon(mode === "grid" ? "grid2x2" : "list", 16);
    viewBtn.title = mode === "grid" ? "Vista en cuadrícula (clic para lista)" : "Vista en lista (clic para cuadrícula)";
  }

  subscribe(render);
  render();
  return el;
}
