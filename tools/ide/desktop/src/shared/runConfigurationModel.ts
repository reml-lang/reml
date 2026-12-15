export type RunConfigurationSource = "file" | "temporary";
export type ExecutionEngine = "aot" | "llvm_jit" | "mir";
export type ExecutionProfile = "normal" | "deterministic" | "debug" | "const";

export type AotEngineOptions = {
  optimization?: string;
  cacheDirectory?: string;
  keepArtifacts?: boolean;
};

export type LlvmJitEngineOptions = {
  driver?: "orc" | "lli";
  isolation?: "executor" | "in_process";
  materialization?: "eager" | "lazy";
  allowedSymbols?: string[];
};

export type MirEngineOptions = {
  maxSteps?: number;
  maxCallDepth?: number;
  maxAllocationBytes?: number;
  trace?: boolean;
  maxTraceEvents?: number;
  deterministicSeed?: number;
};

type RunConfigurationBase = {
  id: string;
  name: string;
  targetPath: string;
  profile: ExecutionProfile;
  capabilities?: string[];
  args?: string[];
  env?: Record<string, string>;
  cwd?: string;
  stdin?: string;
  timeoutMs?: number;
  inheritEnvironment?: boolean;
  debugInfo?: boolean;
  emitAssembly?: boolean;
  source?: RunConfigurationSource;
};

export type RunConfiguration = RunConfigurationBase & (
  | { engine: "aot"; engineOptions?: AotEngineOptions }
  | { engine: "llvm_jit"; engineOptions?: LlvmJitEngineOptions }
  | { engine: "mir"; engineOptions?: MirEngineOptions }
);

export type RunConfigurationValidationResult = {
  valid: boolean;
  errors: Partial<Record<keyof RunConfiguration | "env" | "args" | "engineOptions", string>>;
};

type PersistedRunConfigurationFile = {
  version: 3;
  configurations: PersistedRunConfiguration[];
};

type PersistedRunConfiguration = {
  id: string;
  name: string;
  target_path: string;
  engine: ExecutionEngine;
  profile: ExecutionProfile;
  capabilities?: string[];
  args?: string[];
  env?: Record<string, string>;
  cwd?: string;
  stdin?: string;
  timeout_ms?: number;
  inherit_environment?: boolean;
  debug_info?: boolean;
  emit_assembly?: boolean;
  engine_options?: Record<string, unknown>;
};

export function runConfigurationsPath(rootPath: string) {
  return `${rootPath.replace(/[/\\]+$/, "")}/.reml/ide/run-configurations.json`;
}

export function createCurrentFileRunConfiguration(activePath: string | null, rootPath: string | null): RunConfiguration[] {
  if (!activePath) {
    return [];
  }
  return [{
    id: "current-file",
    name: "Current File",
    targetPath: activePath,
    engine: "aot",
    profile: "normal",
    source: "temporary",
    cwd: rootPath ?? undefined,
  }];
}

export function parseRunConfigurations(content: string, rootPath: string): RunConfiguration[] {
  const parsed = JSON.parse(content) as unknown;
  if (isRecord(parsed) && parsed.version !== undefined && ![1, 2, 3].includes(Number(parsed.version))) {
    throw new Error(`unsupported run configuration version: ${String(parsed.version)}`);
  }
  const version = isRecord(parsed) && typeof parsed.version === "number" ? parsed.version : 1;
  const rawItems = Array.isArray(parsed)
    ? parsed
    : isRecord(parsed) && Array.isArray(parsed.configurations)
      ? parsed.configurations
      : null;
  if (!rawItems) {
    throw new Error("configurations array が必要です");
  }
  return rawItems.map((item, index): RunConfiguration => normalizeRunConfiguration(item, index, rootPath, version));
}

export function serializeRunConfigurations(configurations: RunConfiguration[], rootPath: string) {
  const persisted: PersistedRunConfigurationFile = {
    version: 3,
    configurations: configurations
      .filter((configuration) => configuration.source !== "temporary")
      .map((configuration) => toPersistedRunConfiguration(configuration, rootPath)),
  };
  return `${JSON.stringify(persisted, null, 2)}\n`;
}

