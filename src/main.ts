import { homeDir } from "@tauri-apps/api/path";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invalidateListing } from "./lib/dir-cache";
import { initTheme } from "./lib/theme";
import { setHome, setInstalledGroups, setUserDirs } from "./lib/env";
import { api, onDirChanged, onOpenPathRequested } from "./lib/invoke";
import {
  activeTab,
  closeTab,
  getState,
  goBack,
  goForward,
  initHome,
  navigateTo,
  newTab,
  setClipboard,
  setSelection,
  subscribe,
  toggleShowHidden,
  toggleSplitView,
  TRASH_VIEW_PATH,
} from "./lib/store";
import { createSidebar } from "./components/sidebar";
import { createTabBar } from "./components/tab-bar";
import { createTitleBar } from "./components/title-bar";
import { createToolbar } from "./components/toolbar";
import { createSearchBar } from "./components/search-bar";
import { createFileView } from "./components/file-grid";
import { confirmDialog } from "./components/dialogs";
import { showPreview } from "./components/preview-modal";

async function main() {
  // Todo esto se resuelve ANTES de armar la UI: home real, carpetas
  // especiales (para los íconos de Descargas/Imágenes/etc y el acceso
  // rápido de la barra lateral) y las apps/juegos detectados para la
  // sección de "vista simple" — así ningún componente arranca con datos a
  // medias ni tiene que re-pintarse solo cuando llegan.
  const [home, userDirs, simple] = await Promise.all([homeDir(), api.getUserDirs(), api.getSimpleView().catch(() => null)]);
  setHome(home);
  setUserDirs(userDirs);
  if (simple) setInstalledGroups(simple.installed);
  initHome(home);

  const app = document.getElementById("app")!;

  const layout = document.createElement("div");
  layout.className = "layout";

  const sidebar = createSidebar() as HTMLElement & { refreshSidebar: () => void };
  const fileView = createFileView(() => sidebar.refreshSidebar());

  const mainPanel = document.createElement("div");
  mainPanel.className = "main-panel";

  const tabBar = createTabBar();
  const titleBar = createTitleBar(tabBar);
  const searchBar = createSearchBar((q, content, wholeDevice) => fileView.search(q, content, wholeDevice));
  const toolbar = createToolbar({
    onToggleSearch: () => searchBar.toggle(),
    onToggleSplit: () => toggleSplitView(),
    isSplit: () => getState().splitView,
    onRefresh: () => fileView.refresh(),
  });

  // --- Pantalla dividida: un segundo panel con su propia navegación (ver
  // toggleSplitView/secondaryTab en store.ts). El panel principal (arriba)
  // vive siempre; el secundario se crea/destruye recién cuando se prende/
  // apaga el toggle — así el 99% del tiempo (sin split) esto no hace nada
  // de más. ---
  const contentRow = document.createElement("div");
  contentRow.className = "content-row";

  const primaryPane = document.createElement("div");
  primaryPane.className = "pane";
  primaryPane.appendChild(toolbar);
  // Pegada debajo de la barra de direcciones, ANTES del contenido — a
  // pedido, ya no es una barra flotante abajo de la ventana.
  primaryPane.appendChild(searchBar.el);
  primaryPane.appendChild(fileView.el);
  contentRow.appendChild(primaryPane);

  mainPanel.appendChild(contentRow);

  let secondary: { pane: HTMLElement; fileView: ReturnType<typeof createFileView> } | null = null;
  function syncSplit() {
    const st = getState();
    if (st.splitView && st.secondaryTab && !secondary) {
      const getSecondaryTab = () => getState().secondaryTab ?? activeTab();
      const pane = document.createElement("div");
      pane.className = "pane pane-secondary";
      const sv = createFileView(() => sidebar.refreshSidebar(), getSecondaryTab);
      const tb = createToolbar({ onRefresh: () => sv.refresh(), getTab: getSecondaryTab });
      pane.appendChild(tb);
      pane.appendChild(sv.el);
      contentRow.appendChild(pane);
      secondary = { pane, fileView: sv };
      sv.refresh();
    } else if ((!st.splitView || !st.secondaryTab) && secondary) {
      secondary.pane.remove();
      secondary = null;
    }
  }
  subscribe(syncSplit);

  layout.appendChild(sidebar);
  layout.appendChild(mainPanel);

  app.appendChild(titleBar);
  app.appendChild(layout);

  fileView.refresh();

  // --- Auto-refresh: observa la carpeta actual y recarga cuando algo
  // cambia desde afuera de la app (una descarga que termina, etc). ---
  let watchedPath: string | null = null;
  async function syncWatch() {
    const path = activeTab().path;
    const isReal = path !== TRASH_VIEW_PATH;
    if (!isReal) {
      if (watchedPath) {
        await api.unwatchDir();
        watchedPath = null;
      }
      return;
    }
    if (path !== watchedPath) {
      watchedPath = path;
      await api.watchDir(path).catch(() => {});
    }
  }
  subscribe(syncWatch);
  syncWatch();

  onDirChanged((path) => {
    // Se invalida siempre (no solo si es la pestaña activa) — si no, un
    // panel secundario de pantalla dividida parado en esa misma carpeta
    // (o una pestaña de fondo) se quedaría mostrando la caché vieja la
    // próxima vez que se la vuelva a mirar.
    invalidateListing(path);
    if (activeTab().path === path) fileView.refresh();
  });

  // Solo la ventana principal escucha esto — una pestaña "arrancada" a su
  // propia ventana lo emite justo antes de cerrarse para volver a pegarse
  // acá (ver tab-bar.ts, botón "Devolver a la ventana principal").
  if (getCurrentWindow().label === "main") {
    getCurrentWindow().listen<{ path: string }>("reattach-tab", (e) => {
      newTab(e.payload.path);
    });
  }

  // Carpeta abierta desde el escritorio / "abrir con" / segunda instancia:
  // la primera vez reusa la pestaña inicial (todavía en el home, sin
  // navegar), de ahí en más abre una pestaña nueva por cada pedido.
  let firstOpenRequestHandled = false;
  onOpenPathRequested((path) => {
    if (!firstOpenRequestHandled && getState().tabs.length === 1 && activeTab().historyIndex === 0) {
      firstOpenRequestHandled = true;
      navigateTo(path);
    } else {
      firstOpenRequestHandled = true;
      newTab(path);
    }
  });

  // Botones laterales del mouse (atrás/adelante) — button 3/4 es el
  // código estándar para esos botones "extra" en la mayoría de los mouse.
  document.addEventListener("mouseup", (e) => {
    if (e.button === 3) goBack();
    else if (e.button === 4) goForward();
  });

  // --- Atajos de teclado ---
  document.addEventListener("keydown", async (e) => {
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.key === "t") {
      e.preventDefault();
      newTab();
    } else if (mod && e.key === "f") {
      e.preventDefault();
      searchBar.toggle();
    } else if (mod && e.key === "w") {
      e.preventDefault();
      closeTab(activeTab().id);
    } else if (mod && e.key.toLowerCase() === "h") {
      e.preventDefault();
      toggleShowHidden();
    } else if (mod && e.key === "c") {
      const sel = activeTab().selection;
      if (sel.length) setClipboard({ mode: "copy", paths: sel });
    } else if (mod && e.key === "x") {
      const sel = activeTab().selection;
      if (sel.length) setClipboard({ mode: "cut", paths: sel });
    } else if (mod && e.key === "v") {
      fileView.pasteHere();
    } else if (mod && e.key === "a") {
      const path = activeTab().path;
      if (path !== TRASH_VIEW_PATH) {
        e.preventDefault();
        const all = Array.from(fileView.el.querySelectorAll<HTMLElement>("[data-path]")).map((n) => n.dataset.path!);
        setSelection(all);
      }
    } else if (e.altKey && e.key === "ArrowLeft") {
      goBack();
    } else if (e.altKey && e.key === "ArrowRight") {
      goForward();
    } else if (e.key === "F2") {
      fileView.renameSelected();
    } else if (e.key === "F5") {
      fileView.refresh();
    } else if (e.key === "Delete") {
      const sel = activeTab().selection;
      if (sel.length === 0) return;
      const ok = await confirmDialog({
        title: "Eliminar",
        message: `${sel.length} ítem(s) van a la papelera. ¿Continuar?`,
        confirmLabel: "Eliminar",
        danger: true,
      });
      if (ok) {
        await api.deleteToTrash(sel).catch((err) => alert(String(err)));
        fileView.refresh();
      }
    } else if (e.key === "Escape") {
      if (searchBar.isOpen()) searchBar.close();
      setSelection([]);
    } else if (e.key === " ") {
      const target = e.target as HTMLElement;
      if (target.tagName === "INPUT" || target.tagName === "TEXTAREA") return;
      const sel = activeTab().selection;
      if (sel.length !== 1) return;
      e.preventDefault();
      const node = fileView.el.querySelector<HTMLElement>(`[data-path="${CSS.escape(sel[0])}"]`);
      if (node) {
        const path = sel[0];
        const entries = await api.listDir(activeTab().path).catch(() => []);
        const entry = entries.find((en) => en.path === path);
        if (entry && !entry.is_dir) showPreview(entry);
      }
    }
  });
}

// Antes de main() (que tiene awaits) — así no hay ni un instante con el
// tema por defecto antes de aplicar el que el usuario haya elegido.
initTheme();
main();
