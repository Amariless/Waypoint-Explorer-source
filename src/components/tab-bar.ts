import { icon } from "../lib/icons";
import { baseName } from "../lib/format";
import { closeTab, getState, newTab, setActiveTab, SIMPLE_VIEW_PATH, TRASH_VIEW_PATH } from "../lib/store";

function labelFor(path: string): string {
  if (path === SIMPLE_VIEW_PATH) return "Vista simple";
  if (path === TRASH_VIEW_PATH) return "Papelera";
  return baseName(path) || path;
}

export function createTabBar(): HTMLElement {
  const el = document.createElement("div");
  el.className = "tab-bar";

  function render() {
    el.innerHTML = "";
    const { tabs, activeTabId } = getState();
    for (const tab of tabs) {
      const tabEl = document.createElement("div");
      tabEl.className = "tab" + (tab.id === activeTabId ? " active" : "");
      tabEl.title = tab.path;
      tabEl.innerHTML = `<span class="name">${labelFor(tab.path)}</span>`;
      const closeBtn = document.createElement("span");
      closeBtn.className = "icon-btn close-tab";
      closeBtn.style.width = "18px";
      closeBtn.style.height = "18px";
      closeBtn.innerHTML = icon("x", 12);
      closeBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        closeTab(tab.id);
      });
      tabEl.appendChild(closeBtn);
      tabEl.addEventListener("click", () => setActiveTab(tab.id));
      tabEl.addEventListener("mousedown", (e) => {
        if (e.button === 1) {
          e.preventDefault();
          closeTab(tab.id);
        }
      });
      el.appendChild(tabEl);
    }
    const newBtn = document.createElement("button");
    newBtn.className = "icon-btn new-tab-btn";
    newBtn.title = "Nueva pestaña (Ctrl+T)";
    newBtn.innerHTML = icon("plus", 15);
    newBtn.addEventListener("click", () => newTab());
    el.appendChild(newBtn);
  }

  render();
  return Object.assign(el, { render });
}
