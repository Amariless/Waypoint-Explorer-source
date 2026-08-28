// Preferencias generales: tres cosas separadas que tocan algo FUERA de la
// ventana de la app, así que las dispara el usuario a mano, no algo que la
// app decida sola al arrancar:
//   1. Explorador como predeterminado del sistema (xdg-mime) — decide qué
//      abre "Abrir con..." en carpetas y lo que piden otras apps.
//   2. Win+E de KWin — un atajo de TECLADO aparte, nada que ver con lo de
//      arriba (por defecto apunta a Dolphin en cualquier Plasma con
//      Dolphin instalado).
//   3. Un atajo propio ADICIONAL y opcional (default apagado) — un extra
//      por si el usuario quiere una combinación propia además de o en vez
//      de Win+E, no el mecanismo principal para "hacerla predeterminada".
// A pedido: antes el botón de (1) también hacía (2) solo — ahora son dos
// botones aparte, cada uno una decisión distinta del usuario.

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

  // --- 1. Explorador default del sistema ---
  const defaultField = document.createElement("div");
  defaultField.className = "field";
  defaultField.innerHTML = `<label>Explorador de archivos predeterminado</label>`;
  const statusRow = document.createElement("div");
  statusRow.style.cssText = "display:flex; align-items:center; gap:8px; margin:6px 0 8px;";
  const statusIcon = document.createElement("span");
  const statusText = document.createElement("span");
  statusRow.append(statusIcon, statusText);
  defaultField.appendChild(statusRow);
  const setDefaultBtn = document.createElement("button");
  setDefaultBtn.className = "btn primary";
  setDefaultBtn.textContent = "Poner Explorador como predeterminado";
  defaultField.appendChild(setDefaultBtn);
  const defaultNote = document.createElement("p");
  defaultNote.className = "dim";
  defaultNote.style.cssText = "font-size:11px; margin: 6px 0 0;";
  defaultNote.textContent = "Decide qué abre \"Abrir con…\" en carpetas y qué usan otras apps que piden abrir una.";
  defaultField.appendChild(defaultNote);
  body.appendChild(defaultField);

  function renderDefaultStatus(isDef: boolean) {
    statusIcon.style.color = isDef ? "#4caf7d" : "var(--text-dim)";
    statusIcon.innerHTML = icon(isDef ? "check" : "xCircle", 16);
    statusText.textContent = isDef ? "Explorador es el predeterminado." : "Explorador NO es el predeterminado todavía.";
    setDefaultBtn.style.display = isDef ? "none" : "flex";
  }
  renderDefaultStatus(isDefault);

  setDefaultBtn.addEventListener("click", async () => {
    try {
      await api.setAsDefaultFileManager();
      renderDefaultStatus(await api.isExploradorDefault());
    } catch (e) {
      alert(String(e));
    }
  });

  const hr1 = document.createElement("div");
  hr1.style.cssText = "border-top:1px solid var(--border); margin:16px 0;";
  body.appendChild(hr1);

  // --- 2. Win+E de KWin ---
  const winEField = document.createElement("div");
  winEField.className = "field";
  winEField.innerHTML = `<label>Tecla Win+E</label>`;
  const winERow = document.createElement("div");
  winERow.style.cssText = "display:flex; align-items:center; gap:8px; margin:6px 0 8px;";
  const winEIcon = document.createElement("span");
  const winEText = document.createElement("span");
  winERow.append(winEIcon, winEText);
  winEField.appendChild(winERow);
  const takeOverBtn = document.createElement("button");
  takeOverBtn.className = "btn primary";
  takeOverBtn.textContent = "Hacer que Win+E abra Explorador";
  winEField.appendChild(takeOverBtn);
  const winENote = document.createElement("p");
  winENote.className = "dim";
  winENote.style.cssText = "font-size:11px; margin: 6px 0 0;";
  winENote.textContent = "Atajo de teclado de KWin, aparte de lo de arriba — por defecto abre Dolphin. Le saca ese atajo y te lo asigna. Solo funciona en KDE/KWin.";
  winEField.appendChild(winENote);
  body.appendChild(winEField);

  function renderWinEStatus(bound: boolean) {
    winEIcon.style.color = bound ? "#4caf7d" : "var(--text-dim)";
    winEIcon.innerHTML = icon(bound ? "check" : "xCircle", 16);
    winEText.textContent = bound ? "Win+E abre Explorador." : "Win+E todavía abre Dolphin, no esta app.";
    takeOverBtn.style.display = bound ? "none" : "flex";
  }
  renderWinEStatus(isWinE);

  takeOverBtn.addEventListener("click", async () => {
    try {
      await api.takeOverWinEShortcut();
      renderWinEStatus(await api.isWinEBoundToExplorador());
    } catch (e) {
      alert(String(e));
    }
  });

  const hr2 = document.createElement("div");
  hr2.style.cssText = "border-top:1px solid var(--border); margin:16px 0;";
  body.appendChild(hr2);

  // --- 3. Atajo propio adicional (opcional, apagado por default) — se
  // graba tocando las teclas, no escribiendo texto a mano (WebKitGTK/GTK
  // no tienen una forma estándar de "parsear" el nombre de una tecla como
  // Windows sí, así que grabar la combinación real evita errores de tipeo
  // tipo "Ctrl+Alt+3" vs "+"). ---
  const shortcutField = document.createElement("div");
  shortcutField.className = "field";
  shortcutField.innerHTML = `<label>Atajo adicional (opcional)</label>`;
  const shortcutHint = document.createElement("p");
  shortcutHint.className = "dim";
  shortcutHint.style.cssText = "font-size:11px; margin: 2px 0 6px;";
  shortcutHint.textContent = "Un atajo propio extra, además de (o en vez de) Win+E — por si preferís otra combinación. No hace falta para que Explorador sea el predeterminado.";
  shortcutField.appendChild(shortcutHint);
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
    captureBox.textContent = recording ? "Presioná una combinación de teclas…" : current || "Sin atajo adicional — clic para asignar uno";
    captureBox.classList.toggle("recording", recording);
    clearBtn.style.display = current && !recording ? "flex" : "none";
  }
  renderCapture(false);

  async function saveShortcut(accelerator: string) {
    try {
      await api.setOpenShortcut(accelerator);
      current = accelerator;
      shortcutStatus.textContent = accelerator ? "Guardado — probalo ahora mismo." : "Atajo adicional desactivado.";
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

  openModal(body, { title: "Preferencias generales" });
}
