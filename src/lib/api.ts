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
  /** Hay sesiones guardadas que el llavero del sistema no ha dejado leer. */
  sessions_unreadable: boolean;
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
  systemPackage: () => invoke<boolean>("system_package"),
  appimageMenuShouldAsk: () => invoke<boolean>("appimage_menu_should_ask"),
  appimageMenuAnswer: (accept: boolean) => invoke<void>("appimage_menu_answer", { accept }),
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
  notes?: string;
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

/** Servidor de `servers.dat`; `index` es su posición en el archivo. */
export type ServerEntry = { index: number; name: string; ip: string };
export type ServerInput = { index: number | null; name: string; ip: string };

export const instancesApi = {
  listVersions: (includeSnapshots: boolean, includeOld = false, refresh = false) =>
    invoke<VersionSummary[]>("list_versions", { includeSnapshots, includeOld, refresh }),
  loaderVersions: (kind: LoaderKind, mc: string) => invoke<LoaderVersion[]>("list_loader_versions", { kind, mc }),
  list: () => invoke<Instance[]>("list_instances"),
  /** Logo del modpack como data URL; `null` = usa el icono por defecto. */
  icon: (id: string) => invoke<string | null>("instance_icon", { id }),
  /** Busca el logo del modpack para una instancia sin icono; `null` si no se reconoce. */
  findIcon: (id: string) => invoke<string | null>("find_instance_icon", { id }),
  /** Icono con el que llegó la instancia (modpack o Prism); `null` si no trajo ninguno. */
  originalIcon: (id: string) => invoke<string | null>("instance_original_icon", { id }),
  /** Imagen en base64/data URL = icono propio; `"original"` = el que traía; `null` = predeterminado. Devuelve el icono resultante. */
  setIcon: (id: string, data: string | null) => invoke<string | null>("set_instance_icon", { id, data }),
  servers: (id: string) => invoke<ServerEntry[]>("list_servers", { id }),
  saveServers: (id: string, servers: ServerInput[]) => invoke<ServerEntry[]>("save_servers", { id, servers }),
  create: (name: string, version: string, loader: LoaderKind | null, group: string | null, loaderVersion: string | null = null) =>
    invoke<Instance[]>("create_instance", { name, version, loader, loaderVersion, group }),
  remove: (id: string) => invoke<Instance[]>("delete_instance", { id }),
  update: (id: string, patch: { name?: string; group?: string; settings?: InstanceSettings; favorite?: boolean; notes?: string }) =>
    invoke<Instance[]>("update_instance", { id, ...patch }),
  getDefaults: () => invoke<InstanceSettings>("get_defaults"),
  setDefaults: (settings: InstanceSettings) => invoke<InstanceSettings>("set_defaults", { settings }),
  renameGroup: (from: string, to: string) => invoke<Instance[]>("rename_group", { from, to }),
  copy: (id: string, name: string) => invoke<Instance[]>("copy_instance", { id, name }),
  openFolder: (id: string) => invoke<void>("open_instance_folder", { id }),
  openSubfolder: (id: string, sub: "mods" | "resourcepacks" | "shaderpacks" | "saves" | "screenshots" | "logs") =>
    invoke<void>("open_instance_subfolder", { id, sub }),
  kill: (id: string) => invoke<void>("kill_instance", { id }),
  launch: (id: string) => invoke<void>("launch_instance", { id }),
};

export type JavaProviderId = "temurin" | "zulu" | "mojang";
export type JavaConfig = { provider: JavaProviderId; use_system: boolean };
export type JavaProvider = { id: JavaProviderId; label: string; open_source: boolean; majors: number[] };
/** Java que instaló el launcher. */
export type ManagedJava = { provider: JavaProviderId; major: number; version: string; path: string };
/** Java del sistema (o una ruta probada a mano). */
export type JavaInfo = { path: string; major: number; version: string; vendor: string | null };
export type JavaOverview = { config: JavaConfig; providers: JavaProvider[]; managed: ManagedJava[] };
/** Versión de Java que ofrece un proveedor. */
export type JavaAvailable = { major: number; lts: boolean; version: string | null };
export type JavaInstallProgress = { provider: JavaProviderId; major: number; done: number; total: number };

