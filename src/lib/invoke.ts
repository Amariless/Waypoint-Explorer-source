// Wrapper tipado sobre @tauri-apps/api — un método por comando de Rust,
// mismo patrón que src/lib/invoke.ts en Sonora.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AppEntry,
  AppGroupDef,
  Bookmark,
  DevUpdaterConfig,
  DriveInfo,
  AudioDetails,
  Checksums,
  DuplicateGroup,
  EntryMeta,
  ImageDetails,
  KdeConnectDevice,
  Properties,
  RelationRule,
  ShortcutsConfig,
  SimpleView,
  SizeEntry,
  TrashEntry,
  UserDirs,
} from "./types";

export const api = {
  listDir: (path: string) => invoke<EntryMeta[]>("list_dir", { path }),
  getProperties: (path: string) => invoke<Properties>("get_properties", { path }),
  setPermissions: (path: string, modeOctal: string) =>
    invoke<void>("set_permissions", { path, modeOctal }),
  getDefaultAppForMime: (mime: string) => invoke<AppEntry | null>("get_default_app_for_mime", { mime }),
  setDefaultAppForMime: (mime: string, desktopId: string) =>
    invoke<void>("set_default_app_for_mime", { mime, desktopId }),
  computeChecksums: (path: string) => invoke<Checksums>("compute_checksums", { path }),
  getAudioDetails: (path: string) => invoke<AudioDetails | null>("get_audio_details", { path }),
  getImageDetails: (path: string) => invoke<ImageDetails | null>("get_image_details", { path }),
  renamePath: (path: string, newName: string) =>
    invoke<string>("rename_path", { path, newName }),
  changeExtension: (path: string, newExtension: string) =>
    invoke<string>("change_extension", { path, newExtension }),
  createDir: (parent: string, name: string) => invoke<string>("create_dir", { parent, name }),
  createFile: (parent: string, name: string) => invoke<string>("create_file", { parent, name }),
  newFromTemplate: (templatePath: string, destDir: string, name: string) =>
    invoke<string>("new_from_template", { templatePath, destDir, name }),
  copyPaths: (paths: string[], destDir: string) => invoke<void>("copy_paths", { paths, destDir }),
  movePaths: (paths: string[], destDir: string) => invoke<void>("move_paths", { paths, destDir }),
  deleteToTrash: (paths: string[]) => invoke<void>("delete_to_trash", { paths }),
  listTrash: () => invoke<TrashEntry[]>("list_trash"),
  restoreTrashItem: (name: string, originalPath: string) =>
    invoke<void>("restore_trash_item", { name, originalPath }),
  openPath: (path: string) => invoke<void>("open_path", { path }),
  searchDir: (root: string, query: string, recursive: boolean, searchContent: boolean) =>
    invoke<EntryMeta[]>("search_dir", { root, query, recursive, searchContent }),
  listDrives: () => invoke<DriveInfo[]>("list_drives"),

  getNote: (path: string) => invoke<string | null>("get_note", { path }),
  setNote: (path: string, text: string) => invoke<void>("set_note", { path, text }),
  deleteNote: (path: string) => invoke<void>("delete_note", { path }),

  setAppHidden: (path: string, hidden: boolean) => invoke<void>("set_app_hidden", { path, hidden }),

  listBookmarks: () => invoke<Bookmark[]>("list_bookmarks"),
  addBookmark: (name: string, path: string) => invoke<Bookmark>("add_bookmark", { name, path }),
  removeBookmark: (id: string) => invoke<void>("remove_bookmark", { id }),

  listRelationRules: () => invoke<RelationRule[]>("list_relation_rules"),
  saveRelationRule: (rule: RelationRule) => invoke<void>("save_relation_rule", { rule }),
  deleteRelationRule: (id: string) => invoke<void>("delete_relation_rule", { id }),

  listApps: () => invoke<AppEntry[]>("list_apps"),
  renameApp: (id: string, newName: string) => invoke<void>("rename_app", { id, newName }),
  resetAppName: (id: string) => invoke<void>("reset_app_name", { id }),
  setAppIcon: (id: string, iconPath: string) => invoke<void>("set_app_icon", { id, iconPath }),
  launchApp: (exec: string) => invoke<void>("launch_app", { exec }),
  listAppsForMime: (mime: string) => invoke<AppEntry[]>("list_apps_for_mime", { mime }),
  openWith: (exec: string, filePath: string) => invoke<void>("open_with", { exec, filePath }),
  openWithCustomBinary: (binaryPath: string, filePath: string) =>
    invoke<void>("open_with_custom_binary", { binaryPath, filePath }),
  getOwningPackage: (desktopPath: string) => invoke<string | null>("get_owning_package", { desktopPath }),
  uninstallApp: (id: string, isFlatpak: boolean) => invoke<string>("uninstall_app", { id, isFlatpak }),
  createShortcut: (targetPath: string, name: string, saveDir: string) =>
    invoke<string>("create_shortcut", { targetPath, name, saveDir }),
  setFolderIcon: (path: string, iconPath: string) => invoke<void>("set_folder_icon", { path, iconPath }),
  clearFolderIcon: (path: string) => invoke<void>("clear_folder_icon", { path }),
  setFileIcon: (path: string, iconPath: string) => invoke<void>("set_file_icon", { path, iconPath }),
  clearFileIcon: (path: string) => invoke<void>("clear_file_icon", { path }),

  listAppGroups: () => invoke<AppGroupDef[]>("list_app_groups"),
  createAppGroup: (name: string) => invoke<AppGroupDef>("create_app_group", { name }),
  renameAppGroup: (id: string, name: string) => invoke<void>("rename_app_group", { id, name }),
  deleteAppGroup: (id: string) => invoke<void>("delete_app_group", { id }),
  setAppInGroup: (groupId: string, appId: string, included: boolean) =>
    invoke<void>("set_app_in_group", { groupId, appId, included }),

  getDefaultFileManager: () => invoke<string>("get_default_file_manager"),
  isExploradorDefault: () => invoke<boolean>("is_explorador_default"),
  setAsDefaultFileManager: () => invoke<void>("set_as_default_file_manager"),
  isWinEBoundToExplorador: () => invoke<boolean>("is_win_e_bound_to_explorador"),
  takeOverWinEShortcut: () => invoke<void>("take_over_win_e_shortcut"),

  getShortcutsConfig: () => invoke<ShortcutsConfig>("get_shortcuts_config"),
  setOpenShortcut: (accelerator: string) => invoke<void>("set_open_shortcut", { accelerator }),

  getSimpleView: () => invoke<SimpleView>("get_simple_view"),
  launchInstalledItem: (source: string, path: string, appId: string | null) =>
    invoke<void>("launch_installed_item", { source, path, appId }),
  uninstallInstalledItem: (source: string, path: string, appId: string | null) =>
    invoke<string>("uninstall_installed_item", { source, path, appId }),
  getUserDirs: () => invoke<UserDirs>("get_user_dirs"),
  addTemplate: (sourcePath: string, name: string) => invoke<string>("add_template", { sourcePath, name }),

  getDevUpdaterConfig: () => invoke<DevUpdaterConfig>("get_dev_updater_config"),
  setDevFolder: (path: string) => invoke<void>("set_dev_folder", { path }),
  checkForDevChanges: (devFolder: string) => invoke<boolean>("check_for_dev_changes", { devFolder }),
  runDevBuildAndRelaunch: (devFolder: string) => invoke<void>("run_dev_build_and_relaunch", { devFolder }),

  openTerminal: (path: string) => invoke<void>("open_terminal", { path }),
  runInTerminal: (path: string) => invoke<void>("run_in_terminal", { path }),

  extractArchiveHere: (archivePath: string) => invoke<string>("extract_archive_here", { archivePath }),
  extractArchiveTo: (archivePath: string, destDir: string) => invoke<void>("extract_archive_to", { archivePath, destDir }),

  shareViaEmail: (path: string) => invoke<void>("share_via_email", { path }),
  shareViaBluetooth: (path: string) => invoke<void>("share_via_bluetooth", { path }),
  listKdeConnectDevices: () => invoke<KdeConnectDevice[]>("list_kdeconnect_devices"),
  shareViaKdeconnect: (path: string, deviceId: string) => invoke<void>("share_via_kdeconnect", { path, deviceId }),

  findDuplicates: (root: string, includeHidden: boolean) =>
    invoke<DuplicateGroup[]>("find_duplicates", { root, includeHidden }),

  resolveIcon: (name: string, size: number) => invoke<string | null>("resolve_icon", { name, size }),
  readIconDataUrl: (path: string) => invoke<string>("read_icon_data_url", { path }),
  getAudioCover: (path: string) => invoke<string | null>("get_audio_cover", { path }),

  getDirSizes: (path: string) => invoke<SizeEntry[]>("get_dir_sizes", { path }),

  watchDir: (path: string) => invoke<void>("watch_dir", { path }),
  unwatchDir: () => invoke<void>("unwatch_dir"),
};

export function onDirChanged(cb: (path: string) => void) {
  return listen<string>("dir-changed", (e) => cb(e.payload));
}

export function onOpenPathRequested(cb: (path: string) => void) {
  return listen<string>("open-path-requested", (e) => cb(e.payload));
}
