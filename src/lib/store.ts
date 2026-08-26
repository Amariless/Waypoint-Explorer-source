// Estado central de la app — sin framework, pub/sub a mano (mismo patrón
// que store.ts en Sonora): un objeto mutable + listeners que se llaman
// entero en cada cambio. Simple porque la app entera cabe en una sola
// pantalla, no hace falta nada más fino.

import { env } from "./env";
import { baseName } from "./format";

export const TRASH_VIEW_PATH = "explorador://papelera";

export type ViewMode = "grid" | "list";

export interface Tab {
  id: string;
  path: string;
  history: string[];
  historyIndex: number;
  selection: string[]; // paths seleccionados en esta pestaña
  viewMode: ViewMode;
}

export interface ClipboardState {
  mode: "copy" | "cut";
  paths: string[];
}

interface AppState {
  tabs: Tab[];
  activeTabId: string;
  showHidden: boolean;
  simpleMode: boolean;
  gridIconSize: number; // ancho mínimo de columna en .grid-view, px
  clipboard: ClipboardState | null;
}

const LS_SHOW_HIDDEN = "explorador:showHidden";
const LS_SIMPLE_MODE = "explorador:simpleMode";
const LS_ICON_SIZE = "explorador:gridIconSize";

export const MIN_GRID_ICON_SIZE = 64;
export const MAX_GRID_ICON_SIZE = 176;
const DEFAULT_GRID_ICON_SIZE = 96;

function makeTab(path: string): Tab {
  return {
    id: crypto.randomUUID(),
    path,
    history: [path],
    historyIndex: 0,
    selection: [],
    viewMode: "grid",
  };
}

const state: AppState = {
  tabs: [makeTab("/")],
  activeTabId: "",
  showHidden: localStorage.getItem(LS_SHOW_HIDDEN) === "1",
  simpleMode: localStorage.getItem(LS_SIMPLE_MODE) === "1",
  gridIconSize: Number(localStorage.getItem(LS_ICON_SIZE)) || DEFAULT_GRID_ICON_SIZE,
  clipboard: null,
};
state.activeTabId = state.tabs[0].id;

/** Llamado una vez desde main.ts apenas se resuelve el home real del
 * usuario — reemplaza el "/" inicial de la primera pestaña. */
export function initHome(path: string) {
  const tab = state.tabs[0];
  if (tab.path === "/" && tab.history.length === 1) {
    tab.path = path;
    tab.history = [path];
  }
  notify();
}

type Listener = () => void;
const listeners = new Set<Listener>();

export function subscribe(fn: Listener): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

function notify() {
  for (const l of listeners) l();
}

export function getState(): Readonly<AppState> {
  return state;
}

export function activeTab(): Tab {
  return state.tabs.find((t) => t.id === state.activeTabId) ?? state.tabs[0];
}

export function newTab(path?: string) {
  const tab = makeTab(path ?? activeTab().path);
  state.tabs.push(tab);
  state.activeTabId = tab.id;
  notify();
}

export function closeTab(id: string) {
  const idx = state.tabs.findIndex((t) => t.id === id);
  if (idx === -1) return;
  state.tabs.splice(idx, 1);
  if (state.tabs.length === 0) {
    state.tabs.push(makeTab(env.home));
  }
  if (state.activeTabId === id) {
    const next = state.tabs[Math.min(idx, state.tabs.length - 1)];
    state.activeTabId = next.id;
  }
  notify();
}

export function setActiveTab(id: string) {
  if (state.tabs.some((t) => t.id === id)) {
    state.activeTabId = id;
    notify();
  }
}

export function navigateTo(path: string, opts: { pushHistory?: boolean } = {}) {
  const tab = activeTab();
  const push = opts.pushHistory ?? true;
  tab.path = path;
  tab.selection = [];
  if (push) {
    tab.history = tab.history.slice(0, tab.historyIndex + 1);
    tab.history.push(path);
    tab.historyIndex = tab.history.length - 1;
  }
  notify();
}

export function goBack() {
  const tab = activeTab();
  if (tab.historyIndex > 0) {
    tab.historyIndex--;
    tab.path = tab.history[tab.historyIndex];
    tab.selection = [];
    notify();
  }
}

export function goForward() {
  const tab = activeTab();
  if (tab.historyIndex < tab.history.length - 1) {
    tab.historyIndex++;
    tab.path = tab.history[tab.historyIndex];
    tab.selection = [];
    notify();
  }
}

export function canGoBack(): boolean {
  return activeTab().historyIndex > 0;
}

export function canGoForward(): boolean {
  const tab = activeTab();
  return tab.historyIndex < tab.history.length - 1;
}

export function goUp() {
  const tab = activeTab();
  if (tab.path === TRASH_VIEW_PATH) return;
  const trimmed = tab.path.replace(/\/+$/, "");
  const idx = trimmed.lastIndexOf("/");
  const parent = idx > 0 ? trimmed.slice(0, idx) : "/";
  navigateTo(parent);
}

export function setSelection(paths: string[]) {
  activeTab().selection = paths;
  notify();
}

export function setViewMode(mode: ViewMode) {
  activeTab().viewMode = mode;
  notify();
}

/** Ctrl+Scroll sobre la grilla: agranda/achica los íconos. Si ya está en
 * lista y se hace scroll "para agrandar", pasa a grilla en el tamaño
 * mínimo; si en grilla se pasa de largo el mínimo para abajo, pasa a
 * lista en vez de quedar con íconos ridículamente chicos. */
export function nudgeGridIconSize(delta: number) {
  const tab = activeTab();
  if (tab.viewMode === "list") {
    if (delta > 0) {
      tab.viewMode = "grid";
      state.gridIconSize = MIN_GRID_ICON_SIZE;
      localStorage.setItem(LS_ICON_SIZE, String(state.gridIconSize));
      notify();
    }
    return;
  }
  const next = state.gridIconSize + delta;
  if (next < MIN_GRID_ICON_SIZE) {
    tab.viewMode = "list";
    notify();
    return;
  }
  state.gridIconSize = Math.min(MAX_GRID_ICON_SIZE, next);
  localStorage.setItem(LS_ICON_SIZE, String(state.gridIconSize));
  notify();
}

export function toggleShowHidden() {
  state.showHidden = !state.showHidden;
  localStorage.setItem(LS_SHOW_HIDDEN, state.showHidden ? "1" : "0");
  notify();
}

/** Toggle global (no por pestaña): afecta cómo se ve CUALQUIER carpeta que
 * se abra en la app — filtra ruido y agrega la sección de apps/juegos
 * instalados cuando corresponde. Ver file-grid.ts. */
export function toggleSimpleMode() {
  state.simpleMode = !state.simpleMode;
  localStorage.setItem(LS_SIMPLE_MODE, state.simpleMode ? "1" : "0");
  notify();
}

export function setClipboard(clip: ClipboardState | null) {
  state.clipboard = clip;
  notify();
}

/** Fuerza un re-render sin cambiar nada (ej. después de refrescar disco). */
export function touch() {
  notify();
}

/** Nombre corto para mostrar una ruta (pestaña, barra de título). */
export function pathLabel(path: string): string {
  if (path === TRASH_VIEW_PATH) return "Papelera";
  if (path === env.home) return "Inicio";
  return baseName(path) || path;
}
