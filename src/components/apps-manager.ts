import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { icon } from "../lib/icons";
import { api } from "../lib/invoke";
import { openModal, promptDialog, confirmDialog } from "./dialogs";
import { showContextMenu } from "./context-menu";
import { preloadIcons, getCachedIconDataUrl } from "../lib/icon-data-cache";
import type { AppEntry, AppGroupDef } from "../lib/types";

export async function showAppsManager() {
  const body = document.createElement("div");
  body.style.minWidth = "500px";

  const desc = document.createElement("p");
  desc.className = "dim";
  desc.style.marginTop = "0";
  desc.textContent =
    "Renombrá, cambiale el ícono y organizá en carpetas propias las apps instaladas — para diferenciar rápido las que son tiendas, actualizadores, launchers, etc. Los cambios son locales (no tocan el paquete original) y se pueden deshacer.";
  body.appendChild(desc);

  const controlsRow = document.createElement("div");
  controlsRow.style.cssText = "display:flex; gap:6px; margin-bottom:8px;";
  const searchInput = document.createElement("input");
  searchInput.placeholder = "Filtrar…";
  searchInput.style.flex = "1";
  const groupSelect = document.createElement("select");
  const newGroupBtn = document.createElement("button");
  newGroupBtn.className = "icon-btn";
  newGroupBtn.title = "Nueva carpeta de apps";
  newGroupBtn.innerHTML = icon("folderPlus", 15);
  const renameGroupBtn = document.createElement("button");
  renameGroupBtn.className = "icon-btn";
  renameGroupBtn.title = "Renombrar carpeta";
  renameGroupBtn.innerHTML = icon("pencil", 14);
  const deleteGroupBtn = document.createElement("button");
  deleteGroupBtn.className = "icon-btn";
  deleteGroupBtn.title = "Eliminar carpeta";
  deleteGroupBtn.innerHTML = icon("trash2", 14);
  controlsRow.append(searchInput, groupSelect, newGroupBtn, renameGroupBtn, deleteGroupBtn);
  body.appendChild(controlsRow);

  const list = document.createElement("div");
  list.style.cssText = "max-height: 50vh; overflow-y: auto;";
  body.appendChild(list);

  let apps: AppEntry[] = [];
  let groups: AppGroupDef[] = [];

  async function loadAll() {
    [apps, groups] = await Promise.all([api.listApps(), api.listAppGroups()]);
    await preloadIcons(apps.map((a) => a.icon_path));
    renderGroupSelect();
    render();
  }

  function renderGroupSelect() {
    const current = groupSelect.value;
    groupSelect.innerHTML = `<option value="">Todas las apps</option>`;
    for (const g of groups) {
      const opt = document.createElement("option");
      opt.value = g.id;
      opt.textContent = `📁 ${g.name} (${g.app_ids.length})`;
      groupSelect.appendChild(opt);
    }
    if (groups.some((g) => g.id === current)) groupSelect.value = current;
    const hasGroup = !!groupSelect.value;
    renameGroupBtn.style.display = hasGroup ? "flex" : "none";
    deleteGroupBtn.style.display = hasGroup ? "flex" : "none";
  }

  function currentGroup(): AppGroupDef | undefined {
    return groups.find((g) => g.id === groupSelect.value);
  }

  function render() {
    list.innerHTML = "";
    const q = searchInput.value.trim().toLowerCase();
    const group = currentGroup();
    const visible = apps.filter((app) => {
      if (q && !app.name.toLowerCase().includes(q) && !app.original_name.toLowerCase().includes(q)) return false;
      if (group && !group.app_ids.includes(app.id)) return false;
      return true;
    });

    for (const app of visible) {
      const row = document.createElement("div");
      row.className = "app-row";
      const iconDataUrl = app.icon_path ? getCachedIconDataUrl(app.icon_path) : null;
      const iconHtml = iconDataUrl
        ? `<img src="${iconDataUrl}" alt="" width="28" height="28" style="flex-shrink:0;object-fit:contain;" />`
        : icon("appWindow", 28);
      row.innerHTML = `
        ${iconHtml}
        <div class="app-name">
          <div>${escapeHtml(app.name)}</div>
          ${app.is_user_override ? `<div class="app-original">originalmente "${escapeHtml(app.original_name)}"</div>` : ""}
        </div>
      `;
      row.addEventListener("dblclick", () => api.launchApp(app.exec).catch((e) => alert(String(e))));

      const openBtn = mkBtn("externalLink", "Abrir", () => api.launchApp(app.exec).catch((e) => alert(String(e))));
      const iconBtn = mkBtn("image", "Cambiar ícono…", async () => {
        const chosen = await openDialog({ multiple: false, filters: [{ name: "Íconos", extensions: ["png", "ico", "svg", "jpg", "jpeg"] }] });
        if (!chosen || Array.isArray(chosen)) return;
        await api.setAppIcon(app.id, chosen).catch((e) => alert(String(e)));
        loadAll();
      });
      const renameBtn = mkBtn("pencil", "Renombrar", async () => {
        const newName = await promptDialog({ title: "Renombrar app", label: "Nuevo nombre", initialValue: app.name });
        if (!newName) return;
        await api.renameApp(app.id, newName);
        loadAll();
      });
      row.append(openBtn, iconBtn, renameBtn);

      if (app.is_user_override) {
        row.appendChild(
          mkBtn("rotateCcw", "Restaurar nombre e ícono originales", async () => {
            await api.resetAppName(app.id);
            loadAll();
          })
        );
      }

      const uninstallBtn = mkBtn("trash2", "Desinstalar", async () => {
        const ok = await confirmDialog({
          title: "Desinstalar",
          message: app.is_flatpak
            ? `Se va a desinstalar "${app.name}" (Flatpak). ¿Continuar?`
            : `Esto abre una terminal con el comando de pacman para desinstalar "${app.name}" — vas a tener que confirmar ahí con tu contraseña. ¿Continuar?`,
          confirmLabel: "Desinstalar",
          danger: true,
        });
        if (!ok) return;
        try {
          const result = await api.uninstallApp(app.id, app.is_flatpak);
          alert(result);
          loadAll();
        } catch (e) {
          alert(String(e));
        }
      });
      uninstallBtn.classList.add("danger-hover");
      row.appendChild(uninstallBtn);

      if (group) {
        row.appendChild(
          mkBtn("xCircle", `Quitar de "${group.name}"`, async () => {
            await api.setAppInGroup(group.id, app.id, false);
            loadAll();
          })
        );
      } else {
        row.appendChild(
          mkBtn("folderPlus", "Agregar a una carpeta…", (e) => {
            const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
            if (groups.length === 0) {
              addToNewGroup(app.id);
              return;
            }
            showContextMenu(
              rect.left,
              rect.bottom + 4,
              groups.map((g) => ({
                type: "item" as const,
                label: g.app_ids.includes(app.id) ? `✓ ${g.name}` : g.name,
                iconName: "bookmark" as const,
                onClick: async () => {
                  await api.setAppInGroup(g.id, app.id, !g.app_ids.includes(app.id));
                  loadAll();
                },
              }))
            );
          })
        );
      }

      list.appendChild(row);
    }
    if (list.children.length === 0) {
      list.innerHTML = `<div class="dim" style="padding:10px">Sin resultados.</div>`;
    }
  }

  async function addToNewGroup(appId: string) {
    const name = await promptDialog({ title: "Nueva carpeta de apps", label: "Nombre" });
    if (!name) return;
    const group = await api.createAppGroup(name);
    await api.setAppInGroup(group.id, appId, true);
    loadAll();
  }

  function mkBtn(name: Parameters<typeof icon>[0], title: string, onClick: (e: Event) => void): HTMLButtonElement {
    const btn = document.createElement("button");
    btn.className = "icon-btn";
    btn.title = title;
    btn.innerHTML = icon(name, 14);
    btn.addEventListener("click", onClick);
    return btn;
  }

  searchInput.addEventListener("input", render);
  groupSelect.addEventListener("change", () => {
    renameGroupBtn.style.display = groupSelect.value ? "flex" : "none";
    deleteGroupBtn.style.display = groupSelect.value ? "flex" : "none";
    render();
  });
  newGroupBtn.addEventListener("click", async () => {
    const name = await promptDialog({ title: "Nueva carpeta de apps", label: "Nombre" });
    if (!name) return;
    const group = await api.createAppGroup(name);
    await loadAll();
    groupSelect.value = group.id;
    render();
    renameGroupBtn.style.display = "flex";
    deleteGroupBtn.style.display = "flex";
  });
  renameGroupBtn.addEventListener("click", async () => {
    const group = currentGroup();
    if (!group) return;
    const name = await promptDialog({ title: "Renombrar carpeta", label: "Nombre", initialValue: group.name });
    if (!name) return;
    await api.renameAppGroup(group.id, name);
    loadAll();
  });
  deleteGroupBtn.addEventListener("click", async () => {
    const group = currentGroup();
    if (!group) return;
    const ok = await confirmDialog({ title: "Eliminar carpeta", message: `¿Eliminar "${group.name}"? Las apps no se desinstalan, solo deja de existir la carpeta.`, danger: true });
    if (!ok) return;
    await api.deleteAppGroup(group.id);
    groupSelect.value = "";
    loadAll();
  });

  function escapeHtml(s: string): string {
    const div = document.createElement("div");
    div.textContent = s;
    return div.innerHTML;
  }

  loadAll();
  openModal(body, { title: "Aplicaciones instaladas" });
}
