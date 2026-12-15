import { BookOpen, PencilLine, Search } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import type {
  ProjectIndexStatus,
  ProjectIndexedLocation,
  ProjectIndexedSymbol,
  ProblemEntry,
} from "@/types";

type ProjectInspectorPanelProps = {
  rootPath: string | null;
  status: ProjectIndexStatus;
  telemetry: {
    fullBuildCount: number;
    updateCount: number;
    removeCount: number;
    fallbackCount: number;
    lastOperation: string;
    lastPath: string | null;
    lastDurationMs: number;
  };
  projectProblems: ProblemEntry[];
  labels: ProjectInspectorLabels;
  disabled?: boolean;
  showHeader?: boolean;
  onSearchSymbols: (query: string, maxResults: number) => Promise<ProjectIndexedSymbol[]>;
  onSearchReferences: (
    symbol: ProjectIndexedSymbol,
    maxResults: number,
  ) => Promise<ProjectIndexedLocation[]>;
  onRevealSymbol: (symbol: ProjectIndexedSymbol) => void | Promise<void>;
  onRevealReference: (location: ProjectIndexedLocation) => void | Promise<void>;
  onRevealProblem: (problem: ProblemEntry) => void | Promise<void>;
  onQuickFixProblem: (problem: ProblemEntry) => void | Promise<void>;
  onOpenDocs: (symbol: ProjectIndexedSymbol) => void | Promise<void>;
  onRenameSymbol: (symbol: ProjectIndexedSymbol) => void | Promise<void>;
};

export type ProjectInspectorLabels = {
  title: string;
  searchPlaceholder: string;
  searchLabel: string;
  noWorkspace: string;
  disabledTitle: string;
  disabledDetail: string;
  noSymbols: string;
  loading: string;
  failed: (message: string) => string;
  status: string;
  files: (count: number) => string;
  symbols: (count: number) => string;
  dependencies: (count: number) => string;
  duration: (durationMs: number) => string;
  truncated: string;
  telemetry: string;
  lastOperation: string;
  builtAt: string;
  neverBuilt: string;
  stale: string;
  stateEmpty: string;
  stateDisabled: string;
  stateBuilding: string;
  stateReady: string;
  stateFailed: (message: string) => string;
  location: string;
  detailTitle: string;
  qualifiedName: string;
  namespace: string;
  kind: string;
  container: string;
  referencesTitle: string;
  references: (count: number) => string;
  noSelection: string;
  noReferences: string;
  actions: string;
  openDocs: string;
  rename: string;
  projectIssuesTitle: string;
  projectIssues: (count: number) => string;
  quickFix: string;
};

