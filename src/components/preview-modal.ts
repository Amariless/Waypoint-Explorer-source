import { convertFileSrc } from "@tauri-apps/api/core";
import type { EntryMeta } from "../lib/types";
import { api } from "../lib/invoke";
import { openModal } from "./dialogs";

const IMAGE_EXT = ["jpg", "jpeg", "png", "gif", "webp", "bmp", "svg", "avif", "ico"];
const AUDIO_EXT = ["mp3", "wav", "flac", "ogg", "m4a", "opus", "aac"];
const VIDEO_EXT = ["mp4", "webm", "mkv", "mov", "avi"];
const TEXT_EXT = ["txt", "md", "json", "toml", "yaml", "yml", "xml", "log", "csv", "ini", "conf", "sh", "js", "ts", "rs", "py", "html", "css"];

/** Usado para no ofrecer "Vista previa" en el menú de tipos que de
 * cualquier forma van a caer en el mensaje de "no hay vista previa". */
export function isPreviewable(extension: string | null): boolean {
  const ext = extension?.toLowerCase() ?? "";
  return ext === "pdf" || IMAGE_EXT.includes(ext) || AUDIO_EXT.includes(ext) || VIDEO_EXT.includes(ext) || TEXT_EXT.includes(ext);
}

export async function showPreview(entry: EntryMeta) {
  const body = document.createElement("div");
  body.className = "preview-body";
  const ext = entry.extension?.toLowerCase() ?? "";
  const src = convertFileSrc(entry.path);

  if (IMAGE_EXT.includes(ext)) {
    const img = document.createElement("img");
    img.src = src;
    body.appendChild(img);
  } else if (AUDIO_EXT.includes(ext)) {
    const audio = document.createElement("audio");
    audio.src = src;
    audio.controls = true;
    audio.autoplay = false;
    body.appendChild(audio);
  } else if (VIDEO_EXT.includes(ext)) {
    const video = document.createElement("video");
    video.src = src;
    video.controls = true;
    body.appendChild(video);
  } else if (ext === "pdf") {
    const embed = document.createElement("embed");
    embed.setAttribute("src", src);
    embed.setAttribute("type", "application/pdf");
    embed.style.width = "80vw";
    embed.style.height = "70vh";
    embed.style.background = "#fff";
    body.appendChild(embed);
    const note = document.createElement("div");
    note.style.cssText = "position:absolute;bottom:8px;color:#888;font-size:11px;";
    body.appendChild(note);
  } else if (TEXT_EXT.includes(ext)) {
    const pre = document.createElement("pre");
    pre.textContent = "Cargando...";
    body.appendChild(pre);
    fetch(src)
      .then((r) => r.text())
      .then((text) => {
        pre.textContent = text.length > 200_000 ? text.slice(0, 200_000) + "\n\n[recortado…]" : text;
      })
      .catch(() => {
        pre.textContent = "No se pudo leer el archivo como texto.";
      });
  } else {
    const fallback = document.createElement("div");
    fallback.style.cssText = "color:#ccc;padding:40px;text-align:center;";
    fallback.innerHTML = `<p>No hay vista previa disponible para <b>.${ext || "?"}</b>.</p>`;
    const openBtn = document.createElement("button");
    openBtn.className = "btn primary";
    openBtn.textContent = "Abrir";
    openBtn.addEventListener("click", () => api.openPath(entry.path));
    fallback.appendChild(document.createElement("br"));
    fallback.appendChild(openBtn);
    body.appendChild(fallback);
  }

  openModal(body, { title: entry.name });
}
