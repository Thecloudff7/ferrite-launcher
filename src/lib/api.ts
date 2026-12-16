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

export type Instance = {
  id: string;
  name: string;
  group: string | null;
  version: string;
  created_at: number;
  last_played: number | null;
};

export type Stage = "version" | "libraries" | "natives" | "assets" | "java";

export type LaunchProgress = { instance_id: string; stage: Stage; done: number; total: number };
export type GameLog = { instance_id: string; line: string };
export type GameExit = { instance_id: string; code: number | null };

export const instancesApi = {
  listVersions: (includeSnapshots: boolean) =>
    invoke<VersionSummary[]>("list_versions", { includeSnapshots }),
  list: () => invoke<Instance[]>("list_instances"),
  create: (name: string, version: string, group: string | null) =>
    invoke<Instance[]>("create_instance", { name, version, group }),
  remove: (id: string) => invoke<Instance[]>("delete_instance", { id }),
  openFolder: (id: string) => invoke<void>("open_instance_folder", { id }),
  launch: (id: string) => invoke<void>("launch_instance", { id }),
};