export const javaApi = {
  overview: () => invoke<JavaOverview>("java_overview"),
  setConfig: (config: JavaConfig) => invoke<JavaConfig>("java_set_config", { config }),
  /** Busca los Javas del sistema; puede tardar unos segundos. */
  detect: () => invoke<JavaInfo[]>("java_detect"),
  probe: (path: string) => invoke<JavaInfo>("java_probe", { path }),
  /** Todas las versiones que ofrece el proveedor (consulta su API). */
  available: (provider: JavaProviderId) => invoke<JavaAvailable[]>("java_available", { provider }),
  install: (provider: JavaProviderId, major: number) => invoke<ManagedJava>("java_install", { provider, major }),
  remove: (provider: JavaProviderId, major: number) => invoke<void>("java_remove", { provider, major }),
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

export type BlockedFile = { name: string; file_name: string; url: string; download_url: string; folder: string; sha1: string | null };
/** Cómo va un mod en el navegador interno. `closed` = se cerró su ventana; sin archivo, todas. */
export type ManualEvent = {
  instance_id: string;
  file_name: string | null;
  state: "open" | "downloading" | "done" | "error" | "closed";
  message: string | null;
};
export type PackResult = { instance: Instance; blocked: BlockedFile[] };

// CurseForge: el backend reenvía los objetos tal cual los da la API (camelCase),
// y `cfInstall` los devuelve igual, así que aquí van en camelCase.
export type CfMod = {
  id: number;
  name: string;
  slug: string;
  summary: string;
  downloadCount: number;
  logo: { thumbnailUrl: string } | null;
  authors: { name: string }[];
};

export type CfFile = {
  id: number;
  modId: number;
  displayName: string;
  fileName: string;
  downloadUrl: string | null;
  gameVersions: string[];
  fileDate: string;
};


export const modpacksApi = {
  search: (query: string, offset = 0) => invoke<SearchHit[]>("modrinth_search", { query, offset }),
  versions: (project: string) => invoke<ProjectVersion[]>("modrinth_versions", { project }),
  install: (version: ProjectVersion) => invoke<PackResult>("modrinth_install", { version }),
  importPath: (path: string) => invoke<PackResult>("import_pack_file", { path }),
  cfAvailable: () => invoke<boolean>("curseforge_available"),
  cfSearch: (query: string, offset = 0) => invoke<CfMod[]>("curseforge_search", { query, offset }),
  cfFiles: (modId: number) => invoke<CfFile[]>("curseforge_files", { modId }),
  cfInstall: (file: CfFile) => invoke<PackResult>("curseforge_install", { file }),
  /** Abre las páginas de descarga en el navegador interno, hasta `parallel` a la vez, e importa cada archivo. */
  manualDownload: (id: string, files: BlockedFile[], parallel: number) =>
    invoke<void>("open_manual_downloads", { id, files, parallel }),
  stopManualDownloads: () => invoke<void>("stop_manual_downloads"),
};

export type PrismInstall = { data_dir: string; instances_dir: string; portable: boolean };
export type PrismInstance = {
  path: string;
  name: string;
  minecraft: string;
  loader: string | null;
  loader_version: string | null;
  mods: number;
  group: string | null;
  custom: boolean;
  /** Icono propio de la instancia (`data:` URL); `null` si usa uno de serie de Prism. */
  icon: string | null;
};

export const prismApi = {
  detect: () => invoke<PrismInstall[]>("prism_detect"),
  list: (path: string) => invoke<PrismInstance[]>("prism_list", { path }),
  importInstance: (path: string, group: string | null) => invoke<Instance>("prism_import", { path, group }),
};

export const SUPPORTED_LOADERS = ["fabric", "quilt", "forge", "neoforge", "minecraft"];
export const isSupported = (v: ProjectVersion) => v.loaders.every((l) => SUPPORTED_LOADERS.includes(l));

export function loaderLabel(l: LoaderSpec | null) {
  if (!l) return "Vanilla";
  const names: Record<LoaderKind, string> = { fabric: "Fabric", quilt: "Quilt", forge: "Forge", neoforge: "NeoForge" };
  return `${names[l.kind]} ${l.version}`;
}

// ---------- Mods, resource packs y shaders de una instancia ----------

export type ContentKind = "mods" | "resourcepacks" | "shaderpacks";

export type ContentItem = {
  /** Nombre real en disco (con `.disabled` si está desactivado). */
  file_name: string;
  enabled: boolean;
  name: string;
  mod_id: string | null;
  version: string | null;
  authors: string[];
  description: string | null;
  /** Icono incrustado como data URL. */
  icon: string | null;
  size: number;
  modified: number;
  is_dir: boolean;
};

export type VersionFile = ProjectVersion["files"][number];

export type RemoteInfo = {
  file_name: string;
  project_id: string;
  slug: string | null;
  title: string | null;
  icon_url: string | null;
  current: string | null;
  update: { version_id: string; version_number: string; date_published: string; file: VersionFile } | null;
};

export type ContentProgress = { instance_id: string; done: number; total: number };
export type UpdateResult = { items: ContentItem[]; failed: [string, string][] };

export const contentApi = {
  list: (id: string, kind: ContentKind) => invoke<ContentItem[]>("list_content", { id, kind }),
  setEnabled: (id: string, kind: ContentKind, files: string[], enabled: boolean) =>
    invoke<ContentItem[]>("set_content_enabled", { id, kind, files, enabled }),
  remove: (id: string, kind: ContentKind, files: string[]) => invoke<ContentItem[]>("remove_content", { id, kind, files }),
  addFiles: (id: string, kind: ContentKind, paths: string[]) => invoke<ContentItem[]>("add_content_files", { id, kind, paths }),
  openFolder: (id: string, kind: ContentKind) => invoke<void>("open_content_folder", { id, kind }),
  checkUpdates: (id: string, kind: ContentKind) => invoke<RemoteInfo[]>("check_content_updates", { id, kind }),
  update: (id: string, kind: ContentKind, updates: { file_name: string; file: VersionFile }[]) =>
    invoke<UpdateResult>("update_content", { id, kind, updates }),
};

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
  recover: (email: string) => invoke<void>("cloud_recover", { email }),
  resetPassword: (email: string, code: string, password: string) =>
    invoke<CloudStatus>("cloud_reset_password", { email, code, password }),
  setPassword: (password: string) => invoke<void>("cloud_set_password", { password }),
  list: () => invoke<CloudItem[]>("cloud_list"),
  sync: () => invoke<CloudItem[]>("cloud_sync"),
  forget: (key: string) => invoke<CloudItem[]>("cloud_forget", { key }),
  restore: (key: string) => invoke<PackResult>("cloud_restore", { key }),
};

