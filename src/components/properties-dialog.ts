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

  // `.props-table td` tiene user-select:text explícito (ver global.css) —
  // el resto de la app desactiva la selección de texto tipo navegador a
  // propósito, pero acá adentro (ruta, dueño, tamaño...) es justo lo que se
  // quiere poder copiar.
  body.innerHTML = `
    <table class="props-table">
      <tr><td>Nombre</td><td class="selectable">${escapeHtml(props.name)}</td></tr>
      <tr><td>Ruta</td><td class="selectable" style="word-break:break-all">${escapeHtml(props.path)}</td></tr>
      <tr><td>Tipo</td><td class="selectable">${props.is_dir ? "Carpeta" : props.mime ?? "Archivo"}</td></tr>
      <tr><td>Tamaño</td><td class="selectable">${formatBytes(props.size)}${props.item_count !== null ? ` · ${props.item_count} ítems` : ""}</td></tr>
      <tr><td>Dueño</td><td class="selectable">${escapeHtml(props.owner)}:${escapeHtml(props.group)}</td></tr>
      <tr><td>Permisos</td><td class="selectable">${perms.join(", ") || "ninguno"} <span class="dim">(${props.mode_octal})</span></td></tr>
      <tr><td>Modificado</td><td class="selectable">${formatDate(props.modified)}</td></tr>
      <tr><td>Accedido</td><td class="selectable">${formatDate(props.accessed)}</td></tr>
    </table>
  `;

  // El ícono (de archivo o de carpeta) se cambia acá, sea cual sea el tipo
  // — antes las carpetas lo tenían en el menú contextual, que ya tenía
  // demasiadas entradas de "ícono"; ahora todo el mundo lo busca en el
  // mismo lugar de siempre en cualquier explorador: Propiedades. Por abajo
  // son dos mecanismos DISTINTOS (setFolderIcon usa .directory + gio, algo
  // que Dolphin/Nautilus también entienden; setFileIcon es un sidecar
  // propio de esta app, sin equivalente estándar en Linux para archivos
  // sueltos) pero la UI es una sola.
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
  note.textContent = props.is_dir
    ? "El ícono de carpeta lo respetan Dolphin y otros programas compatibles con la spec de Freedesktop."
    : "Linux no tiene una forma estándar de guardar un ícono pegado a un archivo suelto — esto solo se ve dentro de Explorador, no en Dolphin ni otros programas.";
  iconField.appendChild(note);
  body.appendChild(iconField);

  changeBtn.addEventListener("click", async () => {
    const chosen = await openDialog({ multiple: false, filters: [{ name: "Íconos", extensions: ["png", "ico", "svg", "jpg", "jpeg"] }] });
    if (!chosen || Array.isArray(chosen)) return;
    try {
      if (props.is_dir) await api.setFolderIcon(entry.path, chosen);
      else await api.setFileIcon(entry.path, chosen);
      onChanged?.();
    } catch (e) {
      alert(`No se pudo cambiar el ícono: ${e}`);
    }
  });
  clearBtn?.addEventListener("click", async () => {
    try {
      if (props.is_dir) await api.clearFolderIcon(entry.path);
      else await api.clearFileIcon(entry.path);
      onChanged?.();
    } catch (e) {
      alert(String(e));
    }
  });

  const permField = document.createElement("div");
  permField.className = "field";
  permField.style.marginTop = "12px";
  permField.innerHTML = `<label>Editar permisos (notación octal de Unix)</label>`;
  const permHint = document.createElement("p");
  permHint.className = "dim";
  permHint.style.cssText = "font-size:11px; margin: 2px 0 6px;";
  permHint.textContent =
    "Cada dígito es lectura+escritura+ejecución (4+2+1) para dueño, grupo y el resto respectivamente — 755 = el dueño puede todo, los demás solo leer y ejecutar; 644 = el dueño lee y escribe, los demás solo leen.";
  permField.appendChild(permHint);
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
