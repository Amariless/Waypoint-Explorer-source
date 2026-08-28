// Propiedades con pestañas de verdad — General, Permisos, Sumas de
// verificación y Detalles, como cualquier explorador de archivos real (a
// pedido, antes era todo una sola lista larga). Las tres últimas se
// calculan RECIÉN cuando el usuario las mira (checksums hashea el archivo
// entero, no vale la pena hacerlo si nunca se abre esa pestaña) — mismo
// criterio de "solo cuando hace falta" que las portadas de canciones o
// los íconos del tema en otros lados de la app.

import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { writeText as writeClipboardText } from "@tauri-apps/plugin-clipboard-manager";
import { icon } from "../lib/icons";
import { api } from "../lib/invoke";
import { formatBytes, formatDate } from "../lib/format";
import { openModal } from "./dialogs";
import { getOpenWithEntries } from "./open-with";
import { showContextMenu } from "./context-menu";
import type { EntryMeta, Properties } from "../lib/types";

const AUDIO_EXT = ["mp3", "wav", "flac", "ogg", "m4a", "opus", "aac"];
const IMAGE_EXT = ["jpg", "jpeg", "png", "gif", "webp", "bmp", "avif"];

export async function showPropertiesDialog(entry: EntryMeta, onChanged?: () => void) {
  const props = await api.getProperties(entry.path).catch((e) => {
    alert(`No se pudieron leer las propiedades: ${e}`);
    return null;
  });
  if (!props) return;

  const container = document.createElement("div");
  container.style.minWidth = "480px";

  const tabBar = document.createElement("div");
  tabBar.className = "prop-tabs";
  container.appendChild(tabBar);

  const panelHost = document.createElement("div");
  panelHost.className = "prop-panel-host";
  container.appendChild(panelHost);

  const TABS = ["General", "Permisos", "Sumas de verificación", "Detalles"] as const;
  const tabBtns: HTMLButtonElement[] = [];
  let loaded = [false, false, false, false];
  let activeIdx = 0;

  TABS.forEach((label, i) => {
    const btn = document.createElement("button");
    btn.className = "prop-tab" + (i === 0 ? " active" : "");
    btn.textContent = label;
    btn.addEventListener("click", () => showTab(i));
    tabBar.appendChild(btn);
    tabBtns.push(btn);
  });

  const generalPanel = document.createElement("div");
  const permsPanel = document.createElement("div");
  const checksumsPanel = document.createElement("div");
  const detailsPanel = document.createElement("div");
  const panels = [generalPanel, permsPanel, checksumsPanel, detailsPanel];

  function showTab(i: number) {
    activeIdx = i;
    tabBtns.forEach((b, idx) => b.classList.toggle("active", idx === i));
    panelHost.innerHTML = "";
    panelHost.appendChild(panels[i]);
    if (!loaded[i]) {
      loaded[i] = true;
      if (i === 2) loadChecksums();
      if (i === 3) loadDetails();
    }
  }

  // --- General ---
  buildGeneralPanel();
  function buildGeneralPanel() {
    generalPanel.innerHTML = `
      <table class="props-table">
        <tr><td>Nombre</td><td class="selectable">${escapeHtml(props!.name)}</td></tr>
        <tr><td>Ruta</td><td class="selectable" style="word-break:break-all">${escapeHtml(props!.path)}</td></tr>
        <tr><td>Tipo</td><td class="selectable">${props!.is_dir ? "Carpeta" : props!.mime ?? "Archivo"}</td></tr>
        <tr><td>Tamaño</td><td class="selectable">${formatBytes(props!.size)}${props!.item_count !== null ? ` · ${props!.item_count} ítems` : ""}</td></tr>
        <tr><td>Modificado</td><td class="selectable">${formatDate(props!.modified)}</td></tr>
        <tr><td>Accedido</td><td class="selectable">${formatDate(props!.accessed)}</td></tr>
      </table>
    `;

    if (!props!.is_dir && props!.mime) {
      const openWithField = document.createElement("div");
      openWithField.className = "field";
      openWithField.style.marginTop = "12px";
      openWithField.innerHTML = `<label>Abre con</label>`;
      const row = document.createElement("div");
      row.style.cssText = "display:flex; align-items:center; gap:8px;";
      const currentLabel = document.createElement("span");
      currentLabel.textContent = "Cargando…";
      currentLabel.className = "dim";
      const changeBtn = document.createElement("button");
      changeBtn.className = "btn";
      changeBtn.textContent = "Cambiar…";
      row.append(currentLabel, changeBtn);
      openWithField.appendChild(row);
      generalPanel.appendChild(openWithField);

      api
        .getDefaultAppForMime(props!.mime)
        .then((app) => {
          currentLabel.textContent = app ? app.name : "Ninguna app asociada";
        })
        .catch(() => {
          currentLabel.textContent = "No se pudo saber";
        });

      changeBtn.addEventListener("click", async () => {
        const rect = changeBtn.getBoundingClientRect();
        const entries = await getOpenWithEntries(entry);
        // Reusa el mismo listado de "Abrir con…" del menú contextual,
        // pero acá cada elección además la deja como predeterminada para
        // el tipo (mimetype) — no solo abre el archivo una vez.
        const apps = await api.listAppsForMime(props!.mime!).catch(() => []);
        showContextMenu(
          rect.left,
          rect.bottom + 4,
          apps.length > 0
            ? apps.map((app) => ({
                type: "item" as const,
                label: app.name,
                onClick: async () => {
                  try {
                    await api.setDefaultAppForMime(props!.mime!, app.id);
                    currentLabel.textContent = app.name;
                  } catch (e) {
                    alert(String(e));
                  }
                },
              }))
            : entries
        );
      });
    }

    // El ícono (de archivo o de carpeta) se cambia acá, sea cual sea el
    // tipo. Por abajo son dos mecanismos DISTINTOS (setFolderIcon usa
    // .directory + gio, algo que Dolphin/Nautilus también entienden;
    // setFileIcon es un sidecar propio de esta app, sin equivalente
    // estándar en Linux para archivos sueltos) pero la UI es una sola.
    const iconField = document.createElement("div");
    iconField.className = "field";
    iconField.style.marginTop = "12px";
    iconField.innerHTML = `<label>Ícono</label>`;
    const iconRow = document.createElement("div");
    iconRow.style.cssText = "display:flex; gap:6px; align-items:center;";
    const changeIconBtn = document.createElement("button");
    changeIconBtn.className = "btn";
    changeIconBtn.textContent = entry.custom_icon ? "Cambiar ícono personalizado…" : "Elegir ícono personalizado…";
    iconRow.appendChild(changeIconBtn);
    let clearIconBtn: HTMLButtonElement | null = null;
    if (entry.custom_icon) {
      clearIconBtn = document.createElement("button");
      clearIconBtn.className = "btn";
      clearIconBtn.textContent = "Quitar";
      iconRow.appendChild(clearIconBtn);
    }
    iconField.appendChild(iconRow);
    const iconNote = document.createElement("p");
    iconNote.className = "dim";
    iconNote.style.cssText = "font-size:11px; margin: 6px 0 0;";
    iconNote.textContent = props!.is_dir
      ? "El ícono de carpeta lo respetan Dolphin y otros programas compatibles con la spec de Freedesktop."
      : "Linux no tiene una forma estándar de guardar un ícono pegado a un archivo suelto — esto solo se ve dentro de Explorador, no en Dolphin ni otros programas.";
    iconField.appendChild(iconNote);
    generalPanel.appendChild(iconField);

    changeIconBtn.addEventListener("click", async () => {
      const chosen = await openDialog({ multiple: false, filters: [{ name: "Íconos", extensions: ["png", "ico", "svg", "jpg", "jpeg"] }] });
      if (!chosen || Array.isArray(chosen)) return;
      try {
        if (props!.is_dir) await api.setFolderIcon(entry.path, chosen);
        else await api.setFileIcon(entry.path, chosen);
        onChanged?.();
      } catch (e) {
        alert(`No se pudo cambiar el ícono: ${e}`);
      }
    });
    clearIconBtn?.addEventListener("click", async () => {
      try {
        if (props!.is_dir) await api.clearFolderIcon(entry.path);
        else await api.clearFileIcon(entry.path);
        onChanged?.();
      } catch (e) {
        alert(String(e));
      }
    });
  }

  // --- Permisos: checkboxes rwx por dueño/grupo/otros, más un campo
  // octal "avanzado" — todo se aplica junto recién al tocar "Aceptar"
  // (ver footer más abajo), no apenas se toca un checkbox. ---
  let pendingOctal = props.mode_octal.padStart(3, "0");
  buildPermsPanel();
  function buildPermsPanel() {
    permsPanel.innerHTML = `
      <table class="props-table" style="margin-bottom:12px;">
        <tr><td>Propietario</td><td class="selectable">${escapeHtml(props!.owner)}</td></tr>
        <tr><td>Grupo</td><td class="selectable">${escapeHtml(props!.group)}</td></tr>
      </table>
    `;

    const execField = document.createElement("label");
    execField.style.cssText = "display:flex; align-items:center; gap:6px; font-size:13px; margin-bottom:14px;";
    const execCheck = document.createElement("input");
    execCheck.type = "checkbox";
    execField.append(execCheck, document.createTextNode("Permitir ejecutar el archivo como programa"));
    permsPanel.appendChild(execField);

    const grid = document.createElement("table");
    grid.className = "perms-grid";
    grid.innerHTML = `
      <tr><td></td><td>Lectura</td><td>Escritura</td><td>Ejecución</td></tr>
      <tr><td>Propietario</td><td data-r="0"></td><td data-w="0"></td><td data-x="0"></td></tr>
      <tr><td>Grupo</td><td data-r="1"></td><td data-w="1"></td><td data-x="1"></td></tr>
      <tr><td>Otros</td><td data-r="2"></td><td data-w="2"></td><td data-x="2"></td></tr>
    `;
    permsPanel.appendChild(grid);

    const checks: HTMLInputElement[][] = [[], [], []]; // [owner/group/other][r,w,x]
    for (let who = 0; who < 3; who++) {
      for (const kind of ["r", "w", "x"] as const) {
        const cell = grid.querySelector<HTMLElement>(`[data-${kind}="${who}"]`)!;
        const cb = document.createElement("input");
        cb.type = "checkbox";
        cell.appendChild(cb);
        checks[who][kind === "r" ? 0 : kind === "w" ? 1 : 2] = cb;
      }
    }

    function digitToBits(d: string): [boolean, boolean, boolean] {
      const n = parseInt(d, 8) || 0;
      return [(n & 4) !== 0, (n & 2) !== 0, (n & 1) !== 0];
    }
    function bitsToDigit(bits: [boolean, boolean, boolean]): string {
      return String((bits[0] ? 4 : 0) | (bits[1] ? 2 : 0) | (bits[2] ? 1 : 0));
    }

    const advancedField = document.createElement("div");
    advancedField.className = "field";
    advancedField.style.marginTop = "14px";
    const advancedToggle = document.createElement("button");
    advancedToggle.className = "btn";
    advancedToggle.textContent = "Permisos avanzados (octal)";
    advancedField.appendChild(advancedToggle);
    const octalRow = document.createElement("div");
    octalRow.style.cssText = "display:none; margin-top:8px;";
    const octalInput = document.createElement("input");
    octalInput.value = pendingOctal;
    octalRow.appendChild(octalInput);
    advancedField.appendChild(octalRow);
    permsPanel.appendChild(advancedField);
    advancedToggle.addEventListener("click", () => {
      octalRow.style.display = octalRow.style.display === "none" ? "block" : "none";
    });

    function syncFromOctal(octal: string) {
      const digits = octal.padStart(3, "0").slice(-3).split("");
      for (let who = 0; who < 3; who++) {
        const [r, w, x] = digitToBits(digits[who]);
        checks[who][0].checked = r;
        checks[who][1].checked = w;
        checks[who][2].checked = x;
      }
      execCheck.checked = digitToBits(digits[0])[2];
      octalInput.value = octal;
      pendingOctal = octal;
    }
    function syncFromChecks() {
      const octal = [0, 1, 2].map((who) => bitsToDigit([checks[who][0].checked, checks[who][1].checked, checks[who][2].checked])).join("");
      octalInput.value = octal;
      pendingOctal = octal;
      execCheck.checked = checks[0][2].checked;
    }

    syncFromOctal(pendingOctal);
    for (const row of checks) for (const cb of row) cb.addEventListener("change", syncFromChecks);
    execCheck.addEventListener("change", () => {
      checks[0][2].checked = execCheck.checked;
      syncFromChecks();
    });
    octalInput.addEventListener("change", () => {
      const clean = octalInput.value.trim().replace(/[^0-7]/g, "").padStart(3, "0").slice(-3);
      syncFromOctal(clean);
    });
  }

  // --- Sumas de verificación ---
  function loadChecksums() {
    if (props!.is_dir) {
      checksumsPanel.innerHTML = `<p class="dim">Las carpetas no tienen suma de verificación — son varios archivos, no uno solo.</p>`;
      return;
    }
    checksumsPanel.innerHTML = `<div class="spinner-row"><span class="spinner"></span><span class="dim">Calculando (lee el archivo entero)…</span></div>`;
    api
      .computeChecksums(entry.path)
      .then((cs) => {
        checksumsPanel.innerHTML = "";
        for (const [label, value] of [
          ["MD5", cs.md5],
          ["SHA-1", cs.sha1],
          ["SHA-256", cs.sha256],
        ] as const) {
          const row = document.createElement("div");
          row.className = "field";
          row.innerHTML = `<label>${label}</label>`;
          const inner = document.createElement("div");
          inner.style.cssText = "display:flex; gap:6px; align-items:center;";
          const valSpan = document.createElement("code");
          valSpan.className = "selectable";
          valSpan.style.cssText = "flex:1; word-break:break-all; font-size:11.5px;";
          valSpan.textContent = value;
          const copyBtn = document.createElement("button");
          copyBtn.className = "icon-btn";
          copyBtn.title = "Copiar";
          copyBtn.innerHTML = icon("copy", 14);
          copyBtn.addEventListener("click", () => writeClipboardText(value).catch((e) => alert(String(e))));
          inner.append(valSpan, copyBtn);
          row.appendChild(inner);
          checksumsPanel.appendChild(row);
        }
      })
      .catch((e) => {
        checksumsPanel.innerHTML = `<p class="dim">No se pudo calcular: ${escapeHtml(String(e))}</p>`;
      });
  }

  // --- Detalles (varían según el tipo — honesto: solo audio e imágenes
  // por ahora, para el resto se dice explícitamente que no hay nada). ---
  function loadDetails() {
    const ext = entry.extension?.toLowerCase();
    if (!props!.is_dir && ext && AUDIO_EXT.includes(ext)) {
      detailsPanel.innerHTML = `<div class="spinner-row"><span class="spinner"></span><span class="dim">Leyendo metadata…</span></div>`;
      api
        .getAudioDetails(entry.path)
        .then((d) => {
          if (!d) {
            detailsPanel.innerHTML = `<p class="dim">No se pudo leer la metadata de este audio.</p>`;
            return;
          }
          const rows = [
            ["Título", d.title],
            ["Artista", d.artist],
            ["Álbum", d.album],
            ["Duración", d.duration_secs != null ? formatDuration(d.duration_secs) : null],
            ["Bitrate", d.bitrate_kbps != null ? `${d.bitrate_kbps} kbps` : null],
            ["Frecuencia de muestreo", d.sample_rate_hz != null ? `${d.sample_rate_hz} Hz` : null],
            ["Canales", d.channels != null ? String(d.channels) : null],
          ].filter(([, v]) => v);
          detailsPanel.innerHTML = `<table class="props-table">${rows
            .map(([k, v]) => `<tr><td>${k}</td><td class="selectable">${escapeHtml(v as string)}</td></tr>`)
            .join("")}</table>`;
        })
        .catch(() => {
          detailsPanel.innerHTML = `<p class="dim">No se pudo leer la metadata de este audio.</p>`;
        });
      return;
    }
    if (!props!.is_dir && ext && IMAGE_EXT.includes(ext)) {
      detailsPanel.innerHTML = `<div class="spinner-row"><span class="spinner"></span><span class="dim">Leyendo la imagen…</span></div>`;
      api
        .getImageDetails(entry.path)
        .then((d) => {
          detailsPanel.innerHTML = d
            ? `<table class="props-table"><tr><td>Dimensiones</td><td class="selectable">${d.width} × ${d.height} px</td></tr></table>`
            : `<p class="dim">No se pudieron leer las dimensiones.</p>`;
        })
        .catch(() => {
          detailsPanel.innerHTML = `<p class="dim">No se pudieron leer las dimensiones.</p>`;
        });
      return;
    }
    detailsPanel.innerHTML = `<p class="dim">No hay detalles adicionales para este tipo de archivo todavía.</p>`;
  }

  // --- Footer: Aceptar (aplica los permisos pendientes) / Cancelar ---
  const footer = document.createElement("div");
  footer.style.justifyContent = "flex-start"; // a pedido: abajo a la IZQUIERDA, no a la derecha
  const saveBtn = document.createElement("button");
  saveBtn.className = "btn primary";
  saveBtn.textContent = "Aceptar";
  const cancelBtn = document.createElement("button");
  cancelBtn.className = "btn";
  cancelBtn.textContent = "Cancelar";
  footer.append(saveBtn, cancelBtn);

  const close = openModal(container, { title: "Propiedades", footer });
  showTab(0);

  cancelBtn.addEventListener("click", close);
  saveBtn.addEventListener("click", async () => {
    if (pendingOctal !== props!.mode_octal) {
      try {
        await api.setPermissions(props!.path, pendingOctal);
        onChanged?.();
      } catch (e) {
        alert(`No se pudo cambiar permisos: ${e}`);
        return;
      }
    }
    close();
  });
}

function formatDuration(totalSecs: number): string {
  const m = Math.floor(totalSecs / 60);
  const s = totalSecs % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}

function escapeHtml(s: string): string {
  const div = document.createElement("div");
  div.textContent = s;
  return div.innerHTML;
}
