import { COMMAND_DEFINITIONS, type CommandDefinition, type CommandId } from "./commandRegistry";

export type KeybindingConflict = {
  keybinding: string;
  commandIds: CommandId[];
};

export function effectiveKeybinding(
  definition: CommandDefinition,
  overrides: Record<string, string | null>,
) {
  if (Object.prototype.hasOwnProperty.call(overrides, definition.id)) {
    return overrides[definition.id] ?? undefined;
  }
  return definition.defaultKeybinding;
}

export function commandKeybindingMap(overrides: Record<string, string | null>) {
  return Object.fromEntries(
    COMMAND_DEFINITIONS.map((definition) => [
      definition.id,
      effectiveKeybinding(definition, overrides),
    ]),
  ) as Partial<Record<CommandId, string>>;
}

export function detectKeybindingConflicts(overrides: Record<string, string | null>) {
  const entries = COMMAND_DEFINITIONS.flatMap((definition) => {
    const keybinding = effectiveKeybinding(definition, overrides);
    return keybinding ? [{ commandId: definition.id, keybinding }] : [];
  });
  const byKeybinding = new Map<string, CommandId[]>();
  for (const entry of entries) {
    const normalized = normalizeKeybindingLabel(entry.keybinding);
    byKeybinding.set(normalized, [...(byKeybinding.get(normalized) ?? []), entry.commandId]);
  }
  return [...byKeybinding.entries()]
    .filter(([, commandIds]) => commandIds.length > 1)
    .map(([keybinding, commandIds]) => ({ keybinding, commandIds }));
}

export function normalizeKeybindingLabel(value: string) {
  return value.replace(/\s+/g, "").replace("CmdOrCtrl", "Cmd/Ctrl");
}
