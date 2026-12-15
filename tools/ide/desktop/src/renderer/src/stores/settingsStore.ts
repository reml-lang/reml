import { create } from "zustand";
import {
  settingsReadUser,
  settingsReadWorkspace,
  settingsWriteUser,
  settingsWriteWorkspace,
} from "../electron";
import {
  DEFAULT_USER_SETTINGS,
  mergeSettings,
  normalizeSettingsPatch,
  normalizeUserSettings,
  type RemlIDESettingsPatch,
  type RemlIDEUserSettings,
} from "../../../shared/settingsSchema";

type SettingsStatus = "idle" | "loading" | "ready" | "saving" | "error";

export type DeepPartial<T> = {
  [K in keyof T]?: T[K] extends Record<string, unknown> ? DeepPartial<T[K]> : T[K];
};

type SettingsState = {
  userSettings: RemlIDEUserSettings;
  workspaceSettings: RemlIDESettingsPatch;
  effectiveSettings: RemlIDEUserSettings;
  status: SettingsStatus;
  error: string | null;
  loadUserSettings: () => Promise<void>;
  loadWorkspaceSettings: (rootPath: string | null) => Promise<void>;
  saveUserSettings: (settings: RemlIDEUserSettings) => Promise<void>;
  saveWorkspaceSettings: (rootPath: string, settings: RemlIDESettingsPatch) => Promise<void>;
  patchUserSettings: (patch: DeepPartial<RemlIDEUserSettings>) => Promise<void>;
  patchWorkspaceSettings: (
    rootPath: string,
    patch: DeepPartial<RemlIDESettingsPatch>,
  ) => Promise<void>;
  resetUserSettings: () => Promise<void>;
};

export const useSettingsStore = create<SettingsState>((set, get) => ({
  userSettings: DEFAULT_USER_SETTINGS,
  workspaceSettings: {},
  effectiveSettings: DEFAULT_USER_SETTINGS,
  status: "idle",
  error: null,
  loadUserSettings: async () => {
    set({ status: "loading", error: null });
    try {
      const settings = normalizeUserSettings(await settingsReadUser());
      set({
        userSettings: settings,
        effectiveSettings: mergeSettings(settings, get().workspaceSettings),
        status: "ready",
      });
    } catch (error) {
      set({
        status: "error",
        error: String(error),
        userSettings: DEFAULT_USER_SETTINGS,
        effectiveSettings: mergeSettings(DEFAULT_USER_SETTINGS, get().workspaceSettings),
      });
    }
  },
  loadWorkspaceSettings: async (rootPath) => {
    if (!rootPath) {
      set({
        workspaceSettings: {},
        effectiveSettings: get().userSettings,
      });
      return;
    }
    set({ status: "loading", error: null });
    try {
      const workspaceSettings = normalizeSettingsPatch(await settingsReadWorkspace(rootPath));
      set({
        workspaceSettings,
        effectiveSettings: mergeSettings(get().userSettings, workspaceSettings),
        status: "ready",
      });
    } catch (error) {
      set({
        status: "error",
        error: String(error),
        workspaceSettings: {},
        effectiveSettings: get().userSettings,
      });
    }
  },
  saveUserSettings: async (settings) => {
    set({ status: "saving", error: null });
    try {
      const saved = normalizeUserSettings(await settingsWriteUser(settings));
      set({
        userSettings: saved,
        effectiveSettings: mergeSettings(saved, get().workspaceSettings),
        status: "ready",
      });
    } catch (error) {
      set({ status: "error", error: String(error) });
    }
  },
  saveWorkspaceSettings: async (rootPath, settings) => {
    set({ status: "saving", error: null });
    try {
      const saved = normalizeSettingsPatch(await settingsWriteWorkspace(rootPath, settings));
      set({
        workspaceSettings: saved,
        effectiveSettings: mergeSettings(get().userSettings, saved),
        status: "ready",
      });
    } catch (error) {
      set({ status: "error", error: String(error) });
    }
  },
  patchUserSettings: async (patch) => {
    const nextSettings = normalizeUserSettings(deepMerge(get().userSettings, patch));
    await get().saveUserSettings(nextSettings);
  },
  patchWorkspaceSettings: async (rootPath, patch) => {
    const nextSettings = normalizeSettingsPatch(deepMerge(get().workspaceSettings, patch));
    await get().saveWorkspaceSettings(rootPath, nextSettings);
  },
  resetUserSettings: async () => {
    await get().saveUserSettings(DEFAULT_USER_SETTINGS);
  },
}));

function deepMerge<T extends Record<string, unknown>>(base: T, patch: DeepPartial<T>): T {
  const result: Record<string, unknown> = { ...base };
  for (const [key, value] of Object.entries(patch)) {
    const current = result[key];
    if (isRecord(current) && isRecord(value)) {
      result[key] = deepMerge(current, value);
    } else if (value !== undefined) {
      result[key] = value;
    }
  }
  return result as T;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value && typeof value === "object" && !Array.isArray(value));
}
