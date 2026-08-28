// Tipos espejo de las structs serde en src-tauri/src/*.rs — si cambia algún
// campo de un lado, hay que cambiarlo del otro (no hay generación automática).

export interface EntryMeta {
  name: string;
  path: string;
  is_dir: boolean;
  is_symlink: boolean;
  symlink_target: string | null;
  size: number;
  modified: number; // unix ms
  extension: string | null;
  mime: string | null;
  dotfile_hidden: boolean;
  app_hidden: boolean;
  note: string | null;
  custom_icon: string | null;
  icon_path: string | null;
  accessible: boolean;
  executable: boolean;
}

export interface Properties {
  path: string;
  name: string;
  is_dir: boolean;
  size: number;
  size_on_disk_note: string;
  owner: string;
  group: string;
  mode_octal: string;
  readable: boolean;
  writable: boolean;
  executable: boolean;
  modified: number;
  accessed: number;
  mime: string | null;
  item_count: number | null;
}

export interface TrashEntry {
  id: string;
  name: string;
  original_path: string;
  deleted_at: number;
}

export interface DriveInfo {
  mount_point: string;
  label: string;
  total_bytes: number;
  free_bytes: number;
}

export interface Bookmark {
  id: string;
  name: string;
  path: string;
}

export type RuleKind =
  | { kind: "SameStem"; extensions: string[] }
  | { kind: "SuffixGroup"; strip_suffixes: string[] };

export interface RelationRule {
  id: string;
  name: string;
  kind: RuleKind;
  cascade_delete: boolean;
  cascade_move: boolean;
  enabled: boolean;
}

export interface AppEntry {
  id: string;
  name: string;
  original_name: string;
  exec: string;
  icon: string | null;
  icon_path: string | null;
  categories: string[];
  mime_types: string[];
  no_display: boolean;
  path: string;
  is_user_override: boolean;
  is_flatpak: boolean;
}

export interface AppGroupDef {
  id: string;
  name: string;
  app_ids: string[];
}

export interface ShortcutsConfig {
  open_explorer: string;
}

export interface InstalledItem {
  name: string;
  path: string;
  icon_path: string | null;
  app_id: string | null;
}

export interface AppGroup {
  source: string;
  items: InstalledItem[];
}

export interface SimpleView {
  downloads_dir: string | null;
  downloads: EntryMeta[];
  installed: AppGroup[];
}

export interface SizeEntry {
  name: string;
  path: string;
  size: number;
  is_dir: boolean;
  is_other_fs: boolean;
}

export interface DuplicateGroup {
  size: number;
  paths: string[];
}

export interface DevUpdaterConfig {
  dev_folder: string | null;
}

export interface UserDirs {
  home: string;
  desktop: string | null;
  download: string | null;
  documents: string | null;
  music: string | null;
  pictures: string | null;
  videos: string | null;
  public: string | null;
  templates: string | null;
}

/** Grupo calculado en el frontend a partir de EntryMeta[] + RelationRule[]. */
export interface FileGroup {
  primary: EntryMeta;
  secondary: EntryMeta[];
  ruleId: string | null;
  ruleCascadeDelete: boolean;
  ruleCascadeMove: boolean;
}

export interface KdeConnectDevice {
  id: string;
  name: string;
}

export interface Checksums {
  md5: string;
  sha1: string;
  sha256: string;
}

export interface AudioDetails {
  title: string | null;
  artist: string | null;
  album: string | null;
  duration_secs: number | null;
  bitrate_kbps: number | null;
  sample_rate_hz: number | null;
  channels: number | null;
}

export interface ImageDetails {
  width: number;
  height: number;
}
