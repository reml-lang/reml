import type {
  LspDefinitionLocation,
  LspDocumentSymbolItem,
  ReferenceListItem,
} from "@/types";

export type DocumentSymbolPaletteItem = {
  name: string;
  path: string;
  line: number;
  column: number;
};

export function toDocumentSymbolPaletteItems(
  path: string,
  symbols: LspDocumentSymbolItem[],
): DocumentSymbolPaletteItem[] {
  return flattenDocumentSymbols(symbols).map((item) => ({
    name: item.name,
    path,
    line: item.selectionRange.start.line + 1,
    column: item.selectionRange.start.character + 1,
  }));
}

export function toReferenceListItems(
  locations: LspDefinitionLocation[],
): ReferenceListItem[] {
  return locations.map((location, index) => {
    const path = fileUriToPath(location.uri);
    return {
      key: `reference-${location.uri}-${location.range.start.line}-${location.range.start.character}-${index}`,
      uri: location.uri,
      path,
      line: location.range.start.line + 1,
      column: location.range.start.character + 1,
      endLine: location.range.end.line + 1,
      endColumn: location.range.end.character + 1,
    };
  });
}

export function flattenDocumentSymbols(symbols: LspDocumentSymbolItem[]) {
  const result: LspDocumentSymbolItem[] = [];
  const visit = (items: LspDocumentSymbolItem[]) => {
    for (const item of items) {
      result.push(item);
      visit(item.children ?? []);
    }
  };
  visit(symbols);
  return result;
}

function fileUriToPath(uri: string) {
  if (uri.startsWith("file://")) {
    return decodeURIComponent(uri.slice("file://".length));
  }
  return uri;
}
