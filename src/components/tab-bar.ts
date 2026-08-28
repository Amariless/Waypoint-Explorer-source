import { getCurrentWindow } from "@tauri-apps/api/window";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { icon } from "../lib/icons";
import { closeTab, getState, newTab, pathLabel, reorderTab, setActiveTab, subscribe, TRASH_VIEW_PATH } from "../lib/store";
import { dragHasFiles } from "../lib/drag-state";

export function createTabBar(): HTMLElement {
  const el = document.createElement("div");
  el.className = "tab-bar";

  // Si esta ventana se abrió como "pestaña arrancada" de la principal (ver
  // tearOutTabImmediate más abajo), la ruta que le toca mostrar apenas
  // arranca viaja por query string en la URL de la ventana nueva
  // (?tab=<ruta codificada>).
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
          return;
        }
        if (e.button === 0 && !(e.target as HTMLElement).closest(".close-tab")) {
          beginTabDrag(e, tab.id);
        }
      });

      // Al arrastrar un ARCHIVO (no una pestaña — eso ahora es arrastre a
      // mano, ver beginTabDrag) sobre esta pestaña, la activa después de un
      // instante para poder soltarlo adentro de esa carpeta sin soltar el
      // mouse.
      let hoverTimer: number | undefined;
      tabEl.addEventListener("dragover", (e) => {
        if (!dragHasFiles(e) || tab.id === activeTabId) return;
        e.preventDefault();
        e.dataTransfer!.dropEffect = "move";
        if (hoverTimer === undefined) {
          hoverTimer = window.setTimeout(() => {
            setActiveTab(tab.id);
            hoverTimer = undefined;
          }, 500);
        }
      });
      tabEl.addEventListener("dragleave", () => {
        if (hoverTimer !== undefined) {
          window.clearTimeout(hoverTimer);
          hoverTimer = undefined;
        }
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

  // --- Arrastrar una pestaña A MANO (mousedown/mousemove/mouseup, no Drag
  // & Drop nativo del navegador) ---
  //
  // Por qué no HTML5 draggable: con eso, "arrancar" la pestaña recién se
  // sabía en el evento "dragend" — es decir, DESPUÉS de soltar el botón.
  // Reporte real: "no se ve de inmediato, hay que soltarlo, lo que esconde
  // la ventana original y luego sale". Siguiendo el mouse a mano se puede
  // reaccionar en el momento justo en que el cursor cruza el borde de la
  // ventana, todavía con el botón apretado, y ahí:
  //   1. crear la ventana nueva ya mismo,
  //   2. pedirle a Tauri `startDragging()` sobre ESA ventana — que es la
  //      forma real de "seguir moviendo una ventana con el mouse" (la
  //      misma que usa el arrastre de la barra de título), entregándole el
  //      control al gestor de ventanas de KWin, así que de ahí en más se
  //      mueve pegada al cursor de verdad, sin que este código tenga que
  //      simularlo a mano.
  // Reordenar (sin cruzar el borde) sigue funcionando con el mismo gesto,
  // comparando la posición contra cada pestaña mientras el mouse se mueve.
  function beginTabDrag(downEvent: MouseEvent, tabId: string) {
    const startX = downEvent.clientX;
    const startY = downEvent.clientY;
    let moved = false;
    let tornOut = false;

    function onMove(e: MouseEvent) {
      if (tornOut) return;
      if (!moved) {
        if (Math.abs(e.clientX - startX) < 4 && Math.abs(e.clientY - startY) < 4) return;
        moved = true;
      }

      const barRect = el.getBoundingClientRect();
      // Margen generoso: recién se considera "afuera" bien lejos de la
      // barra (no apenas 1px arriba/abajo), para no arrancar una pestaña
      // sin querer al reordenar con el mouse un poco tembloroso.
      const outside =
        e.clientY < barRect.top - 30 ||
        e.clientY > barRect.bottom + 30 ||
        e.clientX < barRect.left - 60 ||
        e.clientX > barRect.right + 60;

      if (outside) {
        tornOut = true;
        // Seguimos escuchando el mouseup UN INSTANTE más (por eso no se
        // llama `cleanup()` acá todavía) — bug real reportado ("no puedo
        // interactuar con nada hasta cerrar la ventana nueva"): crear la
        // ventana es async, y si para cuando termina el botón YA se
        // soltó, pedirle igual `startDragging()` arranca un movimiento
        // interactivo en KWin que nunca recibe el mouseup que lo
        // terminaría — queda "pegado" moviéndose con el cursor y se come
        // los clics de cualquier otra ventana hasta que se cierra.
        const releaseToken = { released: false };
        const markReleased = () => {
          releaseToken.released = true;
        };
        window.addEventListener("mouseup", markReleased, { once: true });
        cleanup();
        tearOutTabImmediate(tabId, e.screenX, e.screenY, releaseToken).finally(() => {
          window.removeEventListener("mouseup", markReleased);
        });
        return;
      }

      // Reordenar: qué pestaña hay bajo el cursor, y de qué lado.
      overTabId = null;
      for (const otherEl of el.querySelectorAll<HTMLElement>(".tab")) {
        const otherId = otherEl.dataset.tabId;
        if (!otherId || otherId === tabId) continue;
        const rect = otherEl.getBoundingClientRect();
        if (e.clientX >= rect.left && e.clientX <= rect.right) {
          overTabId = otherId;
          overAfter = e.clientX - rect.left > rect.width / 2;
          break;
        }
      }
      render();
    }

    function onUp() {
      if (!tornOut && moved && overTabId) {
        reorderTab(tabId, overTabId, overAfter);
      }
      cleanup();
    }

    function cleanup() {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      overTabId = null;
      render();
    }

    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }

  async function tearOutTabImmediate(tabId: string, screenX: number, screenY: number, releaseToken: { released: boolean }) {
    if (getState().tabs.length < 2) return; // no tiene sentido "arrancar" la única pestaña
    const tab = getState().tabs.find((t) => t.id === tabId);
    if (!tab) return;
    try {
      const label = `torn-${tab.id}-${Date.now().toString(36)}`;
      const win = new WebviewWindow(label, {
        url: `index.html?tab=${encodeURIComponent(tab.path)}`,
        title: pathLabel(tab.path) + " — Explorador",
        width: 1000,
        height: 700,
        decorations: false,
        x: Math.max(0, Math.round(screenX - 80)),
        y: Math.max(0, Math.round(screenY - 16)),
      });
      win.once("tauri://created", () => {
        // Recién ahora la sacamos de esta ventana — si la creación hubiera
        // fallado, mejor dejarla donde estaba que perder la carpeta.
        closeTab(tabId);
        // Solo le pedimos a KWin que la siga moviendo si el botón del
        // mouse TODAVÍA está apretado — si ya se soltó mientras la ventana
        // se creaba, queda quieta donde apareció en vez de arrancar un
        // arrastre que nunca se va a terminar de soltar (ver el comentario
        // grande en beginTabDrag).
        if (!releaseToken.released) {
          win.startDragging().catch(() => {});
        }
      });
      win.once("tauri://error", () => {
        // No se pudo abrir la ventana nueva (p. ej. permisos) — no se toca
        // la pestaña original.
      });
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