export function validateRunConfiguration(configuration: RunConfiguration): RunConfigurationValidationResult {
  const errors: RunConfigurationValidationResult["errors"] = {};
  if (!configuration.name.trim()) {
    errors.name = "name が必要です";
  }
  if (!configuration.targetPath.trim()) {
    errors.targetPath = "targetPath が必要です";
  }
  if (!isExecutionEngine(configuration.engine)) {
    errors.engine = "engine は aot / llvm_jit / mir のいずれかである必要があります";
  }
  if (!isExecutionProfile(configuration.profile)) {
    errors.profile = "profile は normal / deterministic / debug / const のいずれかである必要があります";
  }
  if (configuration.args && !configuration.args.every((item) => typeof item === "string")) {
    errors.args = "args は string array である必要があります";
  }
  if (configuration.capabilities) {
    const invalidCapability = configuration.capabilities.find((item) => !item.trim());
    if (invalidCapability !== undefined) {
      errors.capabilities = "capability は空にできません";
    }
  }
  if (configuration.env) {
    const invalidKey = Object.keys(configuration.env).find((key) => !key.trim());
    if (invalidKey !== undefined) {
      errors.env = "env key は空にできません";
    }
  }
  if (configuration.timeoutMs !== undefined && (!Number.isFinite(configuration.timeoutMs) || configuration.timeoutMs < 0)) {
    errors.timeoutMs = "timeoutMs は 0 以上の数値である必要があります";
  }
  const engineOptionError = validateEngineOptions(configuration);
  if (engineOptionError) {
    errors.engineOptions = engineOptionError;
  }
  return {
    valid: Object.keys(errors).length === 0,
    errors,
  };
}

export function resolveWorkspacePath(rootPath: string | null, path: string) {
  if (!rootPath || path.startsWith("/") || /^[A-Za-z]:[\\/]/.test(path)) {
    return path;
  }
  return `${rootPath.replace(/[/\\]+$/, "")}/${path.replace(/^\.\//, "")}`;
}

export function toWorkspaceRelativePath(rootPath: string, path: string) {
  const normalizedRoot = normalizePath(rootPath).replace(/\/+$/, "");
  const normalizedPath = normalizePath(path);
  if (normalizedPath === normalizedRoot) {
    return ".";
  }
  if (normalizedPath.startsWith(`${normalizedRoot}/`)) {
    return normalizedPath.slice(normalizedRoot.length + 1);
  }
  return path;
}

function normalizeRunConfiguration(
  item: unknown,
  index: number,
  rootPath: string,
  version: number,
): RunConfiguration {
  if (!isRecord(item)) {
    throw new Error(`configurations[${index}] は object である必要があります`);
  }
  if (typeof item.name !== "string" || !item.name.trim()) {
    throw new Error(`configurations[${index}].name が必要です`);
  }
  const targetPath = migratedField(item, "target_path", "targetPath", index);
  if (typeof targetPath !== "string" || !targetPath.trim()) {
    throw new Error(`configurations[${index}].target_path が必要です`);
  }
  const timeoutMs = migratedField(item, "timeout_ms", "timeoutMs", index);
  const debugInfo = migratedField(item, "debug_info", "debugInfo", index);
  const emitAssembly = migratedField(item, "emit_assembly", "emitAssembly", index);
  const inheritEnvironment = migratedField(item, "inherit_environment", "inheritEnvironment", index);
  const name = item.name;
  const id = typeof item.id === "string" && item.id.trim() ? item.id : stableRunConfigurationId(name);
  const engine = normalizeEngine(item, index, version);
  const profile = item.profile === undefined ? "normal" : item.profile;
  if (!isExecutionProfile(profile)) {
    throw new Error(`configurations[${index}].profile が不正です: ${String(profile)}`);
  }
  const base = {
    id,
    name,
    targetPath: resolveWorkspacePath(rootPath, targetPath),
    profile,
    capabilities: stringArrayOrUndefined(item.capabilities),
    args: stringArrayOrUndefined(item.args),
    env: stringRecordOrUndefined(item.env),
    cwd: typeof item.cwd === "string" ? resolveWorkspacePath(rootPath, item.cwd) : undefined,
    stdin: typeof item.stdin === "string" ? item.stdin : undefined,
    timeoutMs: typeof timeoutMs === "number" ? timeoutMs : undefined,
    inheritEnvironment: typeof inheritEnvironment === "boolean" ? inheritEnvironment : undefined,
    debugInfo: typeof debugInfo === "boolean" ? debugInfo : undefined,
    emitAssembly: typeof emitAssembly === "boolean" ? emitAssembly : undefined,
    source: "file" as const,
  };
  const rawEngineOptions = isRecord(item.engine_options) ? item.engine_options : {};
  if (engine === "aot") {
    return {
      ...base,
      engine,
      engineOptions: normalizeAotEngineOptions(item, rawEngineOptions),
    };
  }
  if (engine === "llvm_jit") {
    return {
      ...base,
      engine,
      engineOptions: normalizeJitEngineOptions(rawEngineOptions, index),
    };
  }
  return {
    ...base,
    engine,
    engineOptions: normalizeMirEngineOptions(rawEngineOptions),
  };
}

