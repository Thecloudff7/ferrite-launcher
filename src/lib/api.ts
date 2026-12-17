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
  created_at: number;
  last_played: number | null;
};

export type Stage = "version" | "libraries" | "natives" | "assets" | "java" | "loader";

export type LaunchProgress = { instance_id: string; stage: Stage; done: number; total: number };
export type GameLog = { instance_id: string; line: string };
export type GameExit = { instance_id: string; code: number | null };

export const instancesApi = {
  listVersions: (includeSnapshots: boolean) =>
    invoke<VersionSummary[]>("list_versions", { includeSnapshots }),
  list: () => invoke<Instance[]>("list_instances"),
  create: (name: string, version: string, loader: LoaderKind | null, group: string | null) =>
    invoke<Instance[]>("create_instance", { name, version, loader, loaderVersion: null, group }),
  remove: (id: string) => invoke<Instance[]>("delete_instance", { id }),
  update: (id: string, patch: { name?: string; group?: string; settings?: InstanceSettings }) =>
    invoke<Instance[]>("update_instance", { id, ...patch }),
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
  name: string;
  version_number: string;
  game_versions: string[];
  loaders: string[];
  files: { url: string; filename: string; primary: boolean; size: number; hashes: { sha1: string } }[];
  date_published: string;
};

export type ModpackProgress = { done: number; total: number };

export const modpacksApi = {
  search: (query: string, offset = 0) => invoke<SearchHit[]>("modrinth_search", { query, offset }),
  versions: (project: string) => invoke<ProjectVersion[]>("modrinth_versions", { project }),
  install: (version: ProjectVersion) => invoke<Instance>("modrinth_install", { version }),
  importFile: (bytes: Uint8Array) => invoke<Instance>("import_mrpack", bytes),
};

export const SUPPORTED_LOADERS = ["fabric", "quilt", "forge", "neoforge", "minecraft"];
export const isSupported = (v: ProjectVersion) => v.loaders.every((l) => SUPPORTED_LOADERS.includes(l));

export function loaderLabel(l: LoaderSpec | null) {
  if (!l) return "Vanilla";
  const names: Record<LoaderKind, string> = { fabric: "Fabric", quilt: "Quilt", forge: "Forge", neoforge: "NeoForge" };
  return `${names[l.kind]} ${l.version}`;
}
