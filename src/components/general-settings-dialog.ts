// Preferencias generales: atajo global para abrir/enfocar la app (el
// equivalente a "Win+E") y el botón para ponerla como explorador default
// del sistema. Las dos cosas tocan algo fuera de la ventana de la app —
// por eso viven acá, como acciones explícitas que el usuario dispara a
// mano, no algo que la app decida sola al arrancar.

import { api } from "../lib/invoke";
import { openModal } from "./dialogs";

export async function showGeneralSettingsDialog() {
  const [shortcuts, currentDefault] = await Promise.all([
    api.getShortcutsConfig().catch(() => ({ open_explorer: "" })),
    api.getDefaultFileManager().catch(() => ""),
  ]);

  const body = document.createElement("div");
  body.style.minWidth = "440px";

  // --- Atajo global ---
  const shortcutField = document.createElement("div");
  shortcutField.className = "field";
  shortcutField.innerHTML = `<label>Atajo global para abrir/enfocar el Explorador (ej. Ctrl+Alt+E)</label>`;
  const shortcutRow = document.createElement("div");
  shortcutRow.style.cssText = "display:flex; gap:6px;";
  const shortcutInput = document.createElement("input");
  shortcutInput.value = shortcuts.open_explorer;
  shortcutInput.placeholder = "Ctrl+Alt+E";
  shortcutInput.style.flex = "1";
  const saveShortcutBtn = document.createElement("button");
  saveShortcutBtn.className = "btn";
  saveShortcutBtn.textContent = "Guardar";
  shortcutRow.append(shortcutInput, saveShortcutBtn);
  shortcutField.appendChild(shortcutRow);
  const shortcutStatus = document.createElement("div");
  shortcutStatus.className = "dim";
  shortcutStatus.style.cssText = "margin-top:4px; font-size:11px; min-height:14px;";
  shortcutField.appendChild(shortcutStatus);
  body.appendChild(shortcutField);

  saveShortcutBtn.addEventListener("click", async () => {
    try {
      await api.setOpenShortcut(shortcutInput.value.trim());
      shortcutStatus.textContent = shortcutInput.value.trim()
        ? "Guardado — probalo ahora mismo."
        : "Atajo desactivado.";
    } catch (e) {
      shortcutStatus.textContent = String(e);
    }
  });

  const hr = document.createElement("div");
  hr.style.cssText = "border-top:1px solid var(--border); margin:16px 0;";
  body.appendChild(hr);

  // --- Explorador default del sistema ---
  const defaultField = document.createElement("div");
  defaultField.className = "field";
  defaultField.innerHTML = `<label>Explorador de archivos predeterminado del sistema</label>`;
  const defaultStatus = document.createElement("div");
  defaultStatus.className = "dim";
  defaultStatus.style.marginBottom = "6px";
  defaultStatus.textContent = currentDefault ? `Actual: ${currentDefault}` : "No se pudo leer el actual.";
  defaultField.appendChild(defaultStatus);
  const setDefaultBtn = document.createElement("button");
  setDefaultBtn.className = "btn primary";
  setDefaultBtn.textContent = "Poner Explorador como predeterminado";
  defaultField.appendChild(setDefaultBtn);
  const defaultNote = document.createElement("p");
  defaultNote.className = "dim";
  defaultNote.style.cssText = "font-size:11px; margin: 8px 0 0;";
  defaultNote.textContent =
    "Cambia qué app abre las carpetas en todo el sistema (\"Abrir con...\" de Dolphin, otras apps que piden abrir una carpeta). Requiere que Explorador esté instalada de verdad (./install.sh) — no funciona corriendo 'tauri dev'.";
  defaultField.appendChild(defaultNote);
  body.appendChild(defaultField);

  setDefaultBtn.addEventListener("click", async () => {
    try {
      await api.setAsDefaultFileManager();
      defaultStatus.textContent = "Listo — Explorador es ahora el explorador predeterminado.";
    } catch (e) {
      defaultStatus.textContent = String(e);
    }
  });

  openModal(body, { title: "Preferencias generales" });
}
