export const CODE_ACTION_COMMAND_DRY_RUN_PROTOCOL = "reml.ide.codeActionCommandDryRun.v1";

export const COMMAND_SIDE_EFFECT_CLASSES = [
  "none",
  "workspace-edit",
  "file-system",
  "process",
  "network",
  "unknown",
];

export function validateCommandDryRunResponse(value) {
  const errors = [];
  if (!value || typeof value !== "object") {
    return { ok: false, errors: ["response must be an object"] };
  }
  if (value.protocol !== CODE_ACTION_COMMAND_DRY_RUN_PROTOCOL) {
    errors.push(`protocol must be ${CODE_ACTION_COMMAND_DRY_RUN_PROTOCOL}`);
  }
  if (typeof value.command !== "string" || !value.command.trim()) {
    errors.push("command must be a non-empty string");
  }
  if (!Array.isArray(value.affectedFiles)) {
    errors.push("affectedFiles must be an array");
  } else if (!value.affectedFiles.every((item) => typeof item === "string" && item.trim())) {
    errors.push("affectedFiles entries must be non-empty strings");
  }
  if (!Array.isArray(value.previewEdits)) {
    errors.push("previewEdits must be an array");
  }
  if (!COMMAND_SIDE_EFFECT_CLASSES.includes(value.sideEffectClass)) {
    errors.push(`sideEffectClass must be one of ${COMMAND_SIDE_EFFECT_CLASSES.join(", ")}`);
  }
  if (typeof value.rollbackable !== "boolean") {
    errors.push("rollbackable must be a boolean");
  }
  if (value.applyRequiresConfirmation != null && typeof value.applyRequiresConfirmation !== "boolean") {
    errors.push("applyRequiresConfirmation must be a boolean when present");
  }
  return { ok: errors.length === 0, errors };
}

export function commandActionWorkspacePolicy(action) {
  const command = action?.command;
  if (!command) {
    return { workspaceWide: "allow", reason: "text edit action" };
  }
  const dryRun = action?.dryRun;
  if (!dryRun) {
    return {
      workspaceWide: "skip",
      reason: "command action has no dry-run response",
      command: command.command ?? command,
    };
  }
  const validation = validateCommandDryRunResponse(dryRun);
  if (!validation.ok) {
    return {
      workspaceWide: "skip",
      reason: `invalid dry-run response: ${validation.errors.join("; ")}`,
      command: command.command ?? command,
    };
  }
  if (dryRun.sideEffectClass !== "none" && dryRun.sideEffectClass !== "workspace-edit") {
    return {
      workspaceWide: "skip",
      reason: `side effect class ${dryRun.sideEffectClass} is not workspace-previewable`,
      command: dryRun.command,
    };
  }
  return {
    workspaceWide: "allow",
    reason: "dry-run response is previewable",
    command: dryRun.command,
  };
}

export function commandDryRunPreviewWorkspaceEdits(dryRun, normalizeWorkspaceEdit) {
  if (!dryRun || typeof dryRun !== "object" || !Array.isArray(dryRun.previewEdits)) {
    return [];
  }
  return dryRun.previewEdits.flatMap((edit) => normalizeWorkspaceEdit(edit));
}
