// Íconos centralizados — todos de lucide-static (SVG puro, mismo viewBox
// 24x24 y stroke-width 2 en todos), igual que en Sonora. `stroke="currentColor"`
// viene de fábrica, así que se tiñen solos con el `color` CSS del contenedor.

import { env } from "./env";

import folder from "lucide-static/icons/folder.svg?raw";
import folderOpen from "lucide-static/icons/folder-open.svg?raw";
import folderSymlink from "lucide-static/icons/folder-symlink.svg?raw";
import folderDown from "lucide-static/icons/folder-down.svg?raw";
import file from "lucide-static/icons/file.svg?raw";
import fileText from "lucide-static/icons/file-text.svg?raw";
import fileImage from "lucide-static/icons/file-image.svg?raw";
import fileAudio from "lucide-static/icons/file-audio.svg?raw";
import fileVideo from "lucide-static/icons/file-video.svg?raw";
import fileCode from "lucide-static/icons/file-code.svg?raw";
import fileArchive from "lucide-static/icons/file-archive.svg?raw";
import fileSpreadsheet from "lucide-static/icons/file-spreadsheet.svg?raw";
import fileJson from "lucide-static/icons/file-json.svg?raw";
import fileCog from "lucide-static/icons/file-cog.svg?raw";
import terminal from "lucide-static/icons/terminal.svg?raw";
import home from "lucide-static/icons/home.svg?raw";
import hardDrive from "lucide-static/icons/hard-drive.svg?raw";
import download from "lucide-static/icons/download.svg?raw";
import star from "lucide-static/icons/star.svg?raw";
import starOff from "lucide-static/icons/star-off.svg?raw";
import pin from "lucide-static/icons/pin.svg?raw";
import pinOff from "lucide-static/icons/pin-off.svg?raw";
import trash2 from "lucide-static/icons/trash-2.svg?raw";
import rotateCcw from "lucide-static/icons/rotate-ccw.svg?raw";
import copy from "lucide-static/icons/copy.svg?raw";
import scissors from "lucide-static/icons/scissors.svg?raw";
import clipboardPaste from "lucide-static/icons/clipboard-paste.svg?raw";
import pencil from "lucide-static/icons/pencil.svg?raw";
import x from "lucide-static/icons/x.svg?raw";
import xCircle from "lucide-static/icons/x-circle.svg?raw";
import plus from "lucide-static/icons/plus.svg?raw";
import folderPlus from "lucide-static/icons/folder-plus.svg?raw";
import filePlus from "lucide-static/icons/file-plus.svg?raw";
import chevronRight from "lucide-static/icons/chevron-right.svg?raw";
import chevronDown from "lucide-static/icons/chevron-down.svg?raw";
import arrowLeft from "lucide-static/icons/arrow-left.svg?raw";
import arrowRight from "lucide-static/icons/arrow-right.svg?raw";
import arrowUp from "lucide-static/icons/arrow-up.svg?raw";
import search from "lucide-static/icons/search.svg?raw";
import eye from "lucide-static/icons/eye.svg?raw";
import eyeOff from "lucide-static/icons/eye-off.svg?raw";
import grid2x2 from "lucide-static/icons/grid-2x2.svg?raw";
import list from "lucide-static/icons/list.svg?raw";
import settings from "lucide-static/icons/settings.svg?raw";
import info from "lucide-static/icons/info.svg?raw";
import tag from "lucide-static/icons/tag.svg?raw";
import link2 from "lucide-static/icons/link-2.svg?raw";
import ghost from "lucide-static/icons/ghost.svg?raw";
import slidersHorizontal from "lucide-static/icons/sliders-horizontal.svg?raw";
import check from "lucide-static/icons/check.svg?raw";
import alertTriangle from "lucide-static/icons/alert-triangle.svg?raw";
import monitor from "lucide-static/icons/monitor.svg?raw";
import appWindow from "lucide-static/icons/app-window.svg?raw";
import externalLink from "lucide-static/icons/external-link.svg?raw";
import gamepad2 from "lucide-static/icons/gamepad-2.svg?raw";
import box from "lucide-static/icons/box.svg?raw";
import packageIcon from "lucide-static/icons/package.svg?raw";
import package2 from "lucide-static/icons/package-2.svg?raw";
import refreshCw from "lucide-static/icons/refresh-cw.svg?raw";
import moreVertical from "lucide-static/icons/more-vertical.svg?raw";
import gripVertical from "lucide-static/icons/grip-vertical.svg?raw";
import panelLeft from "lucide-static/icons/panel-left.svg?raw";
import columns2 from "lucide-static/icons/columns-2.svg?raw";
import layers from "lucide-static/icons/layers.svg?raw";
import filterIcon from "lucide-static/icons/filter.svg?raw";
import image from "lucide-static/icons/image.svg?raw";
import music from "lucide-static/icons/music.svg?raw";
import video from "lucide-static/icons/video.svg?raw";
import archive from "lucide-static/icons/archive.svg?raw";
import type from "lucide-static/icons/type.svg?raw";
import squareTerminal from "lucide-static/icons/square-terminal.svg?raw";
import bookmark from "lucide-static/icons/folder-bookmark.svg?raw";
import editSquare from "lucide-static/icons/square-pen.svg?raw";
import layoutTable from "lucide-static/icons/table.svg?raw";
import minus from "lucide-static/icons/minus.svg?raw";
import square from "lucide-static/icons/square.svg?raw";

