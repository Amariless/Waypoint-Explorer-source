import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { api } from "../lib/invoke";
import { formatBytes, formatDate } from "../lib/format";
import { openModal } from "./dialogs";
import type { EntryMeta } from "../lib/types";

export async function showPropertiesDialog(entry: EntryMeta, onChanged?: () => void) {
  const props = await api.getProperties(entry.path).catch((e) => {
    alert(`No se pudieron leer las propiedades: ${e}`);
    return null;
  });
  if (!props) return;

  const body = document.createElement("div");
  const perms: string[] = [];
  if (props.readable) perms.push("lectura");
  if (props.writable) perms.push("escritura");
  if (props.executable) perms.push("ejecución");

  body.innerHTML = `
    <table class="props-table">
      <tr><td>Nombre</td><td>${escapeHtml(props.name)}</td></tr>
      <tr><td>Ruta</td><td style="word-break:break-all">${escapeHtml(props.path)}</td></tr>
      <tr><td>Tipo</td><td>${props.is_dir ? "Carpeta" : props.mime ?? "Archivo"}</td></tr>
      <tr><td>Tamaño</td><td>${formatBytes(props.size)}${props.item_count !== null ? ` · ${props.item_count} ítems` : ""}</td></tr>
      <tr><td>Dueño</td><td>${escapeHtml(props.owner)}:${escapeHtml(props.group)}</td></tr>
      <tr><td>Permisos</td><td>${perms.join(", ") || "ninguno"} <span class="dim">(${props.mode_octal})</span></td></tr>
      <tr><td>Modificado</td><td>${formatDate(props.modified)}</td></tr>
      <tr><td>Accedido</td><td>${formatDate(props.accessed)}</td></tr>
    </table>
  `;

  // El ícono de archivos sueltos se cambia acá (no en el menú contextual,
  // que ya tenía demasiadas entradas de "ícono"). Las carpetas siguen
  // teniendo el suyo en el menú contextual — ese usa un mecanismo distinto
  // (.directory, compatible con Dolphin) que tiene más sentido ahí mismo.
  if (!props.is_dir) {
    const iconField = document.createElement("div");
    iconField.className = "field";
    iconField.style.marginTop = "12px";
    iconField.innerHTML = `<label>Ícono</label>`;
    const row = document.createElement("div");
    row.style.cssText = "display:flex; gap:6px; align-items:center;";
    const changeBtn = document.createElement("button");
    changeBtn.className = "btn";
    changeBtn.textContent = entry.custom_icon ? "Cambiar ícono personalizado…" : "Elegir ícono personalizado…";
    row.appendChild(changeBtn);
    let clearBtn: HTMLButtonElement | null = null;
    if (entry.custom_icon) {
      clearBtn = document.createElement("button");
      clearBtn.className = "btn";
      clearBtn.textContent = "Quitar";
      row.appendChild(clearBtn);
    }
    iconField.appendChild(row);
    const note = document.createElement("p");
    note.className = "dim";
    note.style.cssText = "font-size:11px; margin: 6px 0 0;";
    note.textContent = "Linux no tiene una forma estándar de guardar un ícono pegado a un archivo — esto solo se ve dentro de Explorador, no en Dolphin ni otros programas.";
    iconField.appendChild(note);
    body.appendChild(iconField);

    changeBtn.addEventListener("click", async () => {
      const chosen = await openDialog({ multiple: false, filters: [{ name: "Íconos", extensions: ["png", "ico", "svg", "jpg", "jpeg"] }] });
      if (!chosen || Array.isArray(chosen)) return;
      await api.setFileIcon(entry.path, chosen).catch((e) => alert(String(e)));
      onChanged?.();
    });
    clearBtn?.addEventListener("click", async () => {
      await api.clearFileIcon(entry.path).catch((e) => alert(String(e)));
      onChanged?.();
    });
  }

  const permField = document.createElement("div");
  permField.className = "field";
  permField.style.marginTop = "12px";
  permField.innerHTML = `<label>Editar permisos (octal, ej. 755)</label>`;
  const permInput = document.createElement("input");
  permInput.value = props.mode_octal;
  permField.appendChild(permInput);
  const applyBtn = document.createElement("button");
  applyBtn.className = "btn";
  applyBtn.textContent = "Aplicar permisos";
  applyBtn.style.marginTop = "6px";
  permField.appendChild(document.createElement("br"));
  permField.appendChild(applyBtn);
  body.appendChild(permField);

  applyBtn.addEventListener("click", async () => {
    try {
      await api.setPermissions(props.path, permInput.value.trim());
      applyBtn.textContent = "Aplicado ✓";
      setTimeout(() => (applyBtn.textContent = "Aplicar permisos"), 1500);
    } catch (e) {
      alert(`No se pudo cambiar permisos: ${e}`);
    }
  });

  openModal(body, { title: "Propiedades" });
}

function escapeHtml(s: string): string {
  const div = document.createElement("div");
  div.textContent = s;
  return div.innerHTML;
}
