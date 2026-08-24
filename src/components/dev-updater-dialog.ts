// "Actualizar desde desarrollo" — botón de Preferencias que compila la
// carpeta de desarrollo elegida y relanza la app con el binario nuevo. Ver
// src-tauri/src/dev_updater.rs para la lógica real (hash de fuentes +
// build + relanzar).

import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { api } from "../lib/invoke";
import { openModal, confirmDialog } from "./dialogs";

export async function showDevUpdaterDialog() {
  const cfg = await api.getDevUpdaterConfig().catch(() => ({ dev_folder: null }));
  let devFolder = cfg.dev_folder;

  const body = document.createElement("div");
  body.style.minWidth = "440px";

  const desc = document.createElement("p");
  desc.className = "dim";
  desc.style.marginTop = "0";
  desc.textContent =
    "Compila la carpeta de desarrollo elegida (build release, sin bundles) y reinicia esta app con el binario nuevo. Pensado para la copia de uso diario — si ya estás corriendo la app con 'tauri dev', los cambios se ven solos, no hace falta esto.";
  body.appendChild(desc);

  const folderField = document.createElement("div");
  folderField.className = "field";
  folderField.innerHTML = `<label>Carpeta de desarrollo (la raíz del proyecto, con src-tauri adentro)</label>`;
  const folderRow = document.createElement("div");
  folderRow.style.display = "flex";
  folderRow.style.gap = "6px";
  const folderText = document.createElement("input");
  folderText.readOnly = true;
  folderText.value = devFolder ?? "(sin elegir)";
  folderText.style.flex = "1";
  const chooseBtn = document.createElement("button");
  chooseBtn.className = "btn";
  chooseBtn.textContent = "Elegir…";
  folderRow.append(folderText, chooseBtn);
  folderField.appendChild(folderRow);
  body.appendChild(folderField);

  const statusEl = document.createElement("div");
  statusEl.className = "dim";
  statusEl.style.margin = "10px 0 0";
  statusEl.style.minHeight = "18px";
  body.appendChild(statusEl);

  const footer = document.createElement("div");
  const checkBtn = document.createElement("button");
  checkBtn.className = "btn";
  checkBtn.textContent = "Comprobar cambios";
  const updateBtn = document.createElement("button");
  updateBtn.className = "btn primary";
  updateBtn.textContent = "Actualizar y reiniciar";
  footer.append(checkBtn, updateBtn);

  function refreshButtons() {
    const has = !!devFolder;
    checkBtn.disabled = !has;
    updateBtn.disabled = !has;
  }
  refreshButtons();

  chooseBtn.addEventListener("click", async () => {
    const chosen = await openDialog({ directory: true, multiple: false });
    if (!chosen || Array.isArray(chosen)) return;
    try {
      await api.setDevFolder(chosen);
      devFolder = chosen;
      folderText.value = chosen;
      statusEl.textContent = "";
      refreshButtons();
    } catch (e) {
      statusEl.textContent = String(e);
    }
  });

  checkBtn.addEventListener("click", async () => {
    if (!devFolder) return;
    statusEl.textContent = "Comprobando…";
    try {
      const changed = await api.checkForDevChanges(devFolder);
      statusEl.textContent = changed ? "Hay cambios sin compilar." : "Todo actualizado, no hay cambios nuevos.";
    } catch (e) {
      statusEl.textContent = `Error: ${e}`;
    }
  });

  updateBtn.addEventListener("click", async () => {
    if (!devFolder) return;
    const ok = await confirmDialog({
      title: "Actualizar desde desarrollo",
      message: "Va a compilar la build release y reiniciar la app apenas termine (puede tardar uno o dos minutos). ¿Continuar?",
      confirmLabel: "Actualizar",
    });
    if (!ok) return;
    statusEl.textContent = "Compilando… la app se reinicia sola cuando termina.";
    checkBtn.disabled = true;
    updateBtn.disabled = true;
    try {
      await api.runDevBuildAndRelaunch(devFolder);
      statusEl.textContent = "Listo, reiniciando…";
    } catch (e) {
      statusEl.textContent = `Error: ${e}`;
      refreshButtons();
    }
  });

  openModal(body, { title: "Actualizar desde desarrollo", footer });
}
