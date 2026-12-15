import {
  findOrganizableUseBlock,
  hasImportBinding,
  hasImportLine,
  importBindingConflicts,
  importBindingOccurrences,
  importInsertLine,
  importLineForSymbol,
  nextImportAlias,
  organizeImportLines,
  renameImportBindingInLine,
} from "../src/shared/codeActionModel.mjs";
import {
  CODE_ACTION_COMMAND_DRY_RUN_PROTOCOL,
  commandActionWorkspacePolicy,
  commandDryRunPreviewWorkspaceEdits,
  validateCommandDryRunResponse,
} from "../src/shared/codeActionCommandProtocol.mjs";

const importSymbols = [
  {
    name: "Text",
    namespace: "import",
    qualifiedName: "std.text",
  },
  {
    name: "Map",
    namespace: "import",
    qualifiedName: "std.collections.map",
  },
  {
    name: "Text",
    namespace: "value",
    qualifiedName: "local.Text",
  },
];

const source = [
  "module smoke.actions",
  "",
  "use zeta.tools as Zeta",
  "use alpha.core",
  "use alpha.core",
  "",
  "fn run() -> Int {",
  "  Text.length(\"a\")",
  "}",
].join("\n");

const addImport = addMissingImportActions(source, "Text", importSymbols);
assert(addImport.length === 1, "expected one add missing import action");
assert(
  addImport[0].title === "Add import: use std.text as Text",
  `unexpected add import title: ${addImport[0].title}`,
);
assert(addImport[0].edit.line === 6, `unexpected insert line: ${addImport[0].edit.line}`);

const duplicate = addMissingImportActions(`${source}\nuse std.text as Text\n`, "Text", importSymbols);
assert(duplicate.length === 0, "existing import should suppress add missing import action");

const aliasConflict = addMissingImportActions("module smoke.actions\nuse other.text as Text\nfn run() { Text }\n", "Text", importSymbols);
assert(aliasConflict.length === 1, "conflicting import alias should return one disabled action");
assert(aliasConflict[0].disabled, "conflicting import alias action should be disabled");
assert(
  aliasConflict[0].title === "Import alias conflict: Text is already imported",
  `unexpected alias conflict title: ${aliasConflict[0].title}`,
);

const aliasConflictFixes = importAliasConflictFixActions(
  [
    "module smoke.actions",
    "use std.text as Text",
    "use other.text as Text",
    "fn run() { Text }",
    "",
  ].join("\n"),
  "Text",
  2,
);
assert(aliasConflictFixes.length === 2, "expected remove and rename alias conflict fixes");
assert(
  aliasConflictFixes[0].title === "Remove conflicting import: use other.text as Text",
  `unexpected remove conflict title: ${aliasConflictFixes[0].title}`,
);
assert(aliasConflictFixes[0].edit.newText === "", "remove conflict should delete import line");
assert(
  aliasConflictFixes[1].title === "Rename import alias to Text2",
  `unexpected rename conflict title: ${aliasConflictFixes[1].title}`,
);
assert(
  aliasConflictFixes[1].edit.newText === "use other.text as Text2",
  `unexpected renamed import: ${aliasConflictFixes[1].edit.newText}`,
);

const commandDryRun = {
  protocol: CODE_ACTION_COMMAND_DRY_RUN_PROTOCOL,
  command: "reml.organizeImports",
  affectedFiles: ["/workspace/main.reml"],
  previewEdits: [
    {
      changes: {
        "file:///workspace/main.reml": [
          {
            range: {
              start: { line: 2, character: 0 },
              end: { line: 4, character: 0 },
            },
            newText: "use alpha.core\nuse zeta.tools as Zeta\n",
          },
        ],
      },
    },
  ],
  sideEffectClass: "workspace-edit",
  rollbackable: true,
  applyRequiresConfirmation: false,
};
assert(validateCommandDryRunResponse(commandDryRun).ok, "valid command dry-run response should pass");
assert(
  commandActionWorkspacePolicy({ command: { command: "reml.organizeImports" }, dryRun: commandDryRun }).workspaceWide === "allow",
  "previewable command action should be allowed for workspace preview",
);
const commandPreviewEdits = commandDryRunPreviewWorkspaceEdits(commandDryRun, normalizeWorkspaceEdit);
assert(commandPreviewEdits.length === 1, "command dry-run preview should normalize one workspace edit");
assert(commandPreviewEdits[0].path === "/workspace/main.reml", `unexpected preview path: ${commandPreviewEdits[0].path}`);
assert(commandPreviewEdits[0].edits.length === 1, "command dry-run preview should include one text edit");
assert(
  commandActionWorkspacePolicy({ command: { command: "reml.restartServer" } }).workspaceWide === "skip",
  "command action without dry-run should be skipped for workspace preview",
);
assert(
  commandActionWorkspacePolicy({
    command: { command: "reml.fetchImports" },
    dryRun: { ...commandDryRun, command: "reml.fetchImports", sideEffectClass: "network" },
  }).workspaceWide === "skip",
  "network side-effect command should be skipped for workspace preview",
);

