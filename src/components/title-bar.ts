// Barra de título propia — la ventana corre con decorations:false (ver
// tauri.conf.json), así que el arrastre y los botones de minimizar/
// maximizar/cerrar los armamos acá a mano. El título del medio se adapta
// sola a la carpeta que esté abierta en la pestaña activa (nombre corto vía
// store.pathLabel — "Inicio"/"Papelera"/nombre de carpeta).

import { getCurrentWindow } from "@tauri-apps/api/window";
import { icon, type IconName } from "../lib/icons";
import { api } from "../lib/invoke";
import { activeTab, getState, pathLabel, setViewMode, subscribe, toggleShowHidden, toggleSimpleMode } from "../lib/store";
import { closeContextMenu, showContextMenu } from "./context-menu";
import { showRulesManager } from "./rules-manager";
import { showAppsManager } from "./apps-manager";
import { showDevUpdaterDialog } from "./dev-updater-dialog";
import { showDuplicatesDialog } from "./duplicates-dialog";
import { showGeneralSettingsDialog } from "./general-settings-dialog";
import { showAppearanceSettingsDialog } from "./appearance-settings-dialog";
import { showDiskUsageDialog } from "./disk-usage-dialog";

export function createTitleBar(tabBarEl: HTMLElement): HTMLElement {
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

  // Las pestañas ahora viven directamente en la barra de título (a pedido:
  // "que las pestañas hagan parte de la barra de título") — el espacio que
  // antes ocupaba el texto del título se lo queda esto, y lo que sobra a la
  // derecha de la última pestaña sigue siendo zona de arrastre de ventana.
  tabBarEl.classList.add("title-bar-tabs");

  const drag = document.createElement("div");
  drag.className = "title-bar-drag";
  drag.setAttribute("data-tauri-drag-region", "");
  drag.addEventListener("dblclick", () => win.toggleMaximize());
  // Bug real reportado: clic en la barra de título (esta franja de
  // arrastre) no cerraba el menú de "⋮"/Preferencias que hubiera quedado
  // abierto. `data-tauri-drag-region` le entrega el gesto al gestor de
  // ventanas para el arrastre y closeContextMenu, poniendo mousedown en vez
  // de click, alcanza a correr antes de que eso pase.
  drag.addEventListener("mousedown", () => closeContextMenu());

  const actions = document.createElement("div");
  actions.className = "title-bar-actions";

  // Los tres toggles de "cómo se ve la carpeta" (ocultos/vista simple/
  // grilla-lista) escondidos atrás de un solo botón de "⋮" — a pedido,
  // para no tener tres íconos sueltos compitiendo por espacio en la barra
  // de título. El check (✓) en el label es el mismo truco que ya usa
  // apps-manager.ts para "marcar" una opción activa dentro de un menú.
  const viewMenuBtn = mkActionBtn("moreVertical", "Opciones de vista", () => {
    const rect = viewMenuBtn.getBoundingClientRect();
    const { showHidden, simpleMode } = getState();
    const mode = activeTab().viewMode;
    showContextMenu(rect.left, rect.bottom + 4, [
      {
        type: "item",
        label: (showHidden ? "✓ " : "") + "Mostrar ocultos (Ctrl+H)",
        iconName: "eye",
        onClick: () => toggleShowHidden(),
      },
      {
        type: "item",
        label: (simpleMode ? "✓ " : "") + "Vista simple",
        iconName: "layers",
        onClick: () => toggleSimpleMode(),
      },
      { type: "sep" },
      {
        type: "item",
        label: (mode === "grid" ? "✓ " : "") + "Cuadrícula",
        iconName: "grid2x2",
        onClick: () => setViewMode("grid"),
      },
      {
        type: "item",
        label: (mode === "list" ? "✓ " : "") + "Lista",
        iconName: "list",
        onClick: () => setViewMode("list"),
      },
    ], viewMenuBtn);
  });
  const settingsBtn = mkActionBtn("settings", "Preferencias", () => {
    const rect = settingsBtn.getBoundingClientRect();
    showContextMenu(rect.left, rect.bottom + 4, [
      { type: "item", label: "Reglas de relación entre archivos", iconName: "link2", onClick: () => showRulesManager() },
      { type: "item", label: "Aplicaciones instaladas (renombrar)", iconName: "appWindow", onClick: () => showAppsManager() },
      { type: "item", label: "Buscar archivos duplicados…", iconName: "layoutTable", onClick: () => showDuplicatesDialog() },
      { type: "item", label: "Analizar espacio en disco…", iconName: "hardDrive", onClick: () => showDiskUsageDialog() },
      { type: "sep" },
      { type: "item", label: "Apariencia (tema, íconos de carpetas)…", iconName: "image", onClick: () => showAppearanceSettingsDialog() },
      { type: "item", label: "Preferencias generales (atajo, explorador predeterminado)…", iconName: "slidersHorizontal", onClick: () => showGeneralSettingsDialog() },
      { type: "item", label: "Actualizar desde desarrollo…", iconName: "refreshCw", onClick: () => showDevUpdaterDialog() },
    ], settingsBtn);
  });
  actions.append(viewMenuBtn, settingsBtn);

  const windowControls = document.createElement("div");
  windowControls.className = "window-controls";
  const minBtn = mkWinBtn("minus", "Minimizar", () => win.minimize());
  const maxBtn = mkWinBtn("square", "Maximizar / restaurar", () => win.toggleMaximize());
  const closeBtn = mkWinBtn("x", "Cerrar", () => win.close());
  closeBtn.classList.add("close-btn");
  windowControls.append(minBtn, maxBtn, closeBtn);

  el.append(appIcon, tabBarEl, drag, actions, windowControls);

  // Íconos REALES del tema de KDE para los controles de ventana en vez de
  // los glifos lucide genéricos — "window-minimize"/"window-maximize"/
  // "window-close" son justo los nombres que usa la decoración nativa de
  // KWin. Se resuelven async y reemplazan el glifo inicial si el tema los
  // tiene (si no, se queda con lucide — nunca se rompe por esto).
  async function upgradeWinIcon(btn: HTMLButtonElement, themeName: string) {
    const resolved =
      (await api.resolveIcon(themeName, 16).catch(() => null)) ??
      (await api.resolveIcon(`${themeName}-symbolic`, 16).catch(() => null));
    if (!resolved) return;
    // data: URL directo (no convertFileSrc) — ver el comentario grande en
    // icon_resolve.rs sobre el bug del protocolo asset:// con rutas de
    // /usr/share/icons.
    const dataUrl = await api.readIconDataUrl(resolved).catch(() => null);
    if (!dataUrl) return;
    // Como MÁSCARA CSS (background-color: currentColor recortado con la
    // forma del ícono), no como <img> — bug real reportado: metido como
    // <img> el glifo se veía SOLO al pasar el mouse, porque el ícono del
    // tema tiene su propio color fijo (oscuro) que contra el fondo oscuro
    // de la barra de título es casi invisible hasta que el :hover cambia
    // el FONDO detrás suyo. Con máscara, el glifo hereda `color` (el mismo
    // var(--text-dim)/var(--text) que ya usaban los glifos lucide de
    // siempre) y se ve igual de bien en cualquier tema claro u oscuro.
    btn.innerHTML = `<span class="win-icon-mask" style="-webkit-mask-image:url('${dataUrl}');mask-image:url('${dataUrl}')"></span>`;
  }
  upgradeWinIcon(minBtn, "window-minimize");
  upgradeWinIcon(maxBtn, "window-maximize");
  upgradeWinIcon(closeBtn, "window-close");

  function render() {
    const label = pathLabel(activeTab().path);
    win.setTitle(`${label} — Explorador`).catch(() => {});
    viewMenuBtn.classList.toggle("active", getState().showHidden || getState().simpleMode);
  }

  subscribe(render);
  render();
  return el;
}