function toPersistedRunConfiguration(configuration: RunConfiguration, rootPath: string): PersistedRunConfiguration {
  return omitUndefined({
    id: configuration.id || stableRunConfigurationId(configuration.name),
    name: configuration.name,
    target_path: toWorkspaceRelativePath(rootPath, configuration.targetPath),
    engine: configuration.engine,
    profile: configuration.profile,
    capabilities: configuration.capabilities,
    args: configuration.args,
    env: configuration.env,
    cwd: configuration.cwd ? toWorkspaceRelativePath(rootPath, configuration.cwd) : undefined,
    stdin: configuration.stdin,
    timeout_ms: configuration.timeoutMs,
    inherit_environment: configuration.inheritEnvironment,
    debug_info: configuration.debugInfo,
    emit_assembly: configuration.emitAssembly,
    engine_options: serializeEngineOptions(configuration),
  });
}

function normalizeEngine(item: Record<string, unknown>, index: number, version: number): ExecutionEngine {
  if (version >= 3) {
    if (!isExecutionEngine(item.engine)) {
      throw new Error(`configurations[${index}].engine が必要です`);
    }
    if (item.backend !== undefined) {
      throw new Error(`configurations[${index}] にversion 3ではbackendを指定できません`);
    }
    return item.engine;
  }
  if (item.engine !== undefined && !isExecutionEngine(item.engine)) {
    throw new Error(`configurations[${index}].engine が不正です: ${String(item.engine)}`);
  }
  if (isExecutionEngine(item.engine)) {
    return item.engine;
  }
  if (item.backend !== undefined && item.backend !== "default" && item.backend !== "llvm") {
    throw new Error(`configurations[${index}].backend が不正です: ${String(item.backend)}`);
  }
  return "aot";
}

function normalizeAotEngineOptions(
  legacy: Record<string, unknown>,
  options: Record<string, unknown>,
): AotEngineOptions | undefined {
  const optimization = typeof options.optimization === "string"
    ? options.optimization
    : typeof legacy.optimization === "string"
      ? legacy.optimization
      : undefined;
  const keepArtifacts = typeof options.keep_artifacts === "boolean"
    ? options.keep_artifacts
    : typeof legacy.keep_artifacts === "boolean"
      ? legacy.keep_artifacts
      : typeof legacy.keepArtifacts === "boolean"
        ? legacy.keepArtifacts
        : undefined;
  const result = omitUndefined({
    optimization,
    cacheDirectory: typeof options.cache_directory === "string" ? options.cache_directory : undefined,
    keepArtifacts,
  });
  return Object.keys(result).length > 0 ? result : undefined;
}

function normalizeJitEngineOptions(options: Record<string, unknown>, index: number): LlvmJitEngineOptions | undefined {
  const driver = optionalEnum(options.driver, ["orc", "lli"] as const, index, "driver");
  const isolation = optionalEnum(options.isolation, ["executor", "in_process"] as const, index, "isolation");
  const materialization = optionalEnum(options.materialization, ["eager", "lazy"] as const, index, "materialization");
  const result = omitUndefined({
    driver,
    isolation,
    materialization,
    allowedSymbols: stringArrayOrUndefined(options.allowed_symbols),
  });
  return Object.keys(result).length > 0 ? result : undefined;
}

function normalizeMirEngineOptions(options: Record<string, unknown>): MirEngineOptions | undefined {
  const result = omitUndefined({
    maxSteps: numberOrUndefined(options.max_steps),
    maxCallDepth: numberOrUndefined(options.max_call_depth),
    maxAllocationBytes: numberOrUndefined(options.max_allocation_bytes),
    trace: typeof options.trace === "boolean" ? options.trace : undefined,
    maxTraceEvents: numberOrUndefined(options.max_trace_events),
    deterministicSeed: numberOrUndefined(options.deterministic_seed),
  });
  return Object.keys(result).length > 0 ? result : undefined;
}

