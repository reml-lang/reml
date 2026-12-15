import { app } from "electron";
import { access, copyFile, mkdir, readFile, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import {
  DEFAULT_USER_SETTINGS,
  normalizeSettingsPatch,
  normalizeUserSettings,
  type RemlIDESettingsPatch,
  type RemlIDEUserSettings,
} from "../shared/settingsSchema";

const LEGACY_USER_DATA_DIR_NAMES = ["Reml IDE Prototype v5", "reml-ide-prototype-v5"];
const USER_SETTINGS_MIGRATION_MARKER = ".reml-ide-settings-migrated";

let userSettingsMigration: Promise<void> | null = null;

function settingsPath() {
  return join(app.getPath("userData"), "settings.json");
}

export async function readUserSettings(): Promise<RemlIDEUserSettings> {
  await ensureUserSettingsMigrated();
  try {
    const content = await readFile(settingsPath(), "utf8");
    return normalizeUserSettings(JSON.parse(content));
  } catch (error) {
    if (isFileNotFound(error)) {
      return DEFAULT_USER_SETTINGS;
    }
    console.warn("[reml-ide] failed to read settings, using defaults", error);
    return DEFAULT_USER_SETTINGS;
  }
}

export async function writeUserSettings(settings: unknown): Promise<RemlIDEUserSettings> {
  await ensureUserSettingsMigrated();
  const normalized = normalizeUserSettings(settings);
  const path = settingsPath();
  await mkdir(dirname(path), { recursive: true });
  await writeFile(path, `${JSON.stringify(normalized, null, 2)}\n`, "utf8");
  return normalized;
}

export async function readWorkspaceSettings(rootPath: string): Promise<RemlIDESettingsPatch> {
  try {
    const content = await readFile(workspaceSettingsPath(rootPath), "utf8");
    return normalizeSettingsPatch(JSON.parse(content));
  } catch (error) {
    if (isFileNotFound(error)) {
      return {};
    }
    console.warn("[reml-ide] failed to read workspace settings, using empty patch", error);
    return {};
  }
}

export async function writeWorkspaceSettings(
  rootPath: string,
  settings: unknown,
): Promise<RemlIDESettingsPatch> {
  const normalized = normalizeSettingsPatch(settings);
  const path = workspaceSettingsPath(rootPath);
  await mkdir(dirname(path), { recursive: true });
  await writeFile(path, `${JSON.stringify(normalized, null, 2)}\n`, "utf8");
  return normalized;
}

function workspaceSettingsPath(rootPath: string) {
  const root = resolve(rootPath);
  const path = resolve(root, ".reml", "settings.json");
  if (!path.startsWith(`${root}/`)) {
    throw new Error("workspace settings path is outside workspace root");
  }
  return path;
}

function ensureUserSettingsMigrated() {
  userSettingsMigration ??= migrateUserSettingsFromLegacyPath();
  return userSettingsMigration;
}

async function migrateUserSettingsFromLegacyPath() {
  const currentPath = settingsPath();
  if (await pathExists(currentPath)) {
    return;
  }

  const legacyPath = await findLegacySettingsPath();
  if (!legacyPath) {
    return;
  }

  await mkdir(dirname(currentPath), { recursive: true });
  await copyFile(legacyPath, currentPath);
  await writeFile(
    join(dirname(currentPath), USER_SETTINGS_MIGRATION_MARKER),
    `migratedFrom=${legacyPath}\n`,
    "utf8",
  );
}

async function findLegacySettingsPath() {
  for (const userDataDir of legacyUserDataDirs()) {
    const candidate = join(userDataDir, "settings.json");
    if (candidate === settingsPath()) {
      continue;
    }
    if (await pathExists(candidate)) {
      return candidate;
    }
  }
  return null;
}

function legacyUserDataDirs() {
  const explicitLegacyDir = process.env.REML_IDE_LEGACY_USER_DATA_DIR;
  const currentUserData = app.getPath("userData");
  const parent = dirname(currentUserData);
  return [
    explicitLegacyDir,
    ...LEGACY_USER_DATA_DIR_NAMES.map((name) => join(parent, name)),
  ].filter((value): value is string => Boolean(value));
}

async function pathExists(path: string) {
  try {
    await access(path);
    return true;
  } catch (error) {
    if (isFileNotFound(error)) {
      return false;
    }
    throw error;
  }
}

function isFileNotFound(error: unknown) {
  if (!error || typeof error !== "object") {
    return false;
  }
  return "code" in error && (error as { code?: unknown }).code === "ENOENT";
}
