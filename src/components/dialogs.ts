// Modales genéricos reutilizables: prompt de texto y confirmación. El resto
// de los diálogos (propiedades, preview, reglas, apps) arman su propio
// modal con openModal() pero contenido a medida.

import { icon } from "../lib/icons";

export function openModal(bodyEl: HTMLElement, opts: { title: string; footer?: HTMLElement }): () => void {
  const backdrop = document.createElement("div");
  backdrop.className = "modal-backdrop";
  const modal = document.createElement("div");
  modal.className = "modal";

  const header = document.createElement("div");
  header.className = "modal-header";
  header.innerHTML = `<span>${opts.title}</span>`;
  const closeBtn = document.createElement("button");
  closeBtn.className = "icon-btn close-x";
  closeBtn.innerHTML = icon("x", 16);
  header.appendChild(closeBtn);

  const body = document.createElement("div");
  body.className = "modal-body";
  body.appendChild(bodyEl);

  modal.appendChild(header);
  modal.appendChild(body);
  if (opts.footer) {
    opts.footer.classList.add("modal-footer");
    modal.appendChild(opts.footer);
  }
  backdrop.appendChild(modal);
  document.body.appendChild(backdrop);

  function close() {
    backdrop.remove();
    document.removeEventListener("keydown", onKey);
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") close();
  }
  document.addEventListener("keydown", onKey);
  closeBtn.addEventListener("click", close);
  backdrop.addEventListener("click", (e) => {
    if (e.target === backdrop) close();
  });

  return close;
}

export function promptDialog(opts: {
  title: string;
  label: string;
  initialValue?: string;
  confirmLabel?: string;
  selectStem?: boolean; // selecciona el nombre sin la extensión, útil para renombrar
}): Promise<string | null> {
  return new Promise((resolve) => {
    const body = document.createElement("div");
    const field = document.createElement("div");
    field.className = "field";
    field.innerHTML = `<label>${opts.label}</label>`;
    const input = document.createElement("input");
    input.type = "text";
    input.value = opts.initialValue ?? "";
    field.appendChild(input);
    body.appendChild(field);

    const footer = document.createElement("div");
    const cancelBtn = document.createElement("button");
    cancelBtn.className = "btn";
    cancelBtn.textContent = "Cancelar";
    const okBtn = document.createElement("button");
    okBtn.className = "btn primary";
    okBtn.textContent = opts.confirmLabel ?? "Aceptar";
    footer.appendChild(cancelBtn);
    footer.appendChild(okBtn);

    let resolved = false;
    const close = openModal(body, { title: opts.title, footer });

    function finish(value: string | null) {
      if (resolved) return;
      resolved = true;
      close();
      resolve(value);
    }

    // F2 dos veces: la primera abre el diálogo con el nombre (sin
    // extensión) seleccionado — igual que renombrar en cualquier
    // explorador. Volver a apretar F2 CON el diálogo abierto salta a
    // seleccionar solo la extensión, para cambiarla rápido sin tocar el
    // mouse.
    let selectingExtension = false;
    function selectStem() {
      const dot = input.value.lastIndexOf(".");
      input.setSelectionRange(0, dot > 0 ? dot : input.value.length);
    }
    function selectExtension() {
      const dot = input.value.lastIndexOf(".");
      if (dot > 0 && dot < input.value.length - 1) {
        input.setSelectionRange(dot + 1, input.value.length);
      } else {
        selectStem(); // no hay extensión de verdad, no tiene sentido "elegirla"
      }
    }

    cancelBtn.addEventListener("click", () => finish(null));
    okBtn.addEventListener("click", () => finish(input.value.trim() || null));
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        finish(input.value.trim() || null);
      } else if (e.key === "F2" && opts.selectStem) {
        e.preventDefault();
        selectingExtension = !selectingExtension;
        if (selectingExtension) selectExtension();
        else selectStem();
      }
    });

    setTimeout(() => {
      input.focus();
      if (opts.selectStem) selectStem();
      else input.select();
    }, 0);
  });
}