function serializeEngineOptions(configuration: RunConfiguration): Record<string, unknown> | undefined {
  const options = configuration.engineOptions;
  if (!options) {
    return undefined;
  }
  if (configuration.engine === "aot") {
    const value = options as AotEngineOptions;
    return omitUndefined({
      optimization: value.optimization,
      cache_directory: value.cacheDirectory,
      keep_artifacts: value.keepArtifacts,
    });
  }
  if (configuration.engine === "llvm_jit") {
    const value = options as LlvmJitEngineOptions;
    return omitUndefined({
      driver: value.driver,
      isolation: value.isolation,
      materialization: value.materialization,
      allowed_symbols: value.allowedSymbols,
    });
  }
  const value = options as MirEngineOptions;
  return omitUndefined({
    max_steps: value.maxSteps,
    max_call_depth: value.maxCallDepth,
    max_allocation_bytes: value.maxAllocationBytes,
    trace: value.trace,
    max_trace_events: value.maxTraceEvents,
    deterministic_seed: value.deterministicSeed,
  });
}

function validateEngineOptions(configuration: RunConfiguration): string | undefined {
  const options = configuration.engineOptions;
  if (configuration.engine === "llvm_jit" && !configuration.capabilities?.includes("jit")) {
    return "LLVM JITにはjit capabilityが必要です";
  }
  if (configuration.profile === "const" && (configuration.capabilities?.length ?? 0) > 0) {
    return "const profileではeffect capabilityを指定できません";
  }
  if (!options) {
    return undefined;
  }
  if (configuration.engine === "aot") {
    const value = options as AotEngineOptions;
    if (value.optimization && !["0", "1", "2", "3", "s", "z"].includes(value.optimization)) {
      return "optimizationは0 / 1 / 2 / 3 / s / zのいずれかです";
    }
  }
  if (configuration.engine === "llvm_jit") {
    const value = options as LlvmJitEngineOptions;
    if (value.isolation === "in_process" && !configuration.inheritEnvironment) {
      return "in_process JITにはinheritEnvironmentの明示同意が必要です";
    }
    if (value.allowedSymbols?.length && !configuration.capabilities?.some((item) => item === "native" || item === "ffi")) {
      return "allowedSymbolsにはnativeまたはffi capabilityが必要です";
    }
  }
  const numericValues = configuration.engine === "mir"
    ? Object.entries(options as MirEngineOptions).filter(([key]) => key !== "trace")
    : [];
  if (numericValues.some(([, value]) => value !== undefined && (!Number.isFinite(value) || Number(value) < 0))) {
    return "MIR resource optionは0以上の数値である必要があります";
  }
  return undefined;
}

function migratedField(item: Record<string, unknown>, canonical: string, legacy: string, index: number) {
  if (item[canonical] !== undefined && item[legacy] !== undefined) {
    throw new Error(`configurations[${index}] に ${canonical} と ${legacy} を同時指定できません`);
  }
  return item[canonical] ?? item[legacy];
}

function stableRunConfigurationId(name: string) {
  return name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9._-]+/g, "-")
    .replace(/^-+|-+$/g, "") || "run-config";
}

function optionalEnum<T extends readonly string[]>(
  value: unknown,
  allowed: T,
  index: number,
  field: string,
): T[number] | undefined {
  if (value === undefined) {
    return undefined;
  }
  if (typeof value !== "string" || !allowed.includes(value)) {
    throw new Error(`configurations[${index}].engine_options.${field} が不正です: ${String(value)}`);
  }
  return value;
}

function isExecutionEngine(value: unknown): value is ExecutionEngine {
  return value === "aot" || value === "llvm_jit" || value === "mir";
}

function isExecutionProfile(value: unknown): value is ExecutionProfile {
  return value === "normal" || value === "deterministic" || value === "debug" || value === "const";
}

function stringArrayOrUndefined(value: unknown) {
  return Array.isArray(value) && value.every((item) => typeof item === "string") ? value : undefined;
}

function stringRecordOrUndefined(value: unknown) {
  if (!isRecord(value)) {
    return undefined;
  }
  const entries = Object.entries(value).filter((entry): entry is [string, string] => typeof entry[1] === "string");
  return Object.fromEntries(entries);
}

function numberOrUndefined(value: unknown) {
  return typeof value === "number" ? value : undefined;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function omitUndefined<T extends Record<string, unknown>>(value: T) {
  return Object.fromEntries(Object.entries(value).filter(([, entryValue]) => entryValue !== undefined)) as T;
}

function normalizePath(path: string) {
  return path.replace(/\\/g, "/");
}
