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
