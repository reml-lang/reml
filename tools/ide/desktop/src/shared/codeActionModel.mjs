export function importLineForSymbol(symbol) {
  if (!symbol?.qualifiedName) {
    return null;
  }
  const segments = symbol.qualifiedName.split(".").filter(Boolean);
  const lastSegment = segments[segments.length - 1];
  if (lastSegment === symbol.name) {
    return `use ${symbol.qualifiedName}`;
  }
  return `use ${symbol.qualifiedName} as ${symbol.name}`;
}

export function hasImportLine(content, importLine) {
  return content
    .split(/\r?\n/)
    .some((line) => line.trim().replace(/;$/, "") === importLine);
}

export function hasImportBinding(content, binding) {
  return content
    .split(/\r?\n/)
    .some((line) => importBindingsFromLine(line).includes(binding));
}

export function importBindingConflicts(content, binding, importLine) {
  return importBindingOccurrences(content, binding)
    .filter((item) =>
      item.line.trim().replace(/;$/, "") !== importLine
    );
}

export function importBindingOccurrences(content, binding) {
  return content
    .split(/\r?\n/)
    .map((line, index) => {
      const bindings = importBindingsFromLine(line);
      return bindings.includes(binding)
        ? {
            line,
            index,
            bindings,
            column: Math.max(0, line.indexOf(binding)),
          }
        : null;
    })
    .filter(Boolean);
}

export function nextImportAlias(content, binding) {
  const used = new Set(
    content
      .split(/\r?\n/)
      .flatMap((line) => importBindingsFromLine(line)),
  );
  for (let suffix = 2; suffix < 100; suffix += 1) {
    const candidate = `${binding}${suffix}`;
    if (!used.has(candidate)) {
      return candidate;
    }
  }
  return `${binding}Renamed`;
}

export function renameImportBindingInLine(line, binding, nextBinding) {
  const semicolon = line.trimEnd().endsWith(";") ? ";" : "";
  const body = semicolon ? line.trimEnd().slice(0, -1) : line.trimEnd();
  const aliasPattern = new RegExp(`\\bas\\s+${escapeRegExp(binding)}\\b`);
  if (aliasPattern.test(body)) {
    return `${body.replace(aliasPattern, `as ${nextBinding}`)}${semicolon}`;
  }
  if (!importBindingsFromLine(line).includes(binding)) {
    return null;
  }
  return `${body} as ${nextBinding}${semicolon}`;
}

export function importBindingsFromLine(line) {
  const trimmed = line.trim().replace(/;$/, "");
  const rest = trimmed.startsWith("use ") ? trimmed.slice("use ".length).trim() : "";
  if (!rest) {
    return [];
  }
  const brace = splitBraceUse(rest);
  if (brace) {
    return brace.items
      .split(",")
      .map((item) => importBindingFromExpression(item.trim()))
      .filter(Boolean);
  }
  const binding = importBindingFromExpression(rest);
  return binding ? [binding] : [];
}

export function importInsertLine(content) {
  const lines = content.split(/\r?\n/);
  let insertLine = 0;
  for (let index = 0; index < lines.length; index += 1) {
    const trimmed = lines[index].trim();
    if (!trimmed) {
      if (index <= insertLine) {
        insertLine = index + 1;
      }
      continue;
    }
    if (index === 0 && trimmed.startsWith("module ")) {
      insertLine = 1;
      continue;
    }
    if (trimmed.startsWith("use ")) {
      insertLine = index + 1;
      continue;
    }
    break;
  }
  return insertLine;
}

export function findOrganizableUseBlock(content) {
  const lines = content.split(/\r?\n/);
  let start = -1;
  for (let index = 0; index < lines.length; index += 1) {
    const trimmed = lines[index].trim();
    if (!trimmed || (index === 0 && trimmed.startsWith("module "))) {
      continue;
    }
    if (trimmed.startsWith("use ")) {
      start = index;
    }
    break;
  }
  if (start < 0) {
    return null;
  }
  let end = start;
  while (end + 1 < lines.length && lines[end + 1].trim().startsWith("use ")) {
    end += 1;
  }
  if (end === start) {
    return null;
  }
  return {
    start,
    end,
    lines: lines.slice(start, end + 1),
    range: {
      start: { line: start, character: 0 },
      end:
        end + 1 < lines.length
          ? { line: end + 1, character: 0 }
          : { line: end, character: lines[end].length },
    },
    trailingNewline: end + 1 < lines.length ? "\n" : "",
  };
}

export function organizeImportLines(lines) {
  return [...new Set(lines.map((line) => line.trimEnd()))].sort((left, right) =>
    left.localeCompare(right),
  );
}

function importBindingFromExpression(expression) {
  const parts = expression.split(/\s+/).filter(Boolean);
  if (parts.length === 0) {
    return null;
  }
  const aliasIndex = parts.indexOf("as");
  if (aliasIndex >= 0 && parts[aliasIndex + 1]) {
    return cleanBinding(parts[aliasIndex + 1]);
  }
  return cleanBinding(lastPathSegment(parts[0]));
}

function splitBraceUse(expression) {
  const open = expression.indexOf("{");
  const close = expression.lastIndexOf("}");
  if (open < 0 || close <= open) {
    return null;
  }
  return {
    base: expression.slice(0, open),
    items: expression.slice(open + 1, close),
  };
}

function lastPathSegment(path) {
  const segments = path
    .split(/[.:]+/)
    .filter(Boolean);
  return segments[segments.length - 1] ?? path;
}

function cleanBinding(value) {
  return value.replace(/[;,]/g, "").trim();
}

function escapeRegExp(value) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}
