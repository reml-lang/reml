const PERSIST_KEY_MIGRATIONS = [
  ["reml-ide-prototype-v5-layout", "reml-ide-layout"],
  ["reml-ide-prototype-v5-session", "reml-ide-session"],
  ["reml-ide-prototype-v5-editor-groups", "reml-ide-editor-groups"],
] as const;

export function migrateLegacyPersistKeys(storage: Storage = window.localStorage) {
  for (const [legacyKey, nextKey] of PERSIST_KEY_MIGRATIONS) {
    if (storage.getItem(nextKey) !== null) {
      continue;
    }
    const legacyValue = storage.getItem(legacyKey);
    if (legacyValue !== null) {
      storage.setItem(nextKey, legacyValue);
    }
  }
}
