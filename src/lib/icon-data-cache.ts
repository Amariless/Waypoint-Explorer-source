// Caché de íconos del tema del sistema servidos como data: URL — ver el
// comentario grande en icon_resolve.rs sobre por qué no usan convertFileSrc
// (protocolo asset:// de Tauri) como los archivos del usuario. Cachea por
// ruta para no pedir el mismo ícono de nuevo (la mayoría de los archivos de
// una carpeta comparten un puñado de mimetypes).

import { api } from "./invoke";

const cache = new Map<string, string>();
const pending = new Map<string, Promise<string | null>>();

function resolveOne(path: string): Promise<string | null> {
  if (cache.has(path)) return Promise.resolve(cache.get(path)!);
  const existing = pending.get(path);
  if (existing) return existing;
  const p = api
    .readIconDataUrl(path)
    .then((url) => {
      cache.set(path, url);
      pending.delete(path);
      return url;
    })
    .catch(() => {
      pending.delete(path);
      return null;
    });
  pending.set(path, p);
  return p;
}

/** Pide (o reusa del caché) los data: URL para una tanda de rutas —
 * llamar ANTES de dibujar sincrónicamente, así `getCachedIconDataUrl` ya
 * tiene todo lo que hace falta cuando arma el HTML. */
export async function preloadIcons(paths: (string | null | undefined)[]): Promise<void> {
  const unique = [...new Set(paths.filter((p): p is string => !!p))];
  await Promise.all(unique.map(resolveOne));
}

export function getCachedIconDataUrl(path: string): string | null {
  return cache.get(path) ?? null;
}