export function ProjectInspectorPanel({
  rootPath,
  status,
  telemetry,
  projectProblems,
  labels,
  disabled = false,
  showHeader = true,
  onSearchSymbols,
  onSearchReferences,
  onRevealSymbol,
  onRevealReference,
  onRevealProblem,
  onQuickFixProblem,
  onOpenDocs,
  onRenameSymbol,
}: ProjectInspectorPanelProps) {
  const [query, setQuery] = useState("");
  const [symbols, setSymbols] = useState<ProjectIndexedSymbol[]>([]);
  const [selectedSymbol, setSelectedSymbol] = useState<ProjectIndexedSymbol | null>(null);
  const [references, setReferences] = useState<ProjectIndexedLocation[]>([]);
  const [searchState, setSearchState] = useState<"idle" | "loading" | "failed">("idle");
  const [referencesState, setReferencesState] = useState<"idle" | "loading" | "failed">("idle");
  const [errorMessage, setErrorMessage] = useState("");
  const [referencesErrorMessage, setReferencesErrorMessage] = useState("");
  const normalizedQuery = query.trim();
  const statusLabel = formatStatusLabel(status, labels);
  const builtAtLabel = status.builtAtUnixMs ? formatTime(status.builtAtUnixMs) : labels.neverBuilt;
  const isStale = Boolean(rootPath && status.rootPath && status.rootPath !== rootPath);
  const statusSummary = useMemo(
    () => [
      labels.files(status.remlFileCount),
      labels.symbols(status.symbolCount),
      labels.dependencies(status.dependencyCount),
      labels.duration(status.durationMs),
    ].join(" / "),
    [labels, status.dependencyCount, status.durationMs, status.remlFileCount, status.symbolCount],
  );

  useEffect(() => {
    if (disabled || !rootPath) {
      setSymbols([]);
      setSearchState("idle");
      return;
    }
    const timerId = window.setTimeout(() => {
      setSearchState("loading");
      void onSearchSymbols(normalizedQuery, 80)
        .then((nextSymbols) => {
          setSymbols(nextSymbols);
          setSelectedSymbol((current) => retainSelectedSymbol(current, nextSymbols));
          setSearchState("idle");
          setErrorMessage("");
        })
        .catch((error) => {
          setSymbols([]);
          setSearchState("failed");
          setErrorMessage(String(error));
        });
    }, 180);
    return () => window.clearTimeout(timerId);
  }, [disabled, normalizedQuery, onSearchSymbols, rootPath]);

  useEffect(() => {
    if (disabled || !rootPath || !selectedSymbol) {
      setReferences([]);
      setReferencesState("idle");
      return;
    }
    setReferencesState("loading");
    void onSearchReferences(selectedSymbol, 200)
      .then((nextReferences) => {
        setReferences(nextReferences);
        setReferencesState("idle");
        setReferencesErrorMessage("");
      })
      .catch((error) => {
        setReferences([]);
        setReferencesState("failed");
        setReferencesErrorMessage(String(error));
      });
  }, [disabled, onSearchReferences, rootPath, selectedSymbol]);

  const selectSymbol = (symbol: ProjectIndexedSymbol) => {
    setSelectedSymbol(symbol);
    void onRevealSymbol(symbol);
  };

  return (
    <div className="project-inspector">
      <section className="project-inspector__section">
        {showHeader ? (
          <div className="project-inspector__header">
            <h2>{labels.title}</h2>
            <span>{statusLabel}</span>
          </div>
        ) : null}
        <div className="project-inspector__metrics">
          <span>{statusSummary}</span>
          {status.truncated ? <span className="project-inspector__warning">{labels.truncated}</span> : null}
          {isStale ? <span className="project-inspector__warning">{labels.stale}</span> : null}
        </div>
        <div className="project-inspector__telemetry">
          <strong>{labels.telemetry}</strong>
          <span>
            {labels.builtAt}: {builtAtLabel}
          </span>
          <span>
            {labels.lastOperation}: {telemetry.lastOperation}
            {telemetry.lastPath ? ` / ${basename(telemetry.lastPath)}` : ""} / {telemetry.lastDurationMs}ms
          </span>
        </div>
        {projectProblems.length > 0 ? (
          <div className="project-inspector__issues">
            <div className="project-inspector__section-heading">
              <h3>{labels.projectIssuesTitle}</h3>
              <span>{labels.projectIssues(projectProblems.length)}</span>
            </div>
            <ul className="project-inspector__issues-list">
              {projectProblems.slice(0, 8).map((problem) => (
                <li key={problem.key}>
                  <button type="button" onClick={() => void onRevealProblem(problem)}>
                    <span>{problem.message}</span>
                    <small>
                      {basename(problem.path)}:{problem.range.start.line + 1}:{problem.range.start.character + 1}
                    </small>
                  </button>
                  {canQuickFixProjectIssue(problem) ? (
                    <button
                      type="button"
                      className="project-inspector__issue-action"
                      onClick={() => void onQuickFixProblem(problem)}
                    >
                      {labels.quickFix}
                    </button>
                  ) : null}
                </li>
              ))}
            </ul>
          </div>
        ) : null}
      </section>
      <section className="project-inspector__section project-inspector__section--symbols">
        <label className="project-inspector__search">
          <span className="sr-only">{labels.searchLabel}</span>
          <Search size={14} strokeWidth={2} aria-hidden="true" />
          <input
            type="search"
            value={query}
            placeholder={labels.searchPlaceholder}
            disabled={disabled || !rootPath}
            onChange={(event) => setQuery(event.currentTarget.value)}
          />
        </label>
        {disabled ? (
          <div className="project-inspector__empty">
            <strong>{labels.disabledTitle}</strong>
            <p>{labels.disabledDetail}</p>
          </div>
        ) : !rootPath ? (
          <div className="project-inspector__empty">{labels.noWorkspace}</div>
        ) : searchState === "loading" ? (
          <div className="project-inspector__empty">{labels.loading}</div>
        ) : searchState === "failed" ? (
          <div className="project-inspector__empty">{labels.failed(errorMessage)}</div>
        ) : symbols.length > 0 ? (
          <ul className="project-inspector__symbols">
            {symbols.map((symbol, index) => (
              <li key={`${symbol.qualifiedName}-${symbol.path}-${symbol.line}-${symbol.column}-${index}`}>
                <button
                  type="button"
                  className={sameSymbol(selectedSymbol, symbol) ? "project-inspector__symbol--active" : ""}
                  onClick={() => selectSymbol(symbol)}
                >
                  <span className="project-inspector__symbol-headline">
                    <strong>{symbol.name}</strong>
                    <small>{symbol.namespace || symbol.kind}</small>
                  </span>
                  <span className="project-inspector__symbol-detail">
                    {symbol.qualifiedName || symbol.name}
                  </span>
                  <span className="project-inspector__symbol-location">
                    {labels.location}: {basename(symbol.path)}:{symbol.line}:{symbol.column}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        ) : (
          <div className="project-inspector__empty">{labels.noSymbols}</div>
        )}
      </section>
      <section className="project-inspector__section project-inspector__section--detail">
        {selectedSymbol ? (
          <>
            <div className="project-inspector__detail">
              <div className="project-inspector__section-heading">
                <h3>{labels.detailTitle}</h3>
              </div>
              <InfoLine label={labels.qualifiedName} value={selectedSymbol.qualifiedName || selectedSymbol.name} />
              <InfoLine label={labels.namespace} value={selectedSymbol.namespace || "-"} />
              <InfoLine label={labels.kind} value={selectedSymbol.kind || "-"} />
              <InfoLine label={labels.container} value={selectedSymbol.containerName ?? "-"} />
              <InfoLine
                label={labels.location}
                value={`${basename(selectedSymbol.path)}:${selectedSymbol.line}:${selectedSymbol.column}`}
              />
              <div className="project-inspector__actions" aria-label={labels.actions}>
                <button type="button" onClick={() => void onOpenDocs(selectedSymbol)}>
                  <BookOpen size={13} strokeWidth={2} aria-hidden="true" />
                  <span>{labels.openDocs}</span>
                </button>
                <button type="button" onClick={() => void onRenameSymbol(selectedSymbol)}>
                  <PencilLine size={13} strokeWidth={2} aria-hidden="true" />
                  <span>{labels.rename}</span>
                </button>
              </div>
            </div>
            <div className="project-inspector__references">
              <div className="project-inspector__section-heading">
                <h3>{labels.referencesTitle}</h3>
                <span>{labels.references(references.length)}</span>
              </div>
              {referencesState === "loading" ? (
                <div className="project-inspector__empty">{labels.loading}</div>
              ) : referencesState === "failed" ? (
                <div className="project-inspector__empty">{labels.failed(referencesErrorMessage)}</div>
              ) : references.length > 0 ? (
                <ul className="project-inspector__references-list">
                  {references.map((location, index) => (
                    <li key={`${location.uri}-${location.range.start.line}-${location.range.start.character}-${index}`}>
                      <button type="button" onClick={() => void onRevealReference(location)}>
                        <span>{basename(location.path)}</span>
                        <small>
                          {location.range.start.line + 1}:{location.range.start.character + 1}
                        </small>
                      </button>
                    </li>
                  ))}
                </ul>
              ) : (
                <div className="project-inspector__empty">{labels.noReferences}</div>
              )}
            </div>
          </>
        ) : (
          <div className="project-inspector__empty">{labels.noSelection}</div>
        )}
      </section>
    </div>
  );
}

function InfoLine({ label, value }: { label: string; value: string }) {
  return (
    <div className="project-inspector__info-line">
      <span>{label}</span>
      <code title={value}>{value}</code>
    </div>
  );
}

function retainSelectedSymbol(
  current: ProjectIndexedSymbol | null,
  symbols: ProjectIndexedSymbol[],
) {
  if (!current) {
    return symbols[0] ?? null;
  }
  return symbols.find((symbol) => sameSymbol(symbol, current)) ?? symbols[0] ?? null;
}

function sameSymbol(left: ProjectIndexedSymbol | null, right: ProjectIndexedSymbol | null) {
  return Boolean(
    left &&
    right &&
    left.qualifiedName === right.qualifiedName &&
    left.path === right.path &&
    left.line === right.line &&
    left.column === right.column,
  );
}

function canQuickFixProjectIssue(problem: ProblemEntry) {
  return problem.source === "lsp" || problem.kind === "import.alias_conflict";
}

function basename(path: string) {
  const normalized = path.replace(/\\/g, "/").replace(/\/+$/, "");
  const parts = normalized.split("/");
  return parts[parts.length - 1] || normalized;
}

function formatStatusLabel(status: ProjectIndexStatus, labels: ProjectInspectorLabels) {
  if (status.state === "empty") {
    return labels.stateEmpty;
  }
  if (status.state === "disabled") {
    return labels.stateDisabled;
  }
  if (status.state === "building") {
    return labels.stateBuilding;
  }
  if (status.state === "ready") {
    return labels.stateReady;
  }
  if (status.state.startsWith("failed:")) {
    return labels.stateFailed(status.state.slice("failed:".length).trim());
  }
  return status.state;
}

function formatTime(unixMs: number) {
  return new Date(unixMs).toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}