export type ProviderKind = "google_drive";

export type ProviderStatus = {
  kind: ProviderKind;
  label: string;
  /** Esta versión tiene cliente OAuth para el proveedor. */
  available: boolean;
  connected: boolean;
  email: string | null;
};

export type WorldInfo = { folder: string; size: number; modified: number };

export type RemoteBackup = {
  id: string;
  name: string;
  /** Tamaño comprimido. */
  size: number;
  instance_key: string;
  instance_name: string;
  version: string;
  loader: string | null;
  worlds: string[];
  configs: boolean;
  created_at: number;
  raw_size: number;
};

export type RestoreReport = { worlds: string[]; configs: boolean; kept_local: [string, string][] };

export type BackupStage = "compressing" | "uploading" | "downloading" | "extracting";
export type BackupProgress = { instance_id: string; stage: BackupStage; done: number; total: number };

export const backupApi = {
  providers: () => invoke<ProviderStatus[]>("backup_providers"),
  connect: (kind: ProviderKind) => invoke<ProviderStatus[]>("backup_connect", { kind }),
  cancelConnect: () => invoke<void>("backup_cancel_connect"),
  disconnect: (kind: ProviderKind) => invoke<ProviderStatus[]>("backup_disconnect", { kind }),
  worlds: (id: string) => invoke<WorldInfo[]>("list_worlds", { id }),
  list: (kind: ProviderKind) => invoke<RemoteBackup[]>("backup_list", { kind }),
  create: (kind: ProviderKind, id: string, worlds: string[], configs: boolean, stamp: string) =>
    invoke<RemoteBackup>("backup_create", { kind, id, worlds, configs, stamp }),
  restore: (kind: ProviderKind, backupId: string, id: string) =>
    invoke<RestoreReport>("backup_restore", { kind, backupId, id }),
  remove: (kind: ProviderKind, backupId: string) => invoke<void>("backup_delete", { kind, backupId }),
};

export type PlaySession = { start: number; secs: number };
export type StatsItem = {
  /** Clave de nube de la instancia (`cloud_id ?? id`). */
  key: string;
  name: string | null;
  launches: number;
  total_secs: number;
  last_played: number | null;
  /** Las más recientes al final. */
  sessions: PlaySession[];
  /** PCs de la cuenta que han jugado a esta instancia. */
  devices: number;
};
export type StatsView = { items: StatsItem[]; email: string | null; sync_error: string | null };

export const statsApi = {
  get: () => invoke<StatsView>("get_stats"),
};
