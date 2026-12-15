import type { RefObject } from "react";

export type CommandPaletteItem = {
  id: string;
  label: string;
  group: string;
  keywords: string[];
  hint: string;
  description: string;
  action: () => void | Promise<void>;
};

type CommandPaletteProps = {
  open: boolean;
  query: string;
  modeLabel: string;
  placeholder: string;
  selection: number;
  items: CommandPaletteItem[];
  labels: CommandPaletteLabels;
  onClose: () => void;
  onQueryChange: (value: string) => void;
  onSelectionChange: (index: number) => void;
  inputRef: RefObject<HTMLInputElement>;
};

export type CommandPaletteLabels = {
  title: string;
  mode: {
    commands: string;
    documentSymbols: string;
    workspaceSymbols: string;
    line: string;
    help: string;
    files: string;
  };
  placeholder: {
    commands: string;
    documentSymbols: string;
    workspaceSymbols: string;
    line: string;
    help: string;
    files: string;
  };
  count: (count: number) => string;
  shortcutHelp: string;
  emptyTitle: string;
  emptyDetail: string;
};

export function CommandPalette({
  open,
  query,
  modeLabel,
  placeholder,
  selection,
  items,
  labels,
  onClose,
  onQueryChange,
  onSelectionChange,
  inputRef,
}: CommandPaletteProps) {
  if (!open) {
    return null;
  }

  const selectedItem = items[selection] ?? null;
  let previousGroup = "";

  return (
    <div className="command-palette-overlay" onClick={onClose}>
      <section
        className="command-palette"
        role="dialog"
        aria-modal="true"
        aria-label={labels.title}
        onClick={(event) => event.stopPropagation()}
      >
        <h2>{labels.title}</h2>
        <input
          ref={inputRef}
          className="command-palette__input"
          value={query}
          onChange={(event) => onQueryChange(event.target.value)}
          placeholder={placeholder}
        />
        <div className="command-palette__meta">
          <span>{modeLabel}</span>
          <span>{labels.count(items.length)}</span>
          <span>{labels.shortcutHelp}</span>
        </div>
        {selectedItem ? (
          <div className="command-preview">
            <strong>{selectedItem.label}</strong>
            <span>{selectedItem.description}</span>
            <small>
              {selectedItem.group} / {selectedItem.hint}
            </small>
          </div>
        ) : null}
        <div className="command-actions">
          {items.length > 0 ? (
            items.map((item, index) => {
              const showGroupHeader = item.group !== previousGroup;
              previousGroup = item.group;
              return (
                <div key={item.id}>
                  {showGroupHeader ? (
                    <div className="command-group-label">{item.group}</div>
                  ) : null}
                  <button
                    type="button"
                    className={`command-action${index === selection ? " command-action--selected" : ""}`}
                    onMouseEnter={() => onSelectionChange(index)}
                    onClick={() => {
                      onClose();
                      void item.action();
                    }}
                  >
                    <span className="command-action__content">
                      <strong>{item.label}</strong>
                      <small>{item.description}</small>
                    </span>
                    <small>{item.hint}</small>
                  </button>
                </div>
              );
            })
          ) : (
            <div className="empty-panel-state">
              <strong>{labels.emptyTitle}</strong>
              <p>{labels.emptyDetail}</p>
            </div>
          )}
        </div>
      </section>
    </div>
  );
}
