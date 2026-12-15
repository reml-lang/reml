export type NormalizedTextEdit = {
  range: {
    start: { line: number; character: number };
    end: { line: number; character: number };
  };
  newText: string;
};

export type NormalizedWorkspaceEdit = {
  uri: string;
  path: string;
  edits: NormalizedTextEdit[];
};

export function normalizeWorkspaceEdit(edit: unknown): NormalizedWorkspaceEdit[] {
  if (!edit || typeof edit !== "object") {
    return [];
  }

  const result = new Map<string, NormalizedWorkspaceEdit>();
  const append = (uri: unknown, edits: unknown) => {
    if (typeof uri !== "string" || !Array.isArray(edits)) {
      return;
    }
    const normalizedEdits = edits.filter(isNormalizedTextEdit);
    if (normalizedEdits.length === 0) {
      return;
    }
    const current = result.get(uri) ?? {
      uri,
      path: fileUriToPath(uri),
      edits: [],
    };
    current.edits.push(...normalizedEdits);
    result.set(uri, current);
  };

  const workspaceEdit = edit as {
    changes?: Record<string, unknown>;
    documentChanges?: unknown[];
  };

  if (workspaceEdit.changes && typeof workspaceEdit.changes === "object") {
    for (const [uri, edits] of Object.entries(workspaceEdit.changes)) {
      append(uri, edits);
    }
  }

  if (Array.isArray(workspaceEdit.documentChanges)) {
    for (const change of workspaceEdit.documentChanges) {
      if (!change || typeof change !== "object") {
        continue;
      }
      const candidate = change as {
        textDocument?: { uri?: unknown };
        edits?: unknown;
      };
      append(candidate.textDocument?.uri, candidate.edits);
    }
  }

  return [...result.values()];
}

export function applyTextEdits(content: string, edits: NormalizedTextEdit[]) {
  const indexedEdits = edits
    .map((edit) => ({
      edit,
      startOffset: offsetAt(content, edit.range.start.line, edit.range.start.character),
      endOffset: offsetAt(content, edit.range.end.line, edit.range.end.character),
    }))
    .sort((a, b) => b.startOffset - a.startOffset || b.endOffset - a.endOffset);

  let nextContent = content;
  for (const item of indexedEdits) {
    nextContent =
      nextContent.slice(0, item.startOffset) +
      item.edit.newText +
      nextContent.slice(item.endOffset);
  }
  return nextContent;
}

function isNormalizedTextEdit(value: unknown): value is NormalizedTextEdit {
  if (!value || typeof value !== "object") {
    return false;
  }
  const edit = value as {
    range?: {
      start?: { line?: unknown; character?: unknown };
      end?: { line?: unknown; character?: unknown };
    };
    newText?: unknown;
  };
  return (
    typeof edit.newText === "string" &&
    typeof edit.range?.start?.line === "number" &&
    typeof edit.range.start.character === "number" &&
    typeof edit.range?.end?.line === "number" &&
    typeof edit.range.end.character === "number"
  );
}

function offsetAt(content: string, line: number, character: number) {
  let offset = 0;
  let currentLine = 0;
  while (currentLine < line && offset < content.length) {
    const nextLine = content.indexOf("\n", offset);
    if (nextLine === -1) {
      return content.length;
    }
    offset = nextLine + 1;
    currentLine += 1;
  }
  return Math.min(offset + character, content.length);
}

function fileUriToPath(uri: string) {
  if (uri.startsWith("file://")) {
    return decodeURIComponent(uri.slice("file://".length));
  }
  return uri;
}
