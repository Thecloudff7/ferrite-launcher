import { invoke } from "@tauri-apps/api/core";

export type Account = {
  uuid: string;
  username: string;
  kind: "microsoft" | "offline";
  active: boolean;
};

export type AccountsView = {
  accounts: Account[];
  microsoft_available: boolean;
};

export type DeviceCode = {
  device_code: string;
  user_code: string;
  verification_uri: string;
  expires_in: number;
  interval: number;
  message: string;
};

export const api = {
  listAccounts: () => invoke<AccountsView>("list_accounts"),
  addOffline: (username: string) => invoke<AccountsView>("add_offline_account", { username }),
  startMicrosoftLogin: () => invoke<DeviceCode>("start_microsoft_login"),
  finishMicrosoftLogin: (code: DeviceCode) => invoke<AccountsView>("finish_microsoft_login", { code }),
  refreshActive: () => invoke<AccountsView>("refresh_active_account"),
  removeAccount: (uuid: string) => invoke<AccountsView>("remove_account", { uuid }),
  setActive: (uuid: string) => invoke<AccountsView>("set_active_account", { uuid }),
  dataDir: () => invoke<string>("data_dir"),
};

export type VersionSummary = {
  id: string;
  type: "release" | "snapshot" | "old_beta" | "old_alpha";
  releaseTime: string;
};

export type LoaderKind = "fabric" | "quilt" | "forge" | "neoforge";
export type LoaderSpec = { kind: LoaderKind; version: string };
export type LoaderVersion = { version: string; stable: boolean | null };

export type InstanceSettings = {
  min_memory_mb: number;
  max_memory_mb: number;
  java_path: string | null;
  extra_jvm_args: string[];
};

export type Instance = {
  id: string;
  name: string;
  group: string | null;
  version: string;
  loader: LoaderSpec | null;
  settings: InstanceSettings;
  /** Importada de Prism/MultiMC con perfil propio. */
  custom?: { loader: string | null; loader_version: string | null } | null;
  created_at: number;
  last_played: number | null;
  favorite?: boolean;
  /** Modpack del que salió. */
  source?: PackSource | null;
  cloud_id?: string | null;
};

export type PackSource =
  | { platform: "modrinth"; project_id: string; version_id: string }
  | { platform: "curseforge"; mod_id: number; file_id: number };

export type Stage = "version" | "libraries" | "natives" | "assets" | "java" | "loader";

export type LaunchProgress = { instance_id: string; stage: Stage; done: number; total: number };
export type GameLog = { instance_id: string; line: string };
export type GameExit = { instance_id: string; code: number | null };

export const instancesApi = {
  listVersions: (includeSnapshots: boolean, includeOld = false, refresh = false) =>
    invoke<VersionSummary[]>("list_versions", { includeSnapshots, includeOld, refresh }),
  loaderVersions: (kind: LoaderKind, mc: string) => invoke<LoaderVersion[]>("list_loader_versions", { kind, mc }),
  list: () => invoke<Instance[]>("list_instances"),
  create: (name: string, version: string, loader: LoaderKind | null, group: string | null, loaderVersion: string | null = null) =>
    invoke<Instance[]>("create_instance", { name, version, loader, loaderVersion, group }),
  remove: (id: string) => invoke<Instance[]>("delete_instance", { id }),
  update: (id: string, patch: { name?: string; group?: string; settings?: InstanceSettings; favorite?: boolean }) =>
    invoke<Instance[]>("update_instance", { id, ...patch }),
  getDefaults: () => invoke<InstanceSettings>("get_defaults"),
  setDefaults: (settings: InstanceSettings) => invoke<InstanceSettings>("set_defaults", { settings }),
  renameGroup: (from: string, to: string) => invoke<Instance[]>("rename_group", { from, to }),
  copy: (id: string, name: string) => invoke<Instance[]>("copy_instance", { id, name }),
  openFolder: (id: string) => invoke<void>("open_instance_folder", { id }),
  launch: (id: string) => invoke<void>("launch_instance", { id }),
};

export type SearchHit = {
  project_id: string;
  slug: string;
  title: string;
  description: string;
  icon_url: string | null;
  author: string;
  downloads: number;
  versions: string[];
  categories: string[];
};

export type ProjectVersion = {
  id: string;
  project_id: string;
  name: string;
  version_number: string;
  game_versions: string[];
  loaders: string[];
  files: { url: string; filename: string; primary: boolean; size: number; hashes: { sha1: string } }[];
  date_published: string;
};

export type ModpackProgress = { done: number; total: number };

export type BlockedFile = { name: string; file_name: string; url: string; folder: string };
export type PackResult = { instance: Instance; blocked: BlockedFile[] };

export type CfMod = {
  id: number;
  name: string;
  slug: string;
  summary: string;
  download_count: number;
  logo: { thumbnail_url: string } | null;
  authors: { name: string }[];
};

export type CfFile = {
  id: number;
  mod_id: number;
  display_name: string;
  file_name: string;
  download_url: string | null;
  game_versions: string[];
  file_date: string;
};

export const modpacksApi = {
  search: (query: string, offset = 0) => invoke<SearchHit[]>("modrinth_search", { query, offset }),
  versions: (project: string) => invoke<ProjectVersion[]>("modrinth_versions", { project }),
  install: (version: ProjectVersion) => invoke<PackResult>("modrinth_install", { version }),
  importFile: (bytes: Uint8Array) => invoke<PackResult>("import_pack", bytes),
  importPath: (path: string) => invoke<PackResult>("import_pack_file", { path }),
  cfAvailable: () => invoke<boolean>("curseforge_available"),
  cfSearch: (query: string, offset = 0) => invoke<CfMod[]>("curseforge_search", { query, offset }),
  cfFiles: (modId: number) => invoke<CfFile[]>("curseforge_files", { modId }),
  cfInstall: (file: CfFile) => invoke<PackResult>("curseforge_install", { file }),
};

export const SUPPORTED_LOADERS = ["fabric", "quilt", "forge", "neoforge", "minecraft"];
export const isSupported = (v: ProjectVersion) => v.loaders.every((l) => SUPPORTED_LOADERS.includes(l));

export function loaderLabel(l: LoaderSpec | null) {
  if (!l) return "Vanilla";
  const names: Record<LoaderKind, string> = { fabric: "Fabric", quilt: "Quilt", forge: "Forge", neoforge: "NeoForge" };
  return `${names[l.kind]} ${l.version}`;
}

export type CloudStatus = { available: boolean; email: string | null };

export type CloudItem = {
  key: string;
  name: string;
  group: string | null;
  version: string;
  loader: LoaderSpec | null;
  source: PackSource | null;
  custom_loader: string | null;
  custom_loader_version: string | null;
  min_memory_mb: number;
  max_memory_mb: number;
  favorite: boolean;
  updated_at: number;
  /** Ya está en este PC. */
  local: boolean;
};

export const cloudApi = {
  status: () => invoke<CloudStatus>("cloud_status"),
  signUp: (email: string, password: string) =>
    invoke<{ status: CloudStatus; confirm_email: boolean }>("cloud_sign_up", { email, password }),
  signIn: (email: string, password: string) => invoke<CloudStatus>("cloud_sign_in", { email, password }),
  signOut: () => invoke<CloudStatus>("cloud_sign_out"),
  list: () => invoke<CloudItem[]>("cloud_list"),
  sync: () => invoke<CloudItem[]>("cloud_sync"),
  forget: (key: string) => invoke<CloudItem[]>("cloud_forget", { key }),
  restore: (key: string) => invoke<PackResult>("cloud_restore", { key }),
};
