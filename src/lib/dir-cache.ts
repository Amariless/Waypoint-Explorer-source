// Caché compartida de listados de carpeta (por ruta absoluta), a nivel de
// módulo — la ve CUALQUIER instancia de createFileView de esta ventana
// (las dos pestañas, y las dos del panel de pantalla dividida). Bug/pedido
// real: abrir la pantalla dividida sobre una carpeta que YA estaba
// abierta (o volver a una pestaña ya visitada) no debería tener que
// esperar otra vuelta al backend para verla — se pinta de una con lo que
// ya se tenía y se refresca de fondo por si cambió algo mientras tanto
// (stale-while-revalidate, no una verdad absoluta).

import type { EntryMeta } from "./types";

const cache = new Map<string, EntryMeta[]>();

export function getCachedListing(path: string): EntryMeta[] | undefined {
  return cache.get(path);
}

export function setCachedListing(path: string, entries: EntryMeta[]) {
  cache.set(path, entries);
}

export function invalidateListing(path: string) {
  cache.delete(path);
}
