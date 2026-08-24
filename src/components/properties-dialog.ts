import { api } from "../lib/invoke";
import { formatBytes, formatDate } from "../lib/format";
import { openModal } from "./dialogs";

export async function showPropertiesDialog(path: string) {
  const props = await api.getProperties(path).catch((e) => {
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
