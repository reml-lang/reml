import type { WorkspaceTextSearchResult } from "@/types";
import { ChevronDown, ChevronRight } from "lucide-react";
import { useMemo, useState } from "react";

type SearchPanelProps = {
  query: string;
  replaceText: string;
  caseSensitive: boolean;
  wholeWord: boolean;
  regex: boolean;
  includePattern: string;
  excludePattern: string;
  status: string;
  results: WorkspaceTextSearchResult[];
  onQueryChange: (value: string) => void;
  onReplaceTextChange: (value: string) => void;
  onCaseSensitiveChange: (value: boolean) => void;
  onWholeWordChange: (value: boolean) => void;
  onRegexChange: (value: boolean) => void;
  onIncludePatternChange: (value: string) => void;
  onExcludePatternChange: (value: string) => void;
  onSearch: () => void | Promise<void>;
  onReplaceAll: () => void | Promise<void>;
  onRevealResult: (path: string, line: number, column: number) => void | Promise<void>;
  labels: SearchPanelLabels;
  enabled?: boolean;
  variant?: "bottom" | "sidebar";
  showSidebarHeader?: boolean;
};

export type SearchPanelLabels = {
  title: string;
  queryPlaceholder: string;
  queryAria: string;
  replacePlaceholder: string;
  replaceAria: string;
  caseSensitive: string;
  wholeWord: string;
  regex: string;
  includePlaceholder: string;
  includeAria: string;
  excludePlaceholder: string;
  excludeAria: string;
  search: string;
  replaceAll: string;
  disabledTitle: string;
  disabledDetail: string;
  emptyTitle: string;
  emptyDetail: string;
  matches: (count: number) => string;
  files: (count: number) => string;
};

export function SearchPanel({
  query,
  replaceText,
  caseSensitive,
  wholeWord,
  regex,
  includePattern,
  excludePattern,
  status,
  results,
  onQueryChange,
  onReplaceTextChange,
  onCaseSensitiveChange,
  onWholeWordChange,
  onRegexChange,
  onIncludePatternChange,
  onExcludePatternChange,
  onSearch,
  onReplaceAll,
  onRevealResult,
  labels,
  enabled = true,
  variant = "bottom",
  showSidebarHeader = true,
}: SearchPanelProps) {
  const grouped = useMemo(() => groupResults(results), [results]);
  const [collapsedPaths, setCollapsedPaths] = useState<Set<string>>(() => new Set());
  const isSidebar = variant === "sidebar";
  const content = (
    <div className={`search-panel${isSidebar ? " search-panel--sidebar" : ""}`}>
      {isSidebar && showSidebarHeader ? (
        <div className="search-panel__sidebar-header">
          <h2>{labels.title}</h2>
          <p>{status}</p>
        </div>
      ) : null}
      <form
        className="search-panel__form"
        onSubmit={(event) => {
          event.preventDefault();
          void onSearch();
        }}
      >
        <input
          value={query}
          onChange={(event) => onQueryChange(event.currentTarget.value)}
          placeholder={labels.queryPlaceholder}
          aria-label={labels.queryAria}
          disabled={!enabled}
        />
        <input
          value={replaceText}
          onChange={(event) => onReplaceTextChange(event.currentTarget.value)}
          placeholder={labels.replacePlaceholder}
          aria-label={labels.replaceAria}
          disabled={!enabled}
        />
        <label>
          <input
            type="checkbox"
            checked={caseSensitive}
            onChange={(event) => onCaseSensitiveChange(event.currentTarget.checked)}
            disabled={!enabled}
          />
          {labels.caseSensitive}
        </label>
        <label>
          <input
            type="checkbox"
            checked={wholeWord}
            onChange={(event) => onWholeWordChange(event.currentTarget.checked)}
            disabled={!enabled}
          />
          {labels.wholeWord}
        </label>
        <label>
          <input
            type="checkbox"
            checked={regex}
            onChange={(event) => onRegexChange(event.currentTarget.checked)}
            disabled={!enabled}
          />
          {labels.regex}
        </label>
        <input
          value={includePattern}
          onChange={(event) => onIncludePatternChange(event.currentTarget.value)}
          placeholder={labels.includePlaceholder}
          aria-label={labels.includeAria}
          disabled={!enabled}
        />
        <input
          value={excludePattern}
          onChange={(event) => onExcludePatternChange(event.currentTarget.value)}
          placeholder={labels.excludePlaceholder}
          aria-label={labels.excludeAria}
          disabled={!enabled}
        />
        <button type="submit" disabled={!enabled}>{labels.search}</button>
        <button type="button" onClick={() => void onReplaceAll()} disabled={!enabled || results.length === 0}>
          {labels.replaceAll}
        </button>
      </form>
      {!enabled ? (
        <div className="empty-panel-state search-panel__empty">
          <strong>{labels.disabledTitle}</strong>
          <p>{labels.disabledDetail}</p>
        </div>
      ) : grouped.length > 0 ? (
        <div className="search-panel__results">
          {grouped.map((group) => (
            <section key={group.path} className="search-panel__group">
              <header>
                <button
                  type="button"
                  className="search-panel__group-toggle"
                  onClick={() => {
                    setCollapsedPaths((current) => {
                      const next = new Set(current);
                      if (next.has(group.path)) {
                        next.delete(group.path);
                      } else {
                        next.add(group.path);
                      }
                      return next;
                    });
                  }}
                >
                  {collapsedPaths.has(group.path) ? (
                    <ChevronRight size={14} strokeWidth={2} />
                  ) : (
                    <ChevronDown size={14} strokeWidth={2} />
                  )}
                  <strong>{group.path}</strong>
                </button>
                <span>{group.results.length}</span>
              </header>
              {collapsedPaths.has(group.path)
                ? null
                : group.results.map((result) => (
                    <button
                      key={`${result.path}-${result.line}-${result.column}-${result.preview}`}
                      type="button"
                      className="search-panel__match"
                      onClick={() => void onRevealResult(result.path, result.line, result.column)}
                    >
                      <span>{result.line}:{result.column}</span>
                      <code>{result.preview}</code>
                    </button>
                  ))}
            </section>
          ))}
        </div>
      ) : (
        <div className="empty-panel-state">
          <strong>{labels.emptyTitle}</strong>
          <p>{labels.emptyDetail}</p>
        </div>
      )}
    </div>
  );

  return (
    <div className="bottom-content">
      {!isSidebar ? (
        <div className="bottom-content__header">
          <div className="bottom-content__heading">
            <h2>{labels.title}</h2>
            <p>{status}</p>
          </div>
          <div className="panel-metrics">
            <span className="metric-pill">{labels.matches(results.length)}</span>
            <span className="metric-pill">{labels.files(grouped.length)}</span>
          </div>
        </div>
      ) : null}
      <div className="bottom-content__body">{content}</div>
    </div>
  );
}

function groupResults(results: WorkspaceTextSearchResult[]) {
  const groups = new Map<string, WorkspaceTextSearchResult[]>();
  for (const result of results) {
    groups.set(result.path, [...(groups.get(result.path) ?? []), result]);
  }
  return [...groups.entries()].map(([path, groupResults]) => ({
    path,
    results: groupResults,
  }));
}
