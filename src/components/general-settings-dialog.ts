// Preferencias generales: atajo global para abrir/enfocar la app (el
// equivalente a "Win+E") y el estado de si esta app es el explorador
// predeterminado del sistema. Las dos cosas tocan algo fuera de la
// ventana de la app — por eso viven acá, como acciones explícitas que el
// usuario dispara a mano, no algo que la app decida sola al arrancar.

import { icon } from "../lib/icons";
import { api } from "../lib/invoke";
import { openModal } from "./dialogs";

const MODIFIER_KEYS = new Set(["Control", "Alt", "Shift", "Meta"]);

export async function showGeneralSettingsDialog() {
  const [shortcuts, isDefault, isWinE] = await Promise.all([
    api.getShortcutsConfig().catch(() => ({ open_explorer: "" })),
    api.isExploradorDefault().catch(() => false),
    api.isWinEBoundToExplorador().catch(() => false),
  ]);

  const body = document.createElement("div");
  body.style.minWidth = "440px";

  // --- Atajo global: se graba tocando las teclas, no escribiendo texto a
  // mano (WebKitGTK/GTK no tienen una forma estándar de "parsear" el
  // nombre de una tecla como Windows sí, así que grabarlo de la
  // combinación real evita errores de tipeo tipo "Ctrl+Alt+3" vs "+"). ---
  const shortcutField = document.createElement("div");
  shortcutField.className = "field";
  shortcutField.innerHTML = `<label>Atajo global para abrir/enfocar el Explorador</label>`;
  const shortcutRow = document.createElement("div");
  shortcutRow.style.cssText = "display:flex; gap:6px; align-items:center;";
  const captureBox = document.createElement("button");
  captureBox.className = "btn shortcut-capture";
  captureBox.style.flex = "1";
  const clearBtn = document.createElement("button");
  clearBtn.className = "icon-btn";
  clearBtn.title = "Quitar atajo";
  clearBtn.innerHTML = icon("x", 14);
  shortcutRow.append(captureBox, clearBtn);
  shortcutField.appendChild(shortcutRow);
  const shortcutStatus = document.createElement("div");
  shortcutStatus.className = "dim";
  shortcutStatus.style.cssText = "margin-top:4px; font-size:11px; min-height:14px;";
  shortcutField.appendChild(shortcutStatus);
  body.appendChild(shortcutField);

  let current = shortcuts.open_explorer;
  function renderCapture(recording: boolean) {
    captureBox.textContent = recording ? "Presioná una combinación de teclas…" : current || "Sin atajo — clic para asignar uno";
    captureBox.classList.toggle("recording", recording);
    clearBtn.style.display = current && !recording ? "flex" : "none";
  }
  renderCapture(false);

  async function saveShortcut(accelerator: string) {
    try {
      await api.setOpenShortcut(accelerator);
      current = accelerator;
      shortcutStatus.textContent = accelerator ? "Guardado — probalo ahora mismo." : "Atajo desactivado.";
    } catch (e) {
      shortcutStatus.textContent = String(e);
    }
    renderCapture(false);
  }

  captureBox.addEventListener("click", () => {
    renderCapture(true);
    captureBox.focus();
  });
  captureBox.addEventListener("blur", () => renderCapture(false));
  captureBox.addEventListener("keydown", (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") {
      captureBox.blur();
      return;
    }
    if (MODIFIER_KEYS.has(e.key)) return; // esperando la tecla "de verdad" además del modificador
    const parts: string[] = [];
    if (e.ctrlKey) parts.push("Ctrl");
    if (e.altKey) parts.push("Alt");
    if (e.shiftKey) parts.push("Shift");
    if (e.metaKey) parts.push("Super");
    if (parts.length === 0) {
      shortcutStatus.textContent = "Tiene que incluir al menos Ctrl, Alt, Shift o Super.";
      return;
    }
    const key = e.key.length === 1 ? e.key.toUpperCase() : e.key;
    parts.push(key);
    saveShortcut(parts.join("+"));
  });
  clearBtn.addEventListener("click", () => saveShortcut(""));

  const hr = document.createElement("div");
  hr.style.cssText = "border-top:1px solid var(--border); margin:16px 0;";
  body.appendChild(hr);

  // --- Explorador default del sistema ---
  const defaultField = document.createElement("div");
  defaultField.className = "field";
  const statusRow = document.createElement("div");
  statusRow.style.cssText = "display:flex; align-items:center; gap:8px; margin-bottom:8px;";
  const statusIcon = document.createElement("span");
  const statusText = document.createElement("span");
  statusRow.append(statusIcon, statusText);
  defaultField.appendChild(statusRow);
  const setDefaultBtn = document.createElement("button");
  setDefaultBtn.className = "btn primary";
  setDefaultBtn.textContent = "Poner Explorador como predeterminado";
  defaultField.appendChild(setDefaultBtn);
  body.appendChild(defaultField);

  // Win+E es un atajo de teclado de KWin totalmente aparte de la
  // asociación de mimetype de arriba — por defecto viene apuntando a
  // Dolphin en cualquier Plasma con Dolphin instalado. El botón de arriba
  // ahora también se lo saca a Dolphin y se lo asigna acá (best-effort,
  // solo tiene sentido bajo KDE/KWin).
  const winEField = document.createElement("div");
  winEField.className = "field";
  winEField.style.marginTop = "10px";
  const winERow = document.createElement("div");
  winERow.style.cssText = "display:flex; align-items:center; gap:8px;";
  const winEIcon = document.createElement("span");
  const winEText = document.createElement("span");
  winERow.append(winEIcon, winEText);
  winEField.appendChild(winERow);
  body.appendChild(winEField);

  function renderWinEStatus(bound: boolean) {
    winEIcon.style.color = bound ? "#4caf7d" : "var(--text-dim)";
    winEIcon.innerHTML = icon(bound ? "check" : "xCircle", 16);
    winEText.textContent = bound
      ? "Win+E abre Explorador (a Dolphin se lo sacamos)."
      : "Win+E todavía abre Dolphin, no esta app.";
  }
  renderWinEStatus(isWinE);

  function renderDefaultStatus(isDef: boolean) {
    statusIcon.style.color = isDef ? "#4caf7d" : "var(--text-dim)";
    statusIcon.innerHTML = icon(isDef ? "check" : "xCircle", 16);
    statusText.textContent = isDef ? "Explorador es el explorador de archivos predeterminado." : "Explorador NO es el predeterminado todavía.";
    setDefaultBtn.style.display = isDef ? "none" : "flex";
  }
  renderDefaultStatus(isDefault);

  setDefaultBtn.addEventListener("click", async () => {
    try {
      await api.setAsDefaultFileManager();
      renderDefaultStatus(await api.isExploradorDefault());
      renderWinEStatus(await api.isWinEBoundToExplorador());
    } catch (e) {
      alert(String(e));
    }
  });

  openModal(body, { title: "Preferencias generales" });
}
