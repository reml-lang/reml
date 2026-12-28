import type * as Monaco from "monaco-editor";

export const REML_LANGUAGE_ID = "reml";

const declarationKeywords = [
  "fn",
  "let",
  "var",
  "const",
  "type",
  "struct",
  "enum",
  "module",
  "import",
  "pub",
  "impl",
  "trait",
];

const controlKeywords = ["if", "else", "match", "return", "unsafe", "asm"];
const primitiveTypes = ["Bool", "Int", "Float", "String", "Unit", "Never"];
const builtinConstants = ["true", "false"];

let registered = false;

export function ensureRemlLanguage(monaco: typeof Monaco) {
  if (registered) {
    return REML_LANGUAGE_ID;
  }

  monaco.languages.register({ id: REML_LANGUAGE_ID });
  monaco.languages.setMonarchTokensProvider(REML_LANGUAGE_ID, {
    declarationKeywords,
    controlKeywords,
    primitiveTypes,
    builtinConstants,
    tokenizer: {
      root: [
        [/\/\/.*$/, "comment"],
        [/"""/, { token: "string.quote", bracket: "@open", next: "@multilineString" }],
        [/"([^"\\]|\\.)*$/, "string.invalid"],
        [/"/, { token: "string.quote", bracket: "@open", next: "@string" }],
        [/\b\d+(\.\d+)?\b/, "number"],
        [/[{}()[\]]/, "@brackets"],
        [/[<>]/, "@brackets"],
        [/[;,.]/, "delimiter"],
        [/::|->|=>|:=|==|!=|<=|>=|&&|\|\|/, "operator"],
        [/[=:+\-*/%!?|&]/, "operator"],
        [/[A-Z][\w-]*/, { cases: { "@primitiveTypes": "type.builtin", "@default": "type.identifier" } }],
        [/[a-z_][\w-]*(?=\s*\()/, { cases: { "@controlKeywords": "keyword.control", "@default": "function" } }],
        [
          /[a-zA-Z_][\w-]*/,
          {
            cases: {
              "@declarationKeywords": "keyword.declaration",
              "@controlKeywords": "keyword.control",
              "@builtinConstants": "constant.language",
              "@default": "identifier",
            },
          },
        ],
      ],
      multilineString: [
        [/[^"]+/, "string"],
        [/"""/, { token: "string.quote", bracket: "@close", next: "@pop" }],
        [/"/, "string"],
      ],
      string: [
        [/[^\\"]+/, "string"],
        [/\\./, "string.escape"],
        [/"/, { token: "string.quote", bracket: "@close", next: "@pop" }],
      ],
    },
  });

  monaco.languages.setLanguageConfiguration(REML_LANGUAGE_ID, {
    comments: {
      lineComment: "//",
    },
    autoClosingPairs: [
      { open: "{", close: "}" },
      { open: "[", close: "]" },
      { open: "(", close: ")" },
      { open: '"', close: '"' },
    ],
    surroundingPairs: [
      { open: "{", close: "}" },
      { open: "[", close: "]" },
      { open: "(", close: ")" },
      { open: '"', close: '"' },
    ],
  });

  registered = true;
  return REML_LANGUAGE_ID;
}
