import { REML_LANGUAGE_ID } from "./remlLanguage";

export const PLAINTEXT_LANGUAGE_ID = "plaintext";

type FileLanguageDefinition = {
  extensions: string[];
  languageId: string;
  lspLanguageId?: string;
};

const FILE_LANGUAGE_DEFINITIONS: FileLanguageDefinition[] = [
  {
    extensions: [".reml"],
    languageId: REML_LANGUAGE_ID,
    lspLanguageId: REML_LANGUAGE_ID,
  },
];

export function languageIdForPath(path: string) {
  return languageDefinitionForPath(path)?.languageId ?? PLAINTEXT_LANGUAGE_ID;
}

export function lspLanguageIdForPath(path: string) {
  return languageDefinitionForPath(path)?.lspLanguageId ?? null;
}

export function isRemlCodePath(path: string) {
  return languageIdForPath(path) === REML_LANGUAGE_ID;
}

function languageDefinitionForPath(path: string) {
  const normalized = path.toLowerCase();
  return FILE_LANGUAGE_DEFINITIONS.find((definition) =>
    definition.extensions.some((extension) => normalized.endsWith(extension)),
  );
}
