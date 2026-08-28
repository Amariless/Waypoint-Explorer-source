// Preferencias → Apariencia: elegir tema, y cambiarle el ícono a las
// carpetas especiales (Inicio, Descargas, Música...) sin tener que ir
// carpeta por carpeta a mano desde Propiedades.

import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { icon } from "../lib/icons";
import { api } from "../lib/invoke";
import { env } from "../lib/env";
import { applyTheme, getSavedTheme, THEMES } from "../lib/theme";
import { openModal } from "./dialogs";

export function showAppearanceSettingsDialog() {
  const body = document.createElement("div");
  body.style.minWidth = "420px";

  // --- Tema ---
  const themeField = document.createElement("div");
  themeField.className = "field";
  themeField.innerHTML = `<label>Tema</label>`;
  const themeSelect = document.createElement("select");
  for (const t of THEMES) {
    const opt = document.createElement("option");
    opt.value = t.id;
    opt.textContent = t.name;
    themeSelect.appendChild(opt);
  }
  themeSelect.value = getSavedTheme();
  themeSelect.addEventListener("change", () => applyTheme(themeSelect.value));
  themeField.appendChild(themeSelect);
  body.appendChild(themeField);

  const hr = document.createElement("div");
  hr.style.cssText = "border-top:1px solid var(--border); margin:16px 0;";
  body.appendChild(hr);

  // --- Íconos de carpetas especiales ---
  const foldersTitle = document.createElement("div");
  foldersTitle.className = "field";
  foldersTitle.innerHTML = `<label>Ícono de las carpetas especiales</label>`;
  body.appendChild(foldersTitle);

  const specialFolders: { label: string; path: string | null | undefined }[] = [
    { label: "Inicio", path: env.home },
    { label: "Descargas", path: env.userDirs?.download },
    { label: "Documentos", path: env.userDirs?.documents },
    { label: "Imágenes", path: env.userDirs?.pictures },
    { label: "Música", path: env.userDirs?.music },
    { label: "Vídeos", path: env.userDirs?.videos },
    { label: "Escritorio", path: env.userDirs?.desktop },
  ];

  for (const f of specialFolders) {
    if (!f.path) continue;
    const path = f.path;
    const row = document.createElement("div");
    row.style.cssText = "display:flex; align-items:center; gap:8px; padding:6px 0;";
    const label = document.createElement("span");
    label.style.flex = "1";
    label.textContent = f.label;
    const changeBtn = document.createElement("button");
    changeBtn.className = "icon-btn";
    changeBtn.title = "Cambiar ícono…";
    changeBtn.innerHTML = icon("image", 14);
    const clearBtn = document.createElement("button");
    clearBtn.className = "icon-btn";
    clearBtn.title = "Quitar ícono personalizado";
    clearBtn.innerHTML = icon("xCircle", 14);
    row.append(label, changeBtn, clearBtn);
    body.appendChild(row);

    changeBtn.addEventListener("click", async () => {
      const chosen = await openDialog({ multiple: false, filters: [{ name: "Íconos", extensions: ["png", "ico", "svg", "jpg", "jpeg"] }] });
      if (!chosen || Array.isArray(chosen)) return;
      try {
        await api.setFolderIcon(path, chosen);
      } catch (e) {
        alert(`No se pudo cambiar el ícono (¿está 'gio' instalado?): ${e}`);
      }
    });
    clearBtn.addEventListener("click", async () => {
      await api.clearFolderIcon(path).catch((e) => alert(String(e)));
    });
  }

  const note = document.createElement("p");
  note.className = "dim";
  note.style.cssText = "font-size:11px; margin-top:8px;";
  note.textContent = "Los cambios de ícono se ven al volver a abrir esa carpeta o su acceso rápido de la barra lateral.";
  body.appendChild(note);

  openModal(body, { title: "Apariencia" });
}
