export type DebugLocationMatch = {
  lineIndex: number;
  lineIndexes: number[];
  character: number;
  reason: string;
  matchedLine: number;
  exact: boolean;
};

export type DebugCandidate = {
  lineIndex: number;
  character: number;
  sourceLine: number;
  id: string;
};

export const DEBUG_ARTIFACT_PREVIEW_MAX_SCAN_LINES = 200_000;
export const DEBUG_ARTIFACT_PREVIEW_EXACT_TAIL_LINES = 5_000;
export const DEBUG_ARTIFACT_PREVIEW_MAX_EXACT_MATCHES = 2_000;

export function findLlvmDebugLocationLineInContent(
  content: string,
  sourceLine: number,
): DebugLocationMatch | null {
  const lines = content.split(/\r?\n/);
  const locationLines = new Map<string, number>();
  const candidates: DebugCandidate[] = [];
  for (const line of lines) {
    const match = line.match(/^!(\d+)\s*=\s*!DILocation\((.*)\)\s*$/);
    if (!match) {
      continue;
    }
    const lineMatch = match[2].match(/\bline:\s*(\d+)/);
    if (lineMatch) {
      locationLines.set(match[1], Number(lineMatch[1]));
    }
  }
  for (let index = 0; index < lines.length; index += 1) {
    const debugMatches = lines[index].matchAll(/!dbg\s+!(\d+)/g);
    for (const match of debugMatches) {
      const locationLine = locationLines.get(match[1]);
      if (locationLine === undefined) {
        continue;
      }
      candidates.push({
        lineIndex: index,
        character: Math.max(0, match.index ?? 0),
        sourceLine: locationLine,
        id: match[1],
      });
    }
  }
  return debugLocationMatchFromCandidates(candidates, sourceLine, {
    exactReason: (candidate) => `!dbg !${candidate.id} -> source line ${sourceLine}`,
    nearestReason: (candidate) => `nearest !dbg !${candidate.id} -> source line ${candidate.sourceLine}`,
  });
}

