// Entrada de "cajas" (chips) para listas cortas de texto — reemplaza a
// escribir todo separado por comas en un solo <input> (bug/pedido real:
// "el sistema de relación de archivos no es tan intuitivo, que sean cajas
// distintas en vez de separar por coma"). Enter/coma/Tab confirma la caja
// actual, Backspace con el campo vacío borra la última.

export interface ChipInputHandle {
  el: HTMLElement;
  getValues: () => string[];
}

export function createChipInput(opts: { placeholder?: string; lockedPrefix?: string; initial?: string[] }): ChipInputHandle {
  const el = document.createElement("div");
  el.className = "chip-input";
  const values: string[] = [...(opts.initial ?? [])];

  const input = document.createElement("input");
  input.placeholder = opts.placeholder ?? "";
  input.className = "chip-input-field";

  if (opts.lockedPrefix) {
    // El "archivo." fijo, con menos contraste — deja clarísimo que cada
    // caja de acá es SOLO la extensión, no el nombre entero.
    const lockedChip = document.createElement("span");
    lockedChip.className = "chip chip-locked";
    lockedChip.textContent = opts.lockedPrefix;
    el.appendChild(lockedChip);
  }
  el.appendChild(input);

  function renderChips() {
    el.querySelectorAll(".chip:not(.chip-locked)").forEach((c) => c.remove());
    for (const v of values) {
      const chip = document.createElement("span");
      chip.className = "chip";
      const label = document.createElement("span");
      label.textContent = v;
      chip.appendChild(label);
      const rm = document.createElement("button");
      rm.type = "button";
      rm.className = "chip-remove";
      rm.textContent = "×";
      rm.addEventListener("click", () => {
        const idx = values.indexOf(v);
        if (idx !== -1) values.splice(idx, 1);
        renderChips();
      });
      chip.appendChild(rm);
      el.insertBefore(chip, input);
    }
  }
  renderChips();

  function commitPending() {
    const raw = input.value.trim().replace(/^\.+/, "");
    input.value = "";
    if (raw && !values.includes(raw)) {
      values.push(raw);
      renderChips();
    }
  }

  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter" || e.key === "," || e.key === "Tab") {
      if (input.value.trim()) {
        e.preventDefault();
        commitPending();
      }
    } else if (e.key === "Backspace" && input.value === "" && values.length > 0) {
      values.pop();
      renderChips();
    }
  });
  input.addEventListener("blur", () => commitPending());
  el.addEventListener("click", (e) => {
    if (e.target === el) input.focus();
  });

  return { el, getValues: () => [...values] };
}
