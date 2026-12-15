import {
  Bug,
  Binary,
  Circle,
  CirclePause,
  CircleSlash,
  Cpu,
  ChevronRight,
  ChevronDown,
  ChevronUp,
  FileCode,
  FileText,
  Plus,
  Play,
  RotateCcw,
  Send,
  StepForward,
  Square,
  Trash2,
} from "lucide-react";
import { useState, type CSSProperties, type FormEvent } from "react";
import type { StoredBreakpoint } from "../../stores/breakpointStore";
import type { DebugScope, DebugSessionState, DebugStackFrame, DebugVariable } from "../../types";

export type DebugPreflightItem = {
  id: string;
  label: string;
  status: "pending" | "ok" | "warning" | "error";
  detail?: string;
};

export type DebugExpressionItem = {
  id: string;
  expression: string;
  status: "pending" | "ok" | "error";
  result?: string;
  type?: string;
  error?: string;
};

export type DebugArtifactItem = {
  id: "source" | "mir" | "trace" | "llvm" | "assembly" | "disassembly";
  label: string;
  detail: string;
  path?: string | null;
  available: boolean;
  locationStatus?: "matched" | "nearest" | "missing" | "unknown";
  locationDetail?: string;
};

export type DebugPanelLabels = {
  title: string;
  controls: string;
  start: string;
  continue: string;
  pause: string;
  stepOver: string;
  stepInto: string;
  stepOut: string;
  stop: string;
  debuggeeResource: string;
  preflight: string;
  callStack: string;
  artifacts: string;
  variables: string;
  watch: string;
  debugConsole: string;
  breakpoints: string;
  debugOutput: string;
  noStoppedFrame: string;
  noArtifacts: string;
  noVariables: string;
  noScopeVariables: string;
  watchExpression: string;
  watchPlaceholder: string;
  watchEmpty: string;
  debugConsoleExpression: string;
  debugConsolePlaceholder: string;
  debugConsoleEmpty: string;
  refreshWatch: string;
  removeWatch: string;
  refresh: string;
  remove: string;
  clearAllBreakpoints: string;
  clear: string;
  noBreakpoints: string;
  disabledBreakpoint: string;
  enableBreakpoint: string;
  disableBreakpoint: string;
  enable: string;
  disable: string;
  removeBreakpoint: string;
  expandVariable: string;
  collapseVariable: string;
  unknown: string;
  openArtifact: (label: string) => string;
  artifactLocation: Record<NonNullable<DebugArtifactItem["locationStatus"]>, string>;
  state: Record<DebugSessionState, string>;
  preflightStatus: Record<DebugPreflightItem["status"], string>;
  expressionStatus: Record<DebugExpressionItem["status"], string>;
};

type DebugPanelProps = {
  state: DebugSessionState;
  message?: string;
  activeThreadId?: number;
  activeFrame: DebugStackFrame | null;
  stackFrames: DebugStackFrame[];
  scopes: DebugScope[];
  variablesByReference: Record<number, DebugVariable[]>;
  expandedVariableReferences: Record<number, boolean>;
  breakpointsByPath: Record<string, StoredBreakpoint[]>;
  output: string[];
  preflightItems: DebugPreflightItem[];
  artifacts: DebugArtifactItem[];
  consoleEntries: DebugExpressionItem[];
  watchExpressions: DebugExpressionItem[];
  labels: DebugPanelLabels;
  showHeader?: boolean;
  resourceLabel?: string | null;
  canStart: boolean;
  onStart: () => void;
  onStop: () => void;
  onContinue: () => void;
  onPause: () => void;
  onStepOver: () => void;
  onStepInto: () => void;
  onStepOut: () => void;
  onRevealFrame: (frame: DebugStackFrame) => void;
  onToggleVariable: (variablesReference: number, expanded: boolean) => void;
  onOpenArtifact: (artifact: DebugArtifactItem) => void;
  onEvaluateConsole: (expression: string) => void;
  onAddWatch: (expression: string) => void;
  onRefreshWatch: (watchId: string) => void;
  onRemoveWatch: (watchId: string) => void;
  onSetBreakpointEnabled: (path: string, breakpointId: string, enabled: boolean) => void;
  onRemoveBreakpoint: (path: string, breakpointId: string) => void;
  onClearBreakpoints: () => void;
};

