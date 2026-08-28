// Temas — pensado para que agregar uno nuevo sea SOLO esto: (1) una
// entrada acá en THEMES, (2) el bloque CSS ".theme-<id> { --bg: ...; }" en
// global.css (ver el comentario grande ahí). Nada de esta lógica cambia
// para temas más complejos más adelante (fondo con gif, alguna animación)
// — esas también serían nada más que CSS extra bajo la misma clase.

export interface ThemeDef {
  id: string;
  name: string;
}

export const THEMES: ThemeDef[] = [
  { id: "system", name: "Sistema (según el tema de KDE)" },
  { id: "light", name: "Claro" },
  { id: "dark", name: "Oscuro" },
];

const LS_THEME = "explorador:theme";

export function getSavedTheme(): string {
  return localStorage.getItem(LS_THEME) ?? "system";
}

export function applyTheme(id: string) {
  // En <html> (document.documentElement), no en <body> — así coincide con
  // el selector ":root.theme-*" de global.css, que necesita la clase en el
  // mismo elemento al que apunta ":root".
  const root = document.documentElement;
  for (const t of THEMES) {
    root.classList.remove(`theme-${t.id}`);
  }
  if (id !== "system") {
    root.classList.add(`theme-${id}`);
  }
  localStorage.setItem(LS_THEME, id);
}

/** Llamado una vez al arrancar (main.ts), antes de armar la UI, para que
 * no haya un parpadeo del tema por defecto antes de aplicar el guardado. */
export function initTheme() {
  applyTheme(getSavedTheme());
}
