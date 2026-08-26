import { getCurrentWindow } from "@tauri-apps/api/window";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { icon } from "../lib/icons";
import { closeTab, getState, newTab, pathLabel, reorderTab, setActiveTab, subscribe, TRASH_VIEW_PATH } from "../lib/store";
import { endDrag, getDraggingPaths, getDraggingTabId, startTabDrag } from "../lib/drag-state";

export function createTabBar(): HTMLElement {
  const el = document.createElement("div");
  el.className = "tab-bar";

  // Si esta ventana se abrió como "pestaña arrancada" de la principal
  // (ver handleTearOut más abajo), le pedimos al backend la ruta que le
  // toca mostrar apenas arranca — se manda por query string en la URL de
  // la nueva ventana (?tab=<ruta codificada>).
  const params = new URLSearchParams(window.location.search);
  const tornOffPath = params.get("tab");

  // Mientras se arrastra una pestaña sobre otra, para saber de qué lado
  // soltarla (antes/después) según la mitad del elemento sobre la que
  // esté el cursor.
  let overTabId: string | null = null;
  let overAfter = false;

  function render() {
    el.innerHTML = "";
    const { tabs, activeTabId } = getState();
    for (const tab of tabs) {
      const tabEl = document.createElement("div");
      tabEl.className = "tab" + (tab.id === activeTabId ? " active" : "");
      if (overTabId === tab.id) tabEl.classList.add(overAfter ? "drop-after" : "drop-before");
      tabEl.title = tab.path;
      tabEl.draggable = true;
      tabEl.dataset.tabId = tab.id;
      const tabIcon = tab.path === TRASH_VIEW_PATH ? "trash2" : "folder";
      tabEl.innerHTML = `${icon(tabIcon, 14)}<span class="name">${pathLabel(tab.path)}</span>`;
      const closeBtn = document.createElement("span");
      closeBtn.className = "icon-btn close-tab";
      closeBtn.style.width = "18px";
      closeBtn.style.height = "18px";
      closeBtn.innerHTML = icon("x", 12);
      closeBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        closeTab(tab.id);
      });
      tabEl.appendChild(closeBtn);
      tabEl.addEventListener("click", () => setActiveTab(tab.id));
      tabEl.addEventListener("mousedown", (e) => {
        if (e.button === 1) {
          e.preventDefault();
          closeTab(tab.id);
        }
      });

      // --- Arrastrar la pestaña: reordenar dentro de la barra, o soltarla
      // fuera de la ventana para que se abra sola en una ventana nueva. ---
      tabEl.addEventListener("dragstart", (e) => {
        startTabDrag(tab.id);
        e.dataTransfer!.effectAllowed = "move";
        e.dataTransfer!.setData("text/plain", tab.id);
      });
      tabEl.addEventListener("dragend", (e) => {
        const draggedId = getDraggingTabId();
        endDrag();
        overTabId = null;
        render();
        if (!draggedId) return;
        // dropEffect "none" = no se soltó sobre un destino válido (ni
        // reordenó ni volvió a caer en la barra). Si además el cursor
        // terminó pegado al borde de la ventana, lo tratamos como que se
        // arrastró hacia afuera → nueva ventana con esa pestaña sola.
        if (e.dataTransfer!.dropEffect === "none" && looksLikeDraggedOutside(e)) {
          tearOutTab(tab.id);
        }
      });

      // Al arrastrar un archivo sobre una pestaña (no otra pestaña), la
      // activa después de un instante para poder soltarlo adentro de esa
      // carpeta sin soltar el mouse.
      let hoverTimer: number | undefined;
      tabEl.addEventListener("dragover", (e) => {
        e.preventDefault();
        const draggingTab = getDraggingTabId();
        if (draggingTab && draggingTab !== tab.id) {
          e.dataTransfer!.dropEffect = "move";
          const rect = tabEl.getBoundingClientRect();
          const after = e.clientX - rect.left > rect.width / 2;
          if (overTabId !== tab.id || overAfter !== after) {
            overTabId = tab.id;
            overAfter = after;
            render();
          }
          return;
        }
        if (getDraggingPaths() && tab.id !== activeTabId) {
          e.dataTransfer!.dropEffect = "move";
          if (hoverTimer === undefined) {
            hoverTimer = window.setTimeout(() => {
              setActiveTab(tab.id);
              hoverTimer = undefined;
            }, 500);
          }
        }
      });
      tabEl.addEventListener("dragleave", () => {
        if (hoverTimer !== undefined) {
          window.clearTimeout(hoverTimer);
          hoverTimer = undefined;
        }
        if (overTabId === tab.id) {
          overTabId = null;
          render();
        }
      });
      tabEl.addEventListener("drop", (e) => {
        e.preventDefault();
        if (hoverTimer !== undefined) {
          window.clearTimeout(hoverTimer);
          hoverTimer = undefined;
        }
        const draggedTabId = getDraggingTabId();
        overTabId = null;
        if (draggedTabId && draggedTabId !== tab.id) {
          reorderTab(draggedTabId, tab.id, overAfter);
        }
        endDrag();
      });

      el.appendChild(tabEl);
    }
    const newBtn = document.createElement("button");
    newBtn.className = "icon-btn new-tab-btn";
    newBtn.title = "Nueva pestaña (Ctrl+T)";
    newBtn.innerHTML = icon("plus", 15);
    newBtn.addEventListener("click", () => newTab());
    el.appendChild(newBtn);
  }

  // Heurística para "se arrastró afuera de la ventana": el navegador
  // limita clientX/clientY al viewport, así que si el drag terminó pegado
  // a un borde (o en 0,0, que es lo que reporta WebKitGTK cuando el
  // cursor ya no está sobre el documento) lo tratamos como "salió".
  function looksLikeDraggedOutside(e: DragEvent): boolean {
    const margin = 3;
    const { innerWidth, innerHeight } = window;
    return (
      e.clientX <= margin ||
      e.clientY <= margin ||
      e.clientX >= innerWidth - margin ||
      e.clientY >= innerHeight - margin
    );
  }

  async function tearOutTab(tabId: string) {
    const tab = getState().tabs.find((t) => t.id === tabId);
    if (!tab || getState().tabs.length < 2) return; // no tiene sentido "arrancar" la única pestaña
    try {
      const label = `torn-${tab.id}`;
      const win = new WebviewWindow(label, {
        url: `index.html?tab=${encodeURIComponent(tab.path)}`,
        title: pathLabel(tab.path) + " — Explorador",
        width: 1000,
        height: 700,
        decorations: false,
      });
      win.once("tauri://error", () => {
        // No se pudo abrir la ventana nueva (p. ej. permisos) — dejamos la
        // pestaña donde estaba en vez de perder la carpeta.
      });
      closeTab(tabId);
    } catch {
      // Si algo falla no perdemos la pestaña original.
    }
  }

  // Si esta ventana nació de un "arrancar pestaña", reemplazamos la
  // pestaña inicial por la ruta pedida.
  if (tornOffPath) {
    const tabs = getState().tabs;
    if (tabs.length === 1) {
      tabs[0].path = tornOffPath;
      tabs[0].history = [tornOffPath];
    }
  }

  // Botón "volver a la ventana principal" — alternativa confiable a
  // arrastrar la pestaña de vuelta (que no es viable con Drag&Drop web
  // normal cruzando ventanas del sistema operativo distintas).
  if (tornOffPath) {
    const reattachBtn = document.createElement("button");
    reattachBtn.className = "icon-btn";
    reattachBtn.title = "Devolver esta pestaña a la ventana principal";
    reattachBtn.innerHTML = icon("panelLeft", 14);
    reattachBtn.style.marginLeft = "4px";
    reattachBtn.addEventListener("click", async () => {
      const mainWin = await WebviewWindow.getByLabel("main");
      if (mainWin) {
        await mainWin.emit("reattach-tab", { path: getState().tabs[0].path });
        await mainWin.setFocus();
      }
      await getCurrentWindow().close();
    });
    el.appendChild(reattachBtn);
  }

  // Bug real (reporte del usuario: "no puedo crear varias pestañas"): esta
  // función nunca estaba suscripta a los cambios de estado — newTab()
  // modificaba el store, pero nada le avisaba a esta barra que tenía que
  // volver a dibujarse, así que la pestaña nueva existía pero no se veía.
  subscribe(render);
  render();
  return el;
}
