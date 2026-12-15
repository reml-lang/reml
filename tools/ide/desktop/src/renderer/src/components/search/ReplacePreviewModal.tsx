import type { WorkspaceTextSearchResult } from "@/types";

type ReplacePreviewModalProps = {
  open: boolean;
  query: string;
  replaceText: string;
  results: WorkspaceTextSearchResult[];
  onCancel: () => void;
  onConfirm: () => void | Promise<void>;
};

export function ReplacePreviewModal({
  open,
  query,
  replaceText,
  results,
  onCancel,
  onConfirm,
}: ReplacePreviewModalProps) {
  if (!open) {
    return null;
  }

  const grouped = groupResults(results);

  return (
    <div className="settings-modal-overlay" role="presentation">
      <section className="replace-preview-modal" role="dialog" aria-modal="true">
        <header>
          <div>
            <h2>Replace Preview</h2>
            <p>
              {results.length} matches: <code>{query}</code> {"->"} <code>{replaceText}</code>
            </p>
          </div>
        </header>
        <div className="replace-preview-modal__body">
          {grouped.map((group) => (
            <section key={group.path}>
              <header>
                <strong>{group.path}</strong>
                <span>{group.results.length}</span>
              </header>
              {group.results.slice(0, 8).map((result) => (
                <pre key={`${result.path}-${result.line}-${result.column}-${result.preview}`}>
                  {result.line}:{result.column}  {result.preview}
                </pre>
              ))}
            </section>
          ))}
        </div>
        <footer>
          <button type="button" onClick={onCancel}>
            Cancel
          </button>
          <button type="button" className="button-danger" onClick={() => void onConfirm()}>
            Replace All
          </button>
        </footer>
      </section>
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
