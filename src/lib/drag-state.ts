// Estado compartido para arrastrar cosas dentro de la ventana — archivos
// (a carpetas/marcadores/pestañas) y pestañas (para reordenarlas). Usamos
// una variable de módulo en vez de leer `dataTransfer.getData()` durante
// dragover/drop porque WebKitGTK no siempre expone los datos reales hasta
// el evento "drop" — con una variable compartida sabemos el contenido del
// arrastre en cualquier momento, dentro de esta misma ventana.

let draggingPaths: string[] | null = null;
let draggingTabId: string | null = null;

export function startFileDrag(paths: string[]) {
  draggingPaths = paths;
  draggingTabId = null;
}

export function getDraggingPaths(): string[] | null {
  return draggingPaths;
}

export function startTabDrag(tabId: string) {
  draggingTabId = tabId;
  draggingPaths = null;
}

export function getDraggingTabId(): string | null {
  return draggingTabId;
}

export function endDrag() {
  draggingPaths = null;
  draggingTabId = null;
}

// --- Arrastre ENTRE ventanas de la app (p. ej. una pestaña arrancada a su
// propia ventana) ---: `draggingPaths` de arriba es una variable de módulo,
// así que solo sirve dentro de la MISMA ventana/contexto de JS que hizo el
// dragstart. Para que el destino en otra ventana sepa que hay algo
// arrastrándose (y qué rutas son), dragstart también deja los datos en
// `dataTransfer` con el formato estándar "text/uri-list" (el mismo que
// usan los exploradores de archivos de verdad para intercambiar arrastres
// entre programas) — eso SÍ viaja con el evento nativo del sistema
// operativo, cruce de ventana o no.
export function setFileDragData(dt: DataTransfer, paths: string[]) {
  dt.effectAllowed = "copyMove";
  dt.setData("text/uri-list", paths.map((p) => `file://${encodeURI(p)}`).join("\r\n"));
  dt.setData("text/plain", paths.join("\n"));
}

function uriToPath(uri: string): string | null {
  if (!uri.startsWith("file://")) return null;
  try {
    return decodeURIComponent(uri.slice("file://".length));
  } catch {
    return null;
  }
}

/** true si HAY un arrastre de archivos en curso que este destino podría
 * aceptar — de esta ventana (rápido, variable compartida) o de otra
 * ventana/proceso (se nota por los tipos que trae el evento nativo, sin
 * necesidad de leer los datos todavía). Usar en dragover. */
export function dragHasFiles(e: DragEvent): boolean {
  if (draggingPaths) return true;
  const types = e.dataTransfer?.types;
  return !!types && (types.includes("text/uri-list") || types.includes("Files"));
}

/** Rutas reales del arrastre en curso — de esta ventana si se puede (más
 * confiable), si no las reconstruye desde dataTransfer (arrastre que vino
 * de otra ventana de la app, o de otro programa). Usar en drop. */
export function pathsFromDropEvent(e: DragEvent): string[] | null {
  if (draggingPaths) return draggingPaths;
  const uriList = e.dataTransfer?.getData("text/uri-list");
  if (uriList) {
    const paths = uriList
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter((l) => l && !l.startsWith("#"))
      .map(uriToPath)
      .filter((p): p is string => !!p);
    if (paths.length) return paths;
  }
  const plain = e.dataTransfer?.getData("text/plain");
  if (plain) {
    const paths = plain
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter(Boolean);
    if (paths.length) return paths;
  }
  return null;
}