export function confirmDialog(opts: {
  title: string;
  message: string;
  confirmLabel?: string;
  danger?: boolean;
}): Promise<boolean> {
  return new Promise((resolve) => {
    const body = document.createElement("div");
    body.textContent = opts.message;

    const footer = document.createElement("div");
    const cancelBtn = document.createElement("button");
    cancelBtn.className = "btn";
    cancelBtn.textContent = "Cancelar";
    const okBtn = document.createElement("button");
    okBtn.className = opts.danger ? "btn danger" : "btn primary";
    okBtn.textContent = opts.confirmLabel ?? "Confirmar";
    footer.appendChild(cancelBtn);
    footer.appendChild(okBtn);

    let resolved = false;
    const close = openModal(body, { title: opts.title, footer });
    function finish(v: boolean) {
      if (resolved) return;
      resolved = true;
      close();
      resolve(v);
    }
    cancelBtn.addEventListener("click", () => finish(false));
    okBtn.addEventListener("click", () => finish(true));
    setTimeout(() => okBtn.focus(), 0);
  });
}

/** Como confirmDialog, pero con un checkbox extra abajo del mensaje (ej.
 * "no volver a preguntar por esta sesión") — devuelve los dos estados por
 * separado en vez de solo el booleano de confirmar. */
export function confirmDialogWithCheckbox(opts: {
  title: string;
  message: string;
  checkboxLabel: string;
  confirmLabel?: string;
  danger?: boolean;
}): Promise<{ confirmed: boolean; checked: boolean }> {
  return new Promise((resolve) => {
    const body = document.createElement("div");
    const msg = document.createElement("p");
    msg.style.marginTop = "0";
    msg.textContent = opts.message;
    body.appendChild(msg);
    const label = document.createElement("label");
    label.style.cssText = "display:flex; align-items:center; gap:6px; font-size:12.5px; color:var(--text-dim);";
    const checkbox = document.createElement("input");
    checkbox.type = "checkbox";
    label.append(checkbox, document.createTextNode(opts.checkboxLabel));
    body.appendChild(label);

    const footer = document.createElement("div");
    const cancelBtn = document.createElement("button");
    cancelBtn.className = "btn";
    cancelBtn.textContent = "Cancelar";
    const okBtn = document.createElement("button");
    okBtn.className = opts.danger ? "btn danger" : "btn primary";
    okBtn.textContent = opts.confirmLabel ?? "Confirmar";
    footer.append(cancelBtn, okBtn);

    let resolved = false;
    const close = openModal(body, { title: opts.title, footer });
    function finish(confirmed: boolean) {
      if (resolved) return;
      resolved = true;
      close();
      resolve({ confirmed, checked: checkbox.checked });
    }
    cancelBtn.addEventListener("click", () => finish(false));
    okBtn.addEventListener("click", () => finish(true));
    setTimeout(() => okBtn.focus(), 0);
  });
}

export function textAreaDialog(opts: {
  title: string;
  label: string;
  initialValue?: string;
}): Promise<string | null> {
  return new Promise((resolve) => {
    const body = document.createElement("div");
    const field = document.createElement("div");
    field.className = "field";
    field.innerHTML = `<label>${opts.label}</label>`;
    const textarea = document.createElement("textarea");
    textarea.value = opts.initialValue ?? "";
    field.appendChild(textarea);
    body.appendChild(field);

    const footer = document.createElement("div");
    const cancelBtn = document.createElement("button");
    cancelBtn.className = "btn";
    cancelBtn.textContent = "Cancelar";
    const okBtn = document.createElement("button");
    okBtn.className = "btn primary";
    okBtn.textContent = "Guardar";
    footer.appendChild(cancelBtn);
    footer.appendChild(okBtn);

    let resolved = false;
    const close = openModal(body, { title: opts.title, footer });
    function finish(v: string | null) {
      if (resolved) return;
      resolved = true;
      close();
      resolve(v);
    }
    cancelBtn.addEventListener("click", () => finish(null));
    okBtn.addEventListener("click", () => finish(textarea.value));
    setTimeout(() => textarea.focus(), 0);
  });
}
