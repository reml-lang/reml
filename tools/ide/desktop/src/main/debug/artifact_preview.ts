import { createInterface } from "node:readline";
import { createReadStream } from "node:fs";
import type { DebugArtifactLocationPreview } from "./debug_types";
import {
  assemblyFileIdMatchesSource,
  basenameFromDebugPath,
  createDebugLocationMatchCollector,
  DEBUG_ARTIFACT_PREVIEW_MAX_SCAN_LINES,
  isAssemblyInstructionLine,
  readAssemblyFileTableLine,
  type DebugLocationMatch,
} from "../../shared/debugArtifactLocation";

type ArtifactId = "llvm" | "assembly";

type DebugArtifactPreviewParseResult = {
  match: DebugLocationMatch | null;
  scanLimitReached: boolean;
};

type DebugCandidate = {
  lineIndex: number;
  character: number;
  sourceLine: number;
  id: string;
};

export async function previewDebugArtifactLocation(options: {
  artifactId: ArtifactId;
  path: string;
  frameLine: number;
  sourcePath?: string | null;
}): Promise<DebugArtifactLocationPreview> {
  const result = options.artifactId === "llvm"
    ? await findLlvmDebugLocationLine(options.path, options.frameLine)
    : await findAssemblyDebugLocationLine(options.path, options.frameLine, options.sourcePath);
  return previewFromParseResult(options.path, options.frameLine, result);
}

function previewFromParseResult(
  path: string,
  frameLine: number,
  result: DebugArtifactPreviewParseResult,
): DebugArtifactLocationPreview {
  const limitDetail = result.scanLimitReached ? " (scan limit reached)" : "";
  const match = result.match;
  if (!match) {
    return {
      status: result.scanLimitReached ? "unknown" : "missing",
      detail: `source line ${frameLine}${limitDetail}`,
    };
  }
  return {
    status: match.exact ? "matched" : "nearest",
    detail:
      match.lineIndexes.length > 1
        ? `source line ${match.matchedLine} -> ${match.lineIndexes.length} artifact lines${limitDetail}`
        : `source line ${match.matchedLine} -> artifact line ${match.lineIndex + 1}${limitDetail}`,
    path,
    lineIndex: match.lineIndex,
    lineIndexes: match.lineIndexes,
    exact: match.exact,
  };
}

async function findLlvmDebugLocationLine(
  path: string,
  sourceLine: number,
): Promise<DebugArtifactPreviewParseResult> {
  const locationLines = new Map<string, number>();
  const locationScan = await scanArtifactLines(path, (line) => {
    const match = line.match(/^!(\d+)\s*=\s*!DILocation\((.*)\)\s*$/);
    if (!match) {
      return true;
    }
    const lineMatch = match[2].match(/\bline:\s*(\d+)/);
    if (lineMatch) {
      locationLines.set(match[1], Number(lineMatch[1]));
    }
    return true;
  });
  const collector = createDebugLocationMatchCollector(sourceLine, {
    exactReason: (candidate) => `!dbg !${candidate.id} -> source line ${sourceLine}`,
    nearestReason: (candidate) => `nearest !dbg !${candidate.id} -> source line ${candidate.sourceLine}`,
  });
  const referenceScan = await scanArtifactLines(path, (line, index) => {
    const debugMatches = line.matchAll(/!dbg\s+!(\d+)/g);
    for (const match of debugMatches) {
      const locationLine = locationLines.get(match[1]);
      if (locationLine === undefined) {
        continue;
      }
      collector.add({
        lineIndex: index,
        character: Math.max(0, match.index ?? 0),
        sourceLine: locationLine,
        id: match[1],
      });
    }
    return collector.shouldContinue(index);
  });
  return {
    match: collector.toMatch(),
    scanLimitReached: locationScan.limitReached || referenceScan.limitReached,
  };
}

async function findAssemblyDebugLocationLine(
  path: string,
  sourceLine: number,
  sourcePath?: string | null,
): Promise<DebugArtifactPreviewParseResult> {
  const sourceName = sourcePath ? basenameFromDebugPath(sourcePath) : null;
  const fileTableResult = await parseAssemblyFileTable(path);
  const fileTable = fileTableResult.table;
  const locCollector = createDebugLocationMatchCollector(sourceLine, {
    exactReason: () => `.loc source line ${sourceLine}`,
    nearestReason: (candidate) => `nearest .loc source line ${candidate.sourceLine}`,
  });
  let pendingLoc: DebugCandidate | null = null;
  const locScan = await scanArtifactLines(path, (line, index) => {
    const locMatch = line.match(/^\s*\.loc\s+(\d+)\s+(\d+)(?:\s+(\d+))?/);
    if (locMatch && pendingLoc) {
      locCollector.add(pendingLoc);
      pendingLoc = null;
    }
    if (!locMatch) {
      if (pendingLoc && isAssemblyInstructionLine(line)) {
        locCollector.add({ ...pendingLoc, lineIndex: index });
        pendingLoc = null;
      }
      return locCollector.shouldContinue(index);
    }
    if (sourcePath && !assemblyFileIdMatchesSource(fileTable.get(locMatch[1]), sourcePath)) {
      return locCollector.shouldContinue(index);
    }
    pendingLoc = {
      lineIndex: index,
      character: 0,
      sourceLine: Number(locMatch[2]),
      id: locMatch[1],
    };
    return locCollector.shouldContinue(index);
  });
  if (pendingLoc) {
    locCollector.add(pendingLoc);
  }
  const locMatch = locCollector.toMatch();
  if (locMatch) {
    return {
      match: locMatch,
      scanLimitReached: fileTableResult.limitReached || locScan.limitReached,
    };
  }
  const commentCollector = createDebugLocationMatchCollector(sourceLine, {
    exactReason: () => `source comment line ${sourceLine}`,
    nearestReason: (candidate) => `nearest source comment line ${candidate.sourceLine}`,
  });
  const commentScan = await scanArtifactLines(path, (line, index) => {
    const commentMatch = line.match(/[#;]\s*(?:.*?[:(])?(\d+)(?::\d+)?\)?\s*$/);
    if (!commentMatch) {
      return true;
    }
    if (sourceName && !line.includes(sourceName) && /[/\\][^/\\]+/.test(line)) {
      return true;
    }
    commentCollector.add({
      lineIndex: index,
      character: Math.max(0, line.search(/[#;]/)),
      sourceLine: Number(commentMatch[1]),
      id: "comment",
    });
    return commentCollector.shouldContinue(index);
  });
  return {
    match: commentCollector.toMatch(),
    scanLimitReached: fileTableResult.limitReached || locScan.limitReached || commentScan.limitReached,
  };
}

async function scanArtifactLines(
  path: string,
  visit: (line: string, lineIndex: number) => boolean,
) {
  const input = createReadStream(path, { encoding: "utf8" });
  const reader = createInterface({ input, crlfDelay: Infinity });
  let lineIndex = 0;
  try {
    for await (const line of reader) {
      if (lineIndex >= DEBUG_ARTIFACT_PREVIEW_MAX_SCAN_LINES) {
        reader.close();
        return { limitReached: true };
      }
      if (!visit(line, lineIndex)) {
        reader.close();
        return { limitReached: false };
      }
      lineIndex += 1;
    }
  } finally {
    input.destroy();
  }
  return { limitReached: false };
}

async function parseAssemblyFileTable(path: string) {
  const table = new Map<string, string>();
  const scan = await scanArtifactLines(path, (line) => {
    readAssemblyFileTableLine(line, table);
    return true;
  });
  return { table, limitReached: scan.limitReached };
}