export const ICONS = {
  folder, folderOpen, folderSymlink, folderDown,
  file, fileText, fileImage, fileAudio, fileVideo, fileCode, fileArchive,
  fileSpreadsheet, fileJson, fileCog,
  terminal, home, hardDrive, download,
  star, starOff, pin, pinOff, trash2, rotateCcw, copy, scissors, clipboardPaste,
  pencil, x, xCircle, plus, folderPlus, filePlus,
  chevronRight, chevronDown, arrowLeft, arrowRight, arrowUp,
  search, eye, eyeOff, grid2x2, list, settings, info, tag, link2, ghost,
  slidersHorizontal, check, alertTriangle, monitor, appWindow, externalLink,
  gamepad2, box, packageIcon, package2, refreshCw, moreVertical, gripVertical,
  panelLeft, columns2, layers, filterIcon, image, music, video, archive, type,
  squareTerminal, bookmark, editSquare, layoutTable, minus, square,
} as const;

export type IconName = keyof typeof ICONS;

export function icon(name: IconName, sizePx = 18): string {
  return ICONS[name].replace(
    /<svg\s/,
    `<svg width="${sizePx}" height="${sizePx}" style="display:block;flex-shrink:0;" `
  );
}

const EXT_ICON: Record<string, IconName> = {
  // imágenes
  jpg: "fileImage", jpeg: "fileImage", png: "fileImage", gif: "fileImage",
  webp: "fileImage", svg: "fileImage", bmp: "fileImage", ico: "fileImage",
  avif: "fileImage", heic: "fileImage", tiff: "fileImage",
  // audio
  mp3: "fileAudio", wav: "fileAudio", flac: "fileAudio", ogg: "fileAudio",
  m4a: "fileAudio", opus: "fileAudio", aac: "fileAudio",
  // video
  mp4: "fileVideo", mkv: "fileVideo", webm: "fileVideo", avi: "fileVideo",
  mov: "fileVideo", flv: "fileVideo",
  // documentos
  pdf: "fileText", doc: "fileText", docx: "fileText", odt: "fileText",
  txt: "fileText", md: "fileText", rtf: "fileText",
  xls: "fileSpreadsheet", xlsx: "fileSpreadsheet", csv: "fileSpreadsheet", ods: "fileSpreadsheet",
  ppt: "fileText", pptx: "fileText", odp: "fileText",
  // código
  js: "fileCode", ts: "fileCode", tsx: "fileCode", jsx: "fileCode",
  rs: "fileCode", py: "fileCode", c: "fileCode", cpp: "fileCode", h: "fileCode",
  html: "fileCode", css: "fileCode", go: "fileCode", java: "fileCode",
  sh: "squareTerminal", bash: "squareTerminal", fish: "squareTerminal", zsh: "squareTerminal",
  json: "fileJson", toml: "fileCode", yaml: "fileCode", yml: "fileCode", xml: "fileCode",
  // comprimidos
  zip: "fileArchive", rar: "fileArchive", tar: "fileArchive", gz: "fileArchive",
  "7z": "fileArchive", xz: "fileArchive", bz2: "fileArchive",
  // ejecutables / config
  appimage: "box", desktop: "appWindow", deb: "package2", rpm: "package2",
  conf: "fileCog", ini: "fileCog", cfg: "fileCog",
};

/** Ícono de las carpetas especiales del usuario (Descargas, Imágenes...),
 * reconocidas por ruta exacta contra lo que resolvió `get_user_dirs` en el
 * backend (respeta si están en otro idioma o se movieron). No se aplica si
 * la carpeta tiene ícono personalizado — ese lo maneja el caller viendo
 * `entry.custom_icon` antes de llegar acá. */
function specialFolderIcon(path: string): IconName | null {
  const dirs = env.userDirs;
  if (!dirs) return null;
  if (path === dirs.home) return "home";
  if (dirs.download && path === dirs.download) return "folderDown";
  if (dirs.desktop && path === dirs.desktop) return "monitor";
  if (dirs.pictures && path === dirs.pictures) return "image";
  if (dirs.music && path === dirs.music) return "music";
  if (dirs.videos && path === dirs.videos) return "video";
  return null;
}

export function iconForExtension(extension: string | null): IconName {
  const ext = extension?.toLowerCase() ?? "";
  return EXT_ICON[ext] ?? "file";
}

export function iconForEntry(entry: { is_dir: boolean; is_symlink: boolean; extension: string | null; path: string }): IconName {
  if (entry.is_dir) {
    if (entry.is_symlink) return "folderSymlink";
    return specialFolderIcon(entry.path) ?? "folder";
  }
  return iconForExtension(entry.extension);
}
