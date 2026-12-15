import { Copy, Play, Plus, RefreshCw, RotateCcw, Save, Square, Trash2 } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import type { ExecutionEngineDescriptor, RunConfiguration } from "@/types";
import { validateRunConfiguration } from "../../../../shared/runConfigurationModel";

export type RunConfigurationLastResult = {
  action: "run" | "debug";
  status: "running" | "success" | "failed" | "cancelled";
  startedAt: number;
  finishedAt?: number;
  durationMs?: number;
  summary?: string;
  outputChannel?: "build" | "run";
};

export type RunConfigurationPanelLabels = {
  heading: string;
  configurationSelect: string;
  configurationsList: string;
  editor: string;
  configCount: (count: number) => string;
  unsaved: string;
  runSelected: string;
  debugSelected: string;
  cancel: string;
  refresh: string;
  new: string;
  newConfigurationName: string;
  duplicate: string;
  copySuffix: string;
  save: string;
  revert: string;
  delete: string;
  name: string;
  nameInput: string;
  targetPath: string;
  targetPathInput: string;
  workingDirectory: string;
  workingDirectoryInput: string;
  workspaceRootPlaceholder: string;
  engine: string;
  engineInput: string;
  profile: string;
  profileInput: string;
  capabilities: string;
  capabilitiesInput: string;
  capabilitiesPlaceholder: string;
  arguments: string;
  argumentsInput: string;
  argumentsPlaceholder: string;
  environment: string;
  add: string;
  environmentNameInput: string;
  environmentValueInput: (key: string) => string;
  removeEnvironment: (key: string) => string;
  environmentEmpty: string;
  stdin: string;
  stdinInput: string;
  timeout: string;
  timeoutInput: string;
  timeoutPlaceholder: string;
  detailsArgs: string;
  detailsEnv: string;
  detailsTimeout: string;
  detailsEngine: string;
  detailsLast: string;
  lastResult: string;
  openOutput: string;
  emptyTitle: string;
  emptyDescription: string;
  newConfiguration: string;
  temporary: string;
  action: Record<RunConfigurationLastResult["action"], string>;
  resultStatus: Record<RunConfigurationLastResult["status"], string>;
  runningDuration: string;
};

type RunConfigurationPanelProps = {
  configurations: RunConfiguration[];
  selectedId: string;
  lastResults: Partial<Record<string, RunConfigurationLastResult>>;
  labels: RunConfigurationPanelLabels;
  status: string;
  engineDescriptors: ExecutionEngineDescriptor[];
  onSelect: (id: string) => void;
  onRefresh: () => void | Promise<void>;
  onRun: () => void | Promise<void>;
  onDebug: () => void | Promise<void>;
  onCancel: () => void | Promise<void>;
  onOpenOutput: (channel: "build" | "run") => void;
  onSaveConfiguration: (configuration: RunConfiguration) => void | Promise<void>;
  onDeleteConfiguration: (id: string) => void | Promise<void>;
};