const organize = organizeImportsAction(source);
assert(organize, "expected organize imports action");
assert(
  organize.edit.newText === "use alpha.core\nuse zeta.tools as Zeta\n",
  `unexpected organized import block: ${JSON.stringify(organize.edit.newText)}`,
);

console.log("code-action-smoke ok addMissingImport=1 organizeImports=1");

function addMissingImportActions(content, word, symbols) {
  const insertLine = importInsertLine(content);
  const seen = new Set();
  return symbols
    .filter((symbol) => symbol.namespace === "import" && symbol.name === word)
    .map(importLineForSymbol)
    .filter(Boolean)
    .flatMap((line) => {
      if (seen.has(line) || hasImportLine(content, line)) {
        return [];
      }
      seen.add(line);
      const conflicts = importBindingConflicts(content, word, line);
      if (conflicts.length > 0) {
        return [{
          title: `Import alias conflict: ${word} is already imported`,
          disabled: true,
        }];
      }
      if (hasImportBinding(content, word)) {
        return [];
      }
      return [line];
    })
    .slice(0, 5)
    .map((item) => {
      if (typeof item !== "string") {
        return item;
      }
      return {
        title: `Add import: ${item}`,
        edit: { line: insertLine, newText: `${item}\n` },
      };
    });
}

function organizeImportsAction(content) {
  const block = findOrganizableUseBlock(content);
  if (!block) {
    return null;
  }
  const uniqueSorted = organizeImportLines(block.lines);
  if (uniqueSorted.join("\n") === block.lines.join("\n")) {
    return null;
  }
  return {
    title: "Organize imports",
    edit: {
      line: block.start,
      newText: `${uniqueSorted.join("\n")}${block.trailingNewline}`,
    },
  };
}

function importAliasConflictFixActions(content, word, lineIndex) {
  const occurrences = importBindingOccurrences(content, word);
  if (occurrences.length < 2) {
    return [];
  }
  const current = occurrences.find((occurrence) => occurrence.index === lineIndex);
  if (!current) {
    return [];
  }
  const duplicate = current.index === occurrences[0].index ? occurrences[1] : current;
  const actions = [];
  if (duplicate) {
    actions.push({
      title: `Remove conflicting import: ${duplicate.line.trim()}`,
      edit: { line: duplicate.index, newText: "" },
    });
  }
  const nextAlias = nextImportAlias(content, word);
  const renamedLine = renameImportBindingInLine(current.line, word, nextAlias);
  if (renamedLine && renamedLine !== current.line) {
    actions.push({
      title: `Rename import alias to ${nextAlias}`,
      edit: { line: current.index, newText: renamedLine },
    });
  }
  return actions;
}

function assert(condition, message) {
  if (!condition) {
    throw new Error(message);
  }
}

function normalizeWorkspaceEdit(edit) {
  if (!edit || typeof edit !== "object" || !edit.changes || typeof edit.changes !== "object") {
    return [];
  }
  return Object.entries(edit.changes)
    .filter(([, edits]) => Array.isArray(edits))
    .map(([uri, edits]) => ({
      uri,
      path: uri.startsWith("file://") ? uri.slice("file://".length) : uri,
      edits,
    }));
}