export function findAssemblyDebugLocationLineInContent(
  content: string,
  sourceLine: number,
  sourcePath?: string | null,
): DebugLocationMatch | null {
  const lines = content.split(/\r?\n/);
  const sourceName = sourcePath ? basenameFromDebugPath(sourcePath) : null;
  const fileTable = parseAssemblyFileTableFromLines(lines);
  const locCandidates: DebugCandidate[] = [];
  for (let index = 0; index < lines.length; index += 1) {
    const locMatch = lines[index].match(/^\s*\.loc\s+(\d+)\s+(\d+)(?:\s+(\d+))?/);
    if (!locMatch) {
      continue;
    }
    if (sourcePath && !assemblyFileIdMatchesSource(fileTable.get(locMatch[1]), sourcePath)) {
      continue;
    }
    locCandidates.push({
      lineIndex: findNextAssemblyInstructionLine(lines, index + 1) ?? index,
      character: 0,
      sourceLine: Number(locMatch[2]),
      id: locMatch[1],
    });
  }
  const locMatch = debugLocationMatchFromCandidates(locCandidates, sourceLine, {
    exactReason: () => `.loc source line ${sourceLine}`,
    nearestReason: (candidate) => `nearest .loc source line ${candidate.sourceLine}`,
  });
  if (locMatch) {
    return locMatch;
  }
  const commentCandidates: DebugCandidate[] = [];
  for (let index = 0; index < lines.length; index += 1) {
    const commentMatch = lines[index].match(/[#;]\s*(?:.*?[:(])?(\d+)(?::\d+)?\)?\s*$/);
    if (!commentMatch) {
      continue;
    }
    if (sourceName && !lines[index].includes(sourceName) && /[/\\][^/\\]+/.test(lines[index])) {
      continue;
    }
    commentCandidates.push({
      lineIndex: index,
      character: Math.max(0, lines[index].search(/[#;]/)),
      sourceLine: Number(commentMatch[1]),
      id: "comment",
    });
  }
  return debugLocationMatchFromCandidates(commentCandidates, sourceLine, {
    exactReason: () => `source comment line ${sourceLine}`,
    nearestReason: (candidate) => `nearest source comment line ${candidate.sourceLine}`,
  });
}

export function createDebugLocationMatchCollector(
  sourceLine: number,
  labels: {
    exactReason: (candidate: DebugCandidate) => string;
    nearestReason: (candidate: DebugCandidate) => string;
  },
) {
  const exactMatches: DebugCandidate[] = [];
  let nearest: DebugCandidate | null = null;
  let firstExactLineIndex: number | null = null;
  return {
    add(candidate: DebugCandidate) {
      if (candidate.sourceLine === sourceLine) {
        if (exactMatches.length < DEBUG_ARTIFACT_PREVIEW_MAX_EXACT_MATCHES) {
          exactMatches.push(candidate);
        }
        firstExactLineIndex ??= candidate.lineIndex;
        return;
      }
      if (!nearest) {
        nearest = candidate;
        return;
      }
      const nearestDistance = Math.abs(nearest.sourceLine - sourceLine);
      const candidateDistance = Math.abs(candidate.sourceLine - sourceLine);
      if (candidateDistance < nearestDistance) {
        nearest = candidate;
      }
    },
    shouldContinue(lineIndex: number) {
      return firstExactLineIndex === null || lineIndex <= firstExactLineIndex + DEBUG_ARTIFACT_PREVIEW_EXACT_TAIL_LINES;
    },
    toMatch(): DebugLocationMatch | null {
      if (exactMatches.length > 0) {
        const primary = exactMatches[0];
        return {
          lineIndex: primary.lineIndex,
          lineIndexes: uniqueSortedLineIndexes(exactMatches),
          character: primary.character,
          reason: labels.exactReason(primary),
          matchedLine: sourceLine,
          exact: true,
        };
      }
      if (!nearest) {
        return null;
      }
      return {
        lineIndex: nearest.lineIndex,
        lineIndexes: [nearest.lineIndex],
        character: nearest.character,
        reason: labels.nearestReason(nearest),
        matchedLine: nearest.sourceLine,
        exact: false,
      };
    },
  };
}

function debugLocationMatchFromCandidates<T extends {
  lineIndex: number;
  character: number;
  sourceLine: number;
}>(
  candidates: T[],
  sourceLine: number,
  labels: {
    exactReason: (candidate: T) => string;
    nearestReason: (candidate: T) => string;
  },
): DebugLocationMatch | null {
  const exactMatches = candidates.filter((candidate) => candidate.sourceLine === sourceLine);
  if (exactMatches.length > 0) {
    const primary = exactMatches[0];
    return {
      lineIndex: primary.lineIndex,
      lineIndexes: uniqueSortedLineIndexes(exactMatches),
      character: primary.character,
      reason: labels.exactReason(primary),
      matchedLine: sourceLine,
      exact: true,
    };
  }
  const nearest = nearestLineCandidate(candidates, sourceLine);
  if (!nearest) {
    return null;
  }
  const nearestMatches = candidates.filter((candidate) => candidate.sourceLine === nearest.sourceLine);
  return {
    lineIndex: nearest.lineIndex,
    lineIndexes: uniqueSortedLineIndexes(nearestMatches),
    character: nearest.character,
    reason: labels.nearestReason(nearest),
    matchedLine: nearest.sourceLine,
    exact: false,
  };
}

export function uniqueSortedLineIndexes(candidates: Array<{ lineIndex: number }>) {
  return Array.from(new Set(candidates.map((candidate) => candidate.lineIndex))).sort((left, right) => left - right);
}

export function readAssemblyFileTableLine(line: string, table: Map<string, string>) {
  const match = line.match(/^\s*\.file\b(.*)$/);
  if (!match) {
    return;
  }
  const parsed = parseAssemblyFileDirective(match[1]);
  if (!parsed) {
    return;
  }
  if (parsed.fileId) {
    table.set(parsed.fileId, parsed.path);
    return;
  }
  if (!table.has("1")) {
    table.set("1", parsed.path);
  }
}

export function isAssemblyInstructionLine(line: string) {
  const trimmed = line.trim();
  return Boolean(
    trimmed &&
    !trimmed.startsWith(".") &&
    !trimmed.endsWith(":") &&
    !trimmed.startsWith("#") &&
    !trimmed.startsWith(";"),
  );
}

export function assemblyFileIdMatchesSource(assemblyFilePath: string | undefined, sourcePath: string) {
  if (!assemblyFilePath) {
    return false;
  }
  const normalizedAssemblyPath = normalizeDebugArtifactPath(assemblyFilePath);
  const normalizedSourcePath = normalizeDebugArtifactPath(sourcePath);
  if (normalizedAssemblyPath === normalizedSourcePath) {
    return true;
  }
  if (normalizedAssemblyPath.includes("/")) {
    return normalizedSourcePath.endsWith(`/${normalizedAssemblyPath}`);
  }
  return basenameFromDebugPath(normalizedSourcePath) === normalizedAssemblyPath;
}

export function normalizeDebugArtifactPath(path: string) {
  return path.replace(/\\/g, "/").replace(/^\/private\/var\//, "/var/");
}

export function basenameFromDebugPath(path: string) {
  const normalized = normalizeDebugArtifactPath(path);
  const slashIndex = normalized.lastIndexOf("/");
  return slashIndex >= 0 ? normalized.slice(slashIndex + 1) : normalized;
}

function parseAssemblyFileTableFromLines(lines: string[]) {
  const table = new Map<string, string>();
  for (const line of lines) {
    readAssemblyFileTableLine(line, table);
  }
  return table;
}

function parseAssemblyFileDirective(argumentText: string) {
  const tokens = tokenizeAssemblyDirectiveArguments(argumentText);
  if (tokens.length === 0) {
    return null;
  }
  const firstToken = tokens[0];
  const hasExplicitFileId = /^\d+$/.test(firstToken);
  const fileId = hasExplicitFileId ? firstToken : null;
  const pathTokens = tokens.slice(hasExplicitFileId ? 1 : 0);
  if (pathTokens.length === 0) {
    return null;
  }
  const directory = pathTokens[0];
  const secondToken = pathTokens[1];
  const path = secondToken && !isAssemblyFileMetadataKey(secondToken)
    ? joinAssemblyDirectoryAndFile(directory, secondToken)
    : directory;
  return path ? { fileId, path } : null;
}

function tokenizeAssemblyDirectiveArguments(argumentText: string) {
  const tokens: string[] = [];
  let index = 0;
  while (index < argumentText.length) {
    while (index < argumentText.length && /\s|,/.test(argumentText[index])) {
      index += 1;
    }
    if (index >= argumentText.length) {
      break;
    }
    if (argumentText[index] === '"') {
      const result = readQuotedAssemblyToken(argumentText, index + 1);
      tokens.push(result.value);
      index = result.nextIndex;
      continue;
    }
    const start = index;
    while (index < argumentText.length && !/\s|,/.test(argumentText[index])) {
      index += 1;
    }
    tokens.push(argumentText.slice(start, index));
  }
  return tokens;
}

function readQuotedAssemblyToken(text: string, startIndex: number) {
  let value = "";
  let index = startIndex;
  while (index < text.length) {
    const character = text[index];
    if (character === "\\") {
      const next = text[index + 1];
      if (next !== undefined) {
        value += next;
        index += 2;
        continue;
      }
    }
    if (character === '"') {
      return { value, nextIndex: index + 1 };
    }
    value += character;
    index += 1;
  }
  return { value, nextIndex: index };
}

function isAssemblyFileMetadataKey(token: string) {
  return ["md5", "source", "checksum", "timestamp", "size"].includes(token.toLowerCase());
}

function joinAssemblyDirectoryAndFile(directory: string, file: string) {
  if (!directory || directory === ".") {
    return file;
  }
  if (!file) {
    return directory;
  }
  if (/^(?:[a-zA-Z]:)?[\\/]/.test(file)) {
    return file;
  }
  return `${directory.replace(/[\\/]$/, "")}/${file}`;
}

function nearestLineCandidate<T extends { sourceLine: number }>(candidates: T[], sourceLine: number) {
  return candidates.reduce<T | null>((nearest, candidate) => {
    if (!nearest) {
      return candidate;
    }
    const nearestDistance = Math.abs(nearest.sourceLine - sourceLine);
    const candidateDistance = Math.abs(candidate.sourceLine - sourceLine);
    return candidateDistance < nearestDistance ? candidate : nearest;
  }, null);
}

function findNextAssemblyInstructionLine(lines: string[], startIndex: number) {
  for (let index = startIndex; index < lines.length; index += 1) {
    if (isAssemblyInstructionLine(lines[index])) {
      return index;
    }
  }
  return null;
}