export function RunConfigurationPanel({
  configurations,
  selectedId,
  lastResults,
  labels,
  status,
  engineDescriptors,
  onSelect,
  onRefresh,
  onRun,
  onDebug,
  onCancel,
  onOpenOutput,
  onSaveConfiguration,
  onDeleteConfiguration,
}: RunConfigurationPanelProps) {
  const selected = configurations.find((configuration) => configuration.id === selectedId);
  const selectedResult = selected ? lastResults[selected.id] : undefined;
  const [draft, setDraft] = useState<RunConfiguration | null>(selected ?? null);

  useEffect(() => {
    setDraft(selected ?? null);
  }, [selected]);

  const validation = useMemo(() => (
    draft ? validateRunConfiguration(draft) : { valid: false, errors: {} }
  ), [draft]);
  const dirty = Boolean(draft && selected && JSON.stringify(draft) !== JSON.stringify(selected));
  const canPersistDraft = Boolean(draft && validation.valid);
  const selectedIsTemporary = selected?.source === "temporary";
  const selectedDescriptor = selected
    ? engineDescriptors.find((descriptor) => descriptor.engine === selected.engine)
    : undefined;
  const draftDescriptor = draft
    ? engineDescriptors.find((descriptor) => descriptor.engine === draft.engine)
    : undefined;

  const updateDraft = (patch: Partial<RunConfiguration>) => {
    setDraft((current) => current ? { ...current, ...patch } as RunConfiguration : current);
  };
  const updateEngineOptions = (patch: Record<string, unknown>) => {
    if (!draft) {
      return;
    }
    updateDraft({ engineOptions: { ...(draft.engineOptions ?? {}), ...patch } } as Partial<RunConfiguration>);
  };
  const updateArgs = (value: string) => {
    const args = value.split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
    updateDraft({ args: args.length > 0 ? args : undefined });
  };
  const updateCapabilities = (value: string) => {
    const capabilities = value.split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
    updateDraft({ capabilities: capabilities.length > 0 ? [...new Set(capabilities)] : undefined });
  };
  const updateEnvKey = (oldKey: string, nextKey: string) => {
    if (!draft) {
      return;
    }
    const env = { ...(draft.env ?? {}) };
    const value = env[oldKey] ?? "";
    delete env[oldKey];
    if (nextKey.trim()) {
      env[nextKey.trim()] = value;
    }
    updateDraft({ env: Object.keys(env).length > 0 ? env : undefined });
  };
  const updateEnvValue = (key: string, value: string) => {
    const env = { ...(draft?.env ?? {}) };
    env[key] = value;
    updateDraft({ env });
  };
  const addEnvRow = () => {
    const env = { ...(draft?.env ?? {}) };
    let index = 1;
    while (`KEY_${index}` in env) {
      index += 1;
    }
    env[`KEY_${index}`] = "";
    updateDraft({ env });
  };
  const removeEnvRow = (key: string) => {
    const env = { ...(draft?.env ?? {}) };
    delete env[key];
    updateDraft({ env: Object.keys(env).length > 0 ? env : undefined });
  };

  const createNewDraft = () => {
    const now = Date.now();
    setDraft({
      id: `run-${now}`,
      name: labels.newConfigurationName,
      targetPath: selected?.targetPath ?? "",
      cwd: selected?.cwd,
      engine: "aot",
      profile: "normal",
    });
  };

  const duplicateSelected = () => {
    if (!selected) {
      return;
    }
    const now = Date.now();
    setDraft({
      ...selected,
      id: `${selected.id}-copy-${now}`,
      name: `${selected.name} ${labels.copySuffix}`,
      source: "file",
    });
  };

  return (
    <div className="bottom-content run-config-panel">
      <div className="bottom-content__header run-config-panel__header">
        <div className="run-config-panel__status">
          <h2 className="sr-only">{labels.heading}</h2>
          <span>{status}</span>
          <span className="metric-pill">{labels.configCount(configurations.length)}</span>
          {dirty ? <span className="metric-pill metric-pill--warning">{labels.unsaved}</span> : null}
        </div>
        <div className="run-config-panel__controls">
          <label>
            <span className="sr-only">{labels.configurationSelect}</span>
            <select
              value={selectedId}
              disabled={configurations.length === 0}
              onChange={(event) => onSelect(event.currentTarget.value)}
            >
              {configurations.map((configuration) => (
                <option key={configuration.id} value={configuration.id}>
                  {configuration.name}
                </option>
              ))}
            </select>
          </label>
          <button
            type="button"
            onClick={() => void onRun()}
            disabled={!selected || selectedDescriptor?.run_supported === false || selectedDescriptor?.support === "unavailable"}
            title={selectedDescriptor?.unavailable_reason ?? undefined}
          >
            <Play size={14} strokeWidth={2} />
            <span>{labels.runSelected}</span>
          </button>
          <button
            type="button"
            onClick={() => void onDebug()}
            disabled={!selected || selectedDescriptor?.debug_supported === false}
          >
            <Play size={14} strokeWidth={2} />
            <span>{labels.debugSelected}</span>
          </button>
          <button type="button" onClick={() => void onCancel()}>
            <Square size={14} strokeWidth={2} />
            <span>{labels.cancel}</span>
          </button>
          <button
            type="button"
            className="icon-button run-config-panel__refresh"
            title={labels.refresh}
            aria-label={labels.refresh}
            onClick={() => void onRefresh()}
          >
            <RefreshCw size={14} strokeWidth={2} />
          </button>
        </div>
      </div>
      <div className="bottom-content__body run-config-panel__body">
        {draft ? (
          <div className="run-config-panel__editor">
            <aside className="run-config-panel__list" aria-label={labels.configurationsList}>
              <div className="run-config-panel__list-actions">
                <button type="button" onClick={createNewDraft}>
                  <Plus size={14} strokeWidth={2} />
                  <span>{labels.new}</span>
                </button>
                <button type="button" onClick={duplicateSelected} disabled={!selected}>
                  <Copy size={14} strokeWidth={2} />
                  <span>{labels.duplicate}</span>
                </button>
              </div>
              {configurations.map((configuration) => (
                <RunConfigurationListItem
                  key={configuration.id}
                  configuration={configuration}
                  active={configuration.id === selectedId}
                  lastResult={lastResults[configuration.id]}
                  labels={labels}
                  onSelect={onSelect}
                />
              ))}
            </aside>
            <section className="run-config-panel__form" aria-label={labels.editor}>
              <div className="run-config-panel__form-actions">
                <button
                  type="button"
                  onClick={() => void onSaveConfiguration(draft)}
                  disabled={!canPersistDraft}
                >
                  <Save size={14} strokeWidth={2} />
                  <span>{labels.save}</span>
                </button>
                <button type="button" onClick={() => setDraft(selected ?? null)} disabled={!selected || !dirty}>
                  <RotateCcw size={14} strokeWidth={2} />
                  <span>{labels.revert}</span>
                </button>
                <button
                  type="button"
                  onClick={() => selected ? void onDeleteConfiguration(selected.id) : undefined}
                  disabled={!selected || selectedIsTemporary}
                >
                  <Trash2 size={14} strokeWidth={2} />
                  <span>{labels.delete}</span>
                </button>
              </div>
              <label>
                <span>{labels.name}</span>
                <input
                  value={draft.name}
                  aria-label={labels.nameInput}
                  onChange={(event) => updateDraft({ name: event.currentTarget.value })}
                />
                {validation.errors.name ? <small>{validation.errors.name}</small> : null}
              </label>
              <label>
                <span>{labels.targetPath}</span>
                <input
                  value={draft.targetPath}
                  aria-label={labels.targetPathInput}
                  onChange={(event) => updateDraft({ targetPath: event.currentTarget.value })}
                />
                {validation.errors.targetPath ? <small>{validation.errors.targetPath}</small> : null}
              </label>
              <label>
                <span>{labels.workingDirectory}</span>
                <input
                  value={draft.cwd ?? ""}
                  aria-label={labels.workingDirectoryInput}
                  placeholder={labels.workspaceRootPlaceholder}
                  onChange={(event) => updateDraft({ cwd: event.currentTarget.value || undefined })}
                />
              </label>
              <label>
                <span>{labels.engine}</span>
                <select
                  value={draft.engine}
                  aria-label={labels.engineInput}
                  onChange={(event) => updateDraft({
                    engine: event.currentTarget.value as RunConfiguration["engine"],
                    engineOptions: undefined,
                  })}
                >
                  {(["aot", "llvm_jit", "mir"] as const).map((engine) => {
                    const descriptor = engineDescriptors.find((item) => item.engine === engine);
                    const label = engine === "aot" ? "AOT" : engine === "llvm_jit" ? "LLVM JIT" : "MIR interpreter";
                    return (
                      <option key={engine} value={engine} disabled={descriptor?.support === "unavailable"}>
                        {label}{descriptor?.support === "experimental" ? " (experimental)" : descriptor?.support === "unavailable" ? " (unavailable)" : ""}
                      </option>
                    );
                  })}
                </select>
                {draftDescriptor?.unavailable_reason ? <small>{draftDescriptor.unavailable_reason}</small> : null}
                {validation.errors.engine ? <small>{validation.errors.engine}</small> : null}
              </label>
              <label>
                <span>{labels.profile}</span>
                <select
                  value={draft.profile}
                  aria-label={labels.profileInput}
                  onChange={(event) => updateDraft({ profile: event.currentTarget.value as RunConfiguration["profile"] })}
                >
                  {(["normal", "deterministic", "debug", "const"] as const).map((profile) => (
                    <option
                      key={profile}
                      value={profile}
                      disabled={Boolean(draftDescriptor && !draftDescriptor.profiles.includes(profile))}
                    >
                      {profile}
                    </option>
                  ))}
                </select>
                {validation.errors.profile ? <small>{validation.errors.profile}</small> : null}
              </label>
              <label>
                <span>{labels.capabilities}</span>
                <textarea
                  value={draft.capabilities?.join("\n") ?? ""}
                  aria-label={labels.capabilitiesInput}
                  rows={3}
                  placeholder={labels.capabilitiesPlaceholder}
                  onChange={(event) => updateCapabilities(event.currentTarget.value)}
                />
                {validation.errors.capabilities ? <small>{validation.errors.capabilities}</small> : null}
              </label>
              <fieldset className="run-config-panel__engine-options">
                <legend>Engine options</legend>
                {draft.engine === "aot" ? (
                  <>
                    <label>
                      <span>optimization</span>
                      <select
                        value={draft.engineOptions?.optimization ?? "0"}
                        onChange={(event) => updateEngineOptions({ optimization: event.currentTarget.value })}
                      >
                        {(["0", "1", "2", "3", "s", "z"] as const).map((level) => <option key={level} value={level}>{level}</option>)}
                      </select>
                    </label>
                    <label>
                      <span>cache_directory</span>
                      <input
                        value={draft.engineOptions?.cacheDirectory ?? ""}
                        onChange={(event) => updateEngineOptions({ cacheDirectory: event.currentTarget.value || undefined })}
                      />
                    </label>
                    <label>
                      <input
                        type="checkbox"
                        checked={draft.engineOptions?.keepArtifacts ?? false}
                        onChange={(event) => updateEngineOptions({ keepArtifacts: event.currentTarget.checked })}
                      />
                      <span>keep_artifacts</span>
                    </label>
                  </>
                ) : null}
                {draft.engine === "llvm_jit" ? (
                  <>
                    <label>
                      <span>driver</span>
                      <select value={draft.engineOptions?.driver ?? "orc"} onChange={(event) => updateEngineOptions({ driver: event.currentTarget.value })}>
                        <option value="orc">orc</option>
                        <option value="lli">lli</option>
                      </select>
                    </label>
                    <label>
                      <span>isolation</span>
                      <select value={draft.engineOptions?.isolation ?? "executor"} onChange={(event) => updateEngineOptions({ isolation: event.currentTarget.value })}>
                        <option value="executor">executor</option>
                        <option value="in_process">in_process (unsafe)</option>
                      </select>
                    </label>
                    <label>
                      <span>materialization</span>
                      <select value={draft.engineOptions?.materialization ?? "eager"} onChange={(event) => updateEngineOptions({ materialization: event.currentTarget.value })}>
                        <option value="eager">eager</option>
                        <option value="lazy">lazy</option>
                      </select>
                    </label>
                    <label>
                      <span>allowed_symbols</span>
                      <textarea
                        rows={3}
                        value={draft.engineOptions?.allowedSymbols?.join("\n") ?? ""}
                        onChange={(event) => updateEngineOptions({ allowedSymbols: event.currentTarget.value.split(/\r?\n/).map((item) => item.trim()).filter(Boolean) })}
                      />
                    </label>
                  </>
                ) : null}
                {draft.engine === "mir" ? (
                  <>
                    {([
                      ["max_steps", "maxSteps", 1_000_000],
                      ["max_call_depth", "maxCallDepth", 256],
                      ["max_allocation_bytes", "maxAllocationBytes", 268_435_456],
                      ["max_trace_events", "maxTraceEvents", 10_000],
                      ["deterministic_seed", "deterministicSeed", 0],
                    ] as const).map(([label, key, placeholder]) => (
                      <label key={key}>
                        <span>{label}</span>
                        <input
                          type="number"
                          min={0}
                          placeholder={String(placeholder)}
                          value={draft.engineOptions?.[key] ?? ""}
                          onChange={(event) => updateEngineOptions({ [key]: event.currentTarget.value ? Number(event.currentTarget.value) : undefined })}
                        />
                      </label>
                    ))}
                    <label>
                      <input type="checkbox" checked={draft.engineOptions?.trace ?? false} onChange={(event) => updateEngineOptions({ trace: event.currentTarget.checked })} />
                      <span>trace</span>
                    </label>
                  </>
                ) : null}
                <label>
                  <input
                    type="checkbox"
                    checked={draft.inheritEnvironment ?? false}
                    onChange={(event) => updateDraft({ inheritEnvironment: event.currentTarget.checked })}
                  />
                  <span>inherit_environment</span>
                </label>
                {validation.errors.engineOptions ? <small>{validation.errors.engineOptions}</small> : null}
              </fieldset>
              <label>
                <span>{labels.arguments}</span>
                <textarea
                  value={draft.args?.join("\n") ?? ""}
                  aria-label={labels.argumentsInput}
                  rows={3}
                  placeholder={labels.argumentsPlaceholder}
                  onChange={(event) => updateArgs(event.currentTarget.value)}
                />
                {validation.errors.args ? <small>{validation.errors.args}</small> : null}
              </label>
              <div className="run-config-panel__env-editor">
                <div className="run-config-panel__field-header">
                  <span>{labels.environment}</span>
                  <button type="button" onClick={addEnvRow}>
                    <Plus size={13} strokeWidth={2} />
                    <span>{labels.add}</span>
                  </button>
                </div>
                {Object.entries(draft.env ?? {}).length > 0 ? (
                  Object.entries(draft.env ?? {}).map(([key, value]) => (
                    <div className="run-config-panel__env-row" key={key}>
                      <input
                        value={key}
                        aria-label={labels.environmentNameInput}
                        onChange={(event) => updateEnvKey(key, event.currentTarget.value)}
                      />
                      <input
                        value={value}
                        aria-label={labels.environmentValueInput(key)}
                        onChange={(event) => updateEnvValue(key, event.currentTarget.value)}
                      />
                      <button type="button" title={labels.removeEnvironment(key)} aria-label={labels.removeEnvironment(key)} onClick={() => removeEnvRow(key)}>
                        <Trash2 size={13} strokeWidth={2} />
                      </button>
                    </div>
                  ))
                ) : (
                  <div className="run-config-panel__hint">{labels.environmentEmpty}</div>
                )}
                {validation.errors.env ? <small>{validation.errors.env}</small> : null}
              </div>
              <label>
                <span>{labels.stdin}</span>
                <textarea
                  value={draft.stdin ?? ""}
                  aria-label={labels.stdinInput}
                  rows={3}
                  onChange={(event) => updateDraft({ stdin: event.currentTarget.value || undefined })}
                />
              </label>
              <label>
                <span>{labels.timeout}</span>
                <input
                  type="number"
                  min={0}
                  value={draft.timeoutMs ?? ""}
                  aria-label={labels.timeoutInput}
                  placeholder={labels.timeoutPlaceholder}
                  onChange={(event) => updateDraft({
                    timeoutMs: event.currentTarget.value
                      ? Number(event.currentTarget.value)
                      : undefined,
                  })}
                />
                {validation.errors.timeoutMs ? <small>{validation.errors.timeoutMs}</small> : null}
              </label>
              <dl className="run-config-panel__details">
                <div>
                  <dt>{labels.detailsEngine}</dt>
                  <dd>{draft.engine} / {draft.profile}</dd>
                </div>
                <div>
                  <dt>{labels.detailsArgs}</dt>
                  <dd title={draft.args?.join(" ") || "-"}>{draft.args?.join(" ") || "-"}</dd>
                </div>
                <div>
                  <dt>{labels.detailsEnv}</dt>
                  <dd title={draft.env ? Object.keys(draft.env).join(", ") : "-"}>
                    {draft.env ? Object.keys(draft.env).join(", ") : "-"}
                  </dd>
                </div>
                <div>
                  <dt>{labels.detailsTimeout}</dt>
                  <dd>{draft.timeoutMs == null ? "-" : `${draft.timeoutMs}ms`}</dd>
                </div>
                <div>
                  <dt>{labels.detailsLast}</dt>
                  <dd title={formatLastResultTitle(selectedResult, labels)}>
                    {selectedResult ? `${labels.action[selectedResult.action]} ${labels.resultStatus[selectedResult.status]}` : "-"}
                  </dd>
                </div>
              </dl>
              {selectedResult ? (
                <div className="run-config-panel__last-result" aria-label={labels.lastResult}>
                  <span className={`run-config-panel__result-badge run-config-panel__result-badge--${selectedResult.status}`}>
                    {labels.resultStatus[selectedResult.status]}
                  </span>
                  <span>{labels.action[selectedResult.action]}</span>
                  <span>{formatDuration(selectedResult, labels)}</span>
                  <span>{formatFinishedAt(selectedResult)}</span>
                  {selectedResult.summary ? <strong title={selectedResult.summary}>{selectedResult.summary}</strong> : null}
                  {selectedResult.outputChannel ? (
                    <button type="button" onClick={() => onOpenOutput(selectedResult.outputChannel!)}>
                      {labels.openOutput}
                    </button>
                  ) : null}
                </div>
              ) : null}
            </section>
          </div>
        ) : (
          <div className="empty-panel-state">
            <strong>{labels.emptyTitle}</strong>
            <p>{labels.emptyDescription}</p>
            <button type="button" onClick={createNewDraft}>
              <Plus size={14} strokeWidth={2} />
              <span>{labels.newConfiguration}</span>
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

function RunConfigurationListItem({
  configuration,
  active,
  lastResult,
  labels,
  onSelect,
}: {
  configuration: RunConfiguration;
  active: boolean;
  lastResult?: RunConfigurationLastResult;
  labels: RunConfigurationPanelLabels;
  onSelect: (id: string) => void;
}) {
  return (
    <button
      type="button"
      className={
        active
          ? "run-config-panel__list-item run-config-panel__list-item--active"
          : "run-config-panel__list-item"
      }
      onClick={() => onSelect(configuration.id)}
    >
      <strong>{configuration.name}</strong>
      <span>{configuration.targetPath}</span>
      <div className="run-config-panel__list-meta">
        <small>{configuration.engine} / {configuration.profile}</small>
        {configuration.source === "temporary" ? <small>{labels.temporary}</small> : null}
        {lastResult ? (
          <span
            className={`run-config-panel__result-badge run-config-panel__result-badge--${lastResult.status}`}
            title={formatLastResultTitle(lastResult, labels)}
          >
            {labels.action[lastResult.action]} {labels.resultStatus[lastResult.status]}
          </span>
        ) : null}
      </div>
    </button>
  );
}

function formatDuration(result: RunConfigurationLastResult, labels: RunConfigurationPanelLabels) {
  if (result.status === "running") {
    return labels.runningDuration;
  }
  if (result.durationMs == null) {
    return "-";
  }
  return result.durationMs < 1000
    ? `${result.durationMs}ms`
    : `${(result.durationMs / 1000).toFixed(1)}s`;
}

function formatFinishedAt(result: RunConfigurationLastResult) {
  if (result.status === "running" || result.finishedAt == null) {
    return "-";
  }
  return new Date(result.finishedAt).toLocaleTimeString();
}

function formatLastResultTitle(result: RunConfigurationLastResult | undefined, labels: RunConfigurationPanelLabels) {
  if (!result) {
    return "-";
  }
  return [
    `action=${labels.action[result.action]}`,
    `status=${labels.resultStatus[result.status]}`,
    `duration=${formatDuration(result, labels)}`,
    `finished=${formatFinishedAt(result)}`,
    result.summary ? `summary=${result.summary}` : null,
  ].filter(Boolean).join(" / ");
}