export function DebugPanel({
  state,
  message,
  activeFrame,
  stackFrames,
  scopes,
  variablesByReference,
  expandedVariableReferences,
  breakpointsByPath,
  output,
  preflightItems,
  artifacts,
  consoleEntries,
  watchExpressions,
  labels,
  showHeader = true,
  resourceLabel,
  canStart,
  onStart,
  onStop,
  onContinue,
  onPause,
  onStepOver,
  onStepInto,
  onStepOut,
  onRevealFrame,
  onToggleVariable,
  onOpenArtifact,
  onEvaluateConsole,
  onAddWatch,
  onRefreshWatch,
  onRemoveWatch,
  onSetBreakpointEnabled,
  onRemoveBreakpoint,
  onClearBreakpoints,
}: DebugPanelProps) {
  const running = state === "running" || state === "starting";
  const stopped = state === "stopped";
  const [consoleInput, setConsoleInput] = useState("");
  const [watchInput, setWatchInput] = useState("");
  const breakpointEntries = Object.entries(breakpointsByPath).flatMap(([path, breakpoints]) =>
    breakpoints.map((breakpoint) => ({ path, breakpoint })),
  );

  return (
    <div className="debug-panel">
      {showHeader ? (
        <div className="debug-panel__header">
          <div>
            <h2>{labels.title}</h2>
            <p>{message || debugStateLabel(state, labels)}</p>
          </div>
          <div className="debug-panel__header-actions">
            {resourceLabel ? (
              <span className="debug-panel__resource-badge" title={`${labels.debuggeeResource}: ${resourceLabel}`}>
                <Cpu size={12} strokeWidth={2} aria-hidden="true" />
                <span>{resourceLabel}</span>
              </span>
            ) : null}
            <span className={`debug-panel__state debug-panel__state--${state}`}>
              {debugStateLabel(state, labels)}
            </span>
          </div>
        </div>
      ) : null}
      <div className="debug-panel__controls" aria-label={labels.controls}>
        <button type="button" onClick={onStart} disabled={!canStart || running} title={labels.start}>
          <Play size={14} strokeWidth={2} aria-hidden="true" />
        </button>
        <button type="button" onClick={onContinue} disabled={!stopped} title={labels.continue}>
          <RotateCcw size={14} strokeWidth={2} aria-hidden="true" />
        </button>
        <button type="button" onClick={onPause} disabled={!running} title={labels.pause}>
          <CirclePause size={14} strokeWidth={2} aria-hidden="true" />
        </button>
        <button type="button" onClick={onStepOver} disabled={!stopped} title={labels.stepOver}>
          <StepForward size={14} strokeWidth={2} aria-hidden="true" />
        </button>
        <button type="button" onClick={onStepInto} disabled={!stopped} title={labels.stepInto}>
          <ChevronDown size={14} strokeWidth={2} aria-hidden="true" />
        </button>
        <button type="button" onClick={onStepOut} disabled={!stopped} title={labels.stepOut}>
          <ChevronUp size={14} strokeWidth={2} aria-hidden="true" />
        </button>
        <button type="button" onClick={onStop} disabled={state === "idle"} title={labels.stop}>
          <Square size={14} strokeWidth={2} aria-hidden="true" />
        </button>
        {!showHeader && resourceLabel ? (
          <span className="debug-panel__resource-badge" title={`${labels.debuggeeResource}: ${resourceLabel}`}>
            <Cpu size={12} strokeWidth={2} aria-hidden="true" />
            <span>{resourceLabel}</span>
          </span>
        ) : null}
      </div>

      {preflightItems.length > 0 ? (
        <section className="debug-panel__section">
          <h3>{labels.preflight}</h3>
          <div className="debug-panel__list">
            {preflightItems.map((item) => (
              <div className="debug-panel__preflight" key={item.id}>
                <span className={`debug-panel__preflight-state debug-panel__preflight-state--${item.status}`}>
                  {preflightStatusLabel(item.status, labels)}
                </span>
                <span>{item.label}</span>
                {item.detail ? <small>{item.detail}</small> : null}
              </div>
            ))}
          </div>
        </section>
      ) : null}

      <section className="debug-panel__section">
        <h3>{labels.callStack}</h3>
        {stackFrames.length === 0 ? (
          <div className="debug-panel__empty">{labels.noStoppedFrame}</div>
        ) : (
          <div className="debug-panel__list">
            {stackFrames.map((frame) => (
              <button
                type="button"
                key={frame.id}
                className={`debug-panel__row${
                  activeFrame?.id === frame.id ? " debug-panel__row--active" : ""
                }`}
                onClick={() => onRevealFrame(frame)}
              >
                <span>{frame.name}</span>
                <code>
                  {frame.sourcePath ? compactPath(frame.sourcePath) : labels.unknown}:{frame.line}
                </code>
              </button>
            ))}
          </div>
        )}
      </section>

      <section className="debug-panel__section">
        <h3>{labels.artifacts}</h3>
        {artifacts.length === 0 ? (
          <div className="debug-panel__empty">{labels.noArtifacts}</div>
        ) : (
          <div className="debug-panel__list">
            {artifacts.map((artifact) => (
              <button
                type="button"
                className={`debug-panel__artifact${
                  !artifact.available ? " debug-panel__artifact--unavailable" : ""
                }`}
                key={artifact.id}
                onClick={() => onOpenArtifact(artifact)}
                disabled={!artifact.available}
                title={artifact.available ? labels.openArtifact(artifact.label) : artifact.detail}
              >
                <ArtifactIcon artifactId={artifact.id} />
                <span>{artifact.label}</span>
                <code>{artifact.detail}</code>
                {artifact.locationStatus ? (
                  <small className={`debug-panel__artifact-location debug-panel__artifact-location--${artifact.locationStatus}`}>
                    {artifactLocationLabel(artifact, labels)}
                  </small>
                ) : null}
              </button>
            ))}
          </div>
        )}
      </section>

      <section className="debug-panel__section">
        <h3>{labels.variables}</h3>
        {!activeFrame ? (
          <div className="debug-panel__empty">{labels.noStoppedFrame}</div>
        ) : scopes.length === 0 ? (
          <div className="debug-panel__empty">{labels.noVariables}</div>
        ) : (
          <div className="debug-panel__list">
            {scopes.map((scope) => (
              <div className="debug-panel__scope" key={`${activeFrame.id}:${scope.variablesReference}`}>
                <div className="debug-panel__scope-heading">
                  <span>{scope.name}</span>
                  {scope.expensive ? <small>expensive</small> : null}
                </div>
                {(variablesByReference[scope.variablesReference] ?? []).length === 0 ? (
                  <div className="debug-panel__empty debug-panel__empty--nested">{labels.noScopeVariables}</div>
                ) : (
                  <div className="debug-panel__variable-tree">
                    {(variablesByReference[scope.variablesReference] ?? []).map((variable) => (
                      <VariableRow
                        key={`${scope.variablesReference}:${variable.name}`}
                        variable={variable}
                        depth={0}
                        variablesByReference={variablesByReference}
                        expandedVariableReferences={expandedVariableReferences}
                        labels={labels}
                        onToggleVariable={onToggleVariable}
                      />
                    ))}
                  </div>
                )}
              </div>
            ))}
          </div>
        )}
      </section>

      <section className="debug-panel__section">
        <div className="debug-panel__section-header">
          <h3>{labels.watch}</h3>
        </div>
        <DebugExpressionForm
          label={labels.watchExpression}
          placeholder={labels.watchPlaceholder}
          value={watchInput}
          disabled={!stopped}
          icon="plus"
          onChange={setWatchInput}
          onSubmit={(expression) => {
            onAddWatch(expression);
            setWatchInput("");
          }}
        />
        {watchExpressions.length === 0 ? (
          <div className="debug-panel__empty debug-panel__empty--nested">
            {labels.watchEmpty}
          </div>
        ) : (
          <div className="debug-panel__list">
            {watchExpressions.map((item) => (
              <div className="debug-panel__expression" key={item.id}>
                <ExpressionStatus status={item.status} labels={labels} />
                <span>{item.expression}</span>
                <code>{item.status === "error" ? item.error : item.result}</code>
                {item.type ? <small>{item.type}</small> : null}
                <div className="debug-panel__expression-actions">
                  <button type="button" onClick={() => onRefreshWatch(item.id)} title={labels.refreshWatch}>
                    <RotateCcw size={12} strokeWidth={2} aria-hidden="true" />
                    <span>{labels.refresh}</span>
                  </button>
                  <button type="button" onClick={() => onRemoveWatch(item.id)} title={labels.removeWatch}>
                    <Trash2 size={12} strokeWidth={2} aria-hidden="true" />
                    <span>{labels.remove}</span>
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>

      <section className="debug-panel__section">
        <h3>{labels.debugConsole}</h3>
        <div className="debug-panel__console-log">
          {consoleEntries.length === 0 ? (
            <div className="debug-panel__empty debug-panel__empty--nested">
              {labels.debugConsoleEmpty}
            </div>
          ) : (
            consoleEntries.slice(-20).map((entry) => (
              <div className="debug-panel__console-entry" key={entry.id}>
                <span>&gt; {entry.expression}</span>
                <code>{entry.status === "error" ? entry.error : entry.result}</code>
                {entry.type ? <small>{entry.type}</small> : null}
              </div>
            ))
          )}
        </div>
        <DebugExpressionForm
          label={labels.debugConsoleExpression}
          placeholder={labels.debugConsolePlaceholder}
          value={consoleInput}
          disabled={!stopped}
          icon="send"
          onChange={setConsoleInput}
          onSubmit={(expression) => {
            onEvaluateConsole(expression);
            setConsoleInput("");
          }}
        />
      </section>

      <section className="debug-panel__section">
        <div className="debug-panel__section-header">
          <h3>{labels.breakpoints}</h3>
          {breakpointEntries.length > 0 ? (
            <button type="button" onClick={onClearBreakpoints} title={labels.clearAllBreakpoints}>
              <Trash2 size={12} strokeWidth={2} aria-hidden="true" />
              <span>{labels.clear}</span>
            </button>
          ) : null}
        </div>
        {breakpointEntries.length === 0 ? (
          <div className="debug-panel__empty">{labels.noBreakpoints}</div>
        ) : (
          <div className="debug-panel__list">
            {breakpointEntries.map(({ path, breakpoint }) => (
              <div
                className={`debug-panel__breakpoint${
                  breakpoint.enabled === false ? " debug-panel__breakpoint--disabled" : ""
                }`}
                key={`${path}:${breakpoint.id}`}
              >
                <BreakpointIcon breakpoint={breakpoint} />
                <span>
                  {compactPath(path)}:{breakpoint.line}
                  {breakpoint.adjustedLine && breakpoint.adjustedLine !== breakpoint.line
                    ? ` -> ${breakpoint.adjustedLine}`
                    : ""}
                </span>
                {breakpoint.message ? <small>{breakpoint.message}</small> : null}
                {breakpoint.enabled === false ? <small>{labels.disabledBreakpoint}</small> : null}
                <div className="debug-panel__breakpoint-actions">
                  <button
                    type="button"
                    onClick={() =>
                      onSetBreakpointEnabled(path, breakpoint.id, breakpoint.enabled === false)
                    }
                    title={breakpoint.enabled === false ? labels.enableBreakpoint : labels.disableBreakpoint}
                  >
                    {breakpoint.enabled === false ? (
                      <Bug size={12} strokeWidth={2} aria-hidden="true" />
                    ) : (
                      <CircleSlash size={12} strokeWidth={2} aria-hidden="true" />
                    )}
                    <span>{breakpoint.enabled === false ? labels.enable : labels.disable}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => onRemoveBreakpoint(path, breakpoint.id)}
                    title={labels.removeBreakpoint}
                  >
                    <Trash2 size={12} strokeWidth={2} aria-hidden="true" />
                    <span>{labels.remove}</span>
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>

      <section className="debug-panel__section debug-panel__section--output">
        <h3>{labels.debugOutput}</h3>
        <pre>{output.slice(-40).join("")}</pre>
      </section>
    </div>
  );
}

function DebugExpressionForm({
  label,
  placeholder,
  value,
  disabled,
  icon,
  onChange,
  onSubmit,
}: {
  label: string;
  placeholder: string;
  value: string;
  disabled: boolean;
  icon: "plus" | "send";
  onChange: (value: string) => void;
  onSubmit: (expression: string) => void;
}) {
  const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!value.trim()) {
      return;
    }
    onSubmit(value);
  };

  return (
    <form className="debug-panel__expression-form" onSubmit={handleSubmit}>
      <label className="sr-only">{label}</label>
      <input
        type="text"
        aria-label={label}
        value={value}
        disabled={disabled}
        placeholder={placeholder}
        onChange={(event) => onChange(event.currentTarget.value)}
      />
      <button type="submit" disabled={disabled || !value.trim()} title={label}>
        {icon === "plus" ? (
          <Plus size={12} strokeWidth={2} aria-hidden="true" />
        ) : (
          <Send size={12} strokeWidth={2} aria-hidden="true" />
        )}
      </button>
    </form>
  );
}

function ExpressionStatus({
  status,
  labels,
}: {
  status: DebugExpressionItem["status"];
  labels: DebugPanelLabels;
}) {
  const label = labels.expressionStatus[status];
  return <span className={`debug-panel__expression-state debug-panel__expression-state--${status}`}>{label}</span>;
}

function ArtifactIcon({ artifactId }: { artifactId: DebugArtifactItem["id"] }) {
  switch (artifactId) {
    case "source":
      return <FileText size={12} strokeWidth={2} aria-hidden="true" />;
    case "mir":
      return <FileCode size={12} strokeWidth={2} aria-hidden="true" />;
    case "trace":
      return <FileText size={12} strokeWidth={2} aria-hidden="true" />;
    case "llvm":
      return <Cpu size={12} strokeWidth={2} aria-hidden="true" />;
    case "assembly":
      return <Binary size={12} strokeWidth={2} aria-hidden="true" />;
    case "disassembly":
      return <Binary size={12} strokeWidth={2} aria-hidden="true" />;
  }
}

function artifactLocationLabel(artifact: DebugArtifactItem, labels: DebugPanelLabels) {
  const label = labels.artifactLocation[artifact.locationStatus ?? "unknown"];
  switch (artifact.locationStatus) {
    case "matched":
      return artifact.locationDetail ? `${label}: ${artifact.locationDetail}` : label;
    case "nearest":
      return artifact.locationDetail ? `${label}: ${artifact.locationDetail}` : label;
    default:
      return label;
  }
}

function VariableRow({
  variable,
  depth,
  variablesByReference,
  expandedVariableReferences,
  labels,
  onToggleVariable,
}: {
  variable: DebugVariable;
  depth: number;
  variablesByReference: Record<number, DebugVariable[]>;
  expandedVariableReferences: Record<number, boolean>;
  labels: DebugPanelLabels;
  onToggleVariable: (variablesReference: number, expanded: boolean) => void;
}) {
  const expandable = variable.variablesReference > 0;
  const expanded = expandable && Boolean(expandedVariableReferences[variable.variablesReference]);
  const children = expandable ? variablesByReference[variable.variablesReference] ?? [] : [];

  return (
    <>
      <div className="debug-panel__variable" style={{ "--debug-variable-depth": depth } as CSSProperties}>
        <button
          type="button"
          disabled={!expandable}
          onClick={() => expandable && onToggleVariable(variable.variablesReference, !expanded)}
          title={expanded ? labels.collapseVariable : labels.expandVariable}
        >
          {expandable ? (
            expanded ? (
              <ChevronDown size={12} strokeWidth={2} aria-hidden="true" />
            ) : (
              <ChevronRight size={12} strokeWidth={2} aria-hidden="true" />
            )
          ) : null}
        </button>
        <span>{variable.name}</span>
        <code>{variable.value}</code>
        {variable.type ? <small>{variable.type}</small> : null}
      </div>
      {expanded
        ? children.map((child) => (
            <VariableRow
              key={`${variable.variablesReference}:${child.name}`}
              variable={child}
              depth={depth + 1}
              variablesByReference={variablesByReference}
              expandedVariableReferences={expandedVariableReferences}
              labels={labels}
              onToggleVariable={onToggleVariable}
            />
          ))
        : null}
    </>
  );
}

function BreakpointIcon({ breakpoint }: { breakpoint: StoredBreakpoint }) {
  if (breakpoint.enabled === false) {
    return <CircleSlash size={12} strokeWidth={2} aria-hidden="true" />;
  }
  if (breakpoint.verified === false) {
    return <Circle size={10} strokeWidth={2} aria-hidden="true" />;
  }
  return <Bug size={12} strokeWidth={2} aria-hidden="true" />;
}

function preflightStatusLabel(status: DebugPreflightItem["status"], labels: DebugPanelLabels) {
  return labels.preflightStatus[status];
}

function debugStateLabel(state: DebugSessionState, labels: DebugPanelLabels) {
  return labels.state[state];
}

function compactPath(path: string) {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts.slice(-2).join("/") || path;
}
