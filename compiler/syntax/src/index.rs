use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyntaxIndexFile {
    pub path: String,
    pub symbols: Vec<SyntaxIndexSymbol>,
    pub module_dependencies: Vec<SyntaxModuleDependency>,
    pub parse_state: SyntaxParseState,
    pub diagnostics: Vec<SyntaxIndexDiagnostic>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyntaxIndexSymbol {
    pub name: String,
    pub kind: String,
    pub namespace: String,
    pub qualified_name: String,
    pub path: String,
    pub line: u32,
    pub column: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyntaxModuleDependency {
    pub from_module: String,
    pub to_module: String,
    pub from_path: String,
    pub line: u32,
    pub column: u32,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SyntaxParseState {
    #[default]
    Heuristic,
    Parsed,
    Partial,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyntaxIndexDiagnostic {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    pub message: String,
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyntaxAstIndexInput {
    pub path: String,
    pub module_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module_span: Option<SyntaxSpan>,
    pub imports: Vec<SyntaxAstImport>,
    pub symbols: Vec<SyntaxAstSymbol>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyntaxAstImport {
    pub target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    pub kind: String,
    pub span: SyntaxSpan,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyntaxAstSymbol {
    pub name: String,
    pub kind: String,
    pub namespace: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qualified_name: Option<String>,
    pub span: SyntaxSpan,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container_name: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyntaxSpan {
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyntaxPosition {
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SyntaxReferenceScope {
    Workspace,
    Local { start_line: u32, end_line: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxLineMap {
    line_starts: Vec<u32>,
}

impl SyntaxLineMap {
    pub fn new(source: &str) -> Self {
        let mut line_starts = vec![0];
        for (index, byte) in source.bytes().enumerate() {
            if byte == b'\n' {
                line_starts.push(u32::try_from(index + 1).unwrap_or(u32::MAX));
            }
        }
        Self { line_starts }
    }

    pub fn position(&self, offset: u32) -> SyntaxPosition {
        let line = self
            .line_starts
            .partition_point(|line_start| *line_start <= offset)
            .saturating_sub(1);
        let line_start = self.line_starts.get(line).copied().unwrap_or(0);
        SyntaxPosition {
            line: u32::try_from(line).unwrap_or(u32::MAX),
            column: offset.saturating_sub(line_start),
        }
    }

    pub fn span_position(&self, span: SyntaxSpan) -> SyntaxPosition {
        self.position(span.start)
    }
}

pub fn extract_project_items(source: &str, path: &str) -> SyntaxIndexFile {
    SyntaxIndexFile {
        path: path.to_string(),
        symbols: extract_heuristic_symbols(source, path),
        module_dependencies: extract_heuristic_module_dependencies(source, path),
        parse_state: SyntaxParseState::Heuristic,
        diagnostics: Vec::new(),
    }
}

pub fn extract_project_items_from_ast(source: &str, input: SyntaxAstIndexInput) -> SyntaxIndexFile {
    let line_map = SyntaxLineMap::new(source);
    let mut symbols = Vec::new();
    if let Some(module_span) = input.module_span {
        symbols.push(symbol_from_ast(
            SyntaxAstSymbol {
                name: input.module_name.clone(),
                kind: "module".to_string(),
                namespace: "module".to_string(),
                qualified_name: Some(input.module_name.clone()),
                span: module_span,
                container_name: None,
            },
            &input.path,
            &input.module_name,
            &line_map,
        ));
    }

    let mut module_dependencies = Vec::new();
    for import in input.imports {
        let position = line_map.span_position(import.span);
        if let Some(binding) = &import.binding {
            symbols.push(SyntaxIndexSymbol {
                name: binding.clone(),
                kind: "use".to_string(),
                namespace: "import".to_string(),
                qualified_name: import.target.clone(),
                path: input.path.clone(),
                line: position.line.saturating_add(1),
                column: position.column.saturating_add(1),
                container_name: None,
            });
        }
        module_dependencies.push(SyntaxModuleDependency {
            from_module: input.module_name.clone(),
            to_module: import.target.trim_start_matches("::").to_string(),
            from_path: input.path.clone(),
            line: position.line.saturating_add(1),
            column: position.column.saturating_add(1),
            kind: import.kind,
            alias: import.alias,
        });
    }

    symbols.extend(
        input
            .symbols
            .into_iter()
            .map(|symbol| symbol_from_ast(symbol, &input.path, &input.module_name, &line_map)),
    );

    SyntaxIndexFile {
        path: input.path,
        symbols,
        module_dependencies,
        parse_state: SyntaxParseState::Parsed,
        diagnostics: Vec::new(),
    }
}

fn symbol_from_ast(
    symbol: SyntaxAstSymbol,
    path: &str,
    module_name: &str,
    line_map: &SyntaxLineMap,
) -> SyntaxIndexSymbol {
    let position = line_map.span_position(symbol.span);
    let qualified_name = symbol
        .qualified_name
        .unwrap_or_else(|| format!("{module_name}.{}", symbol.name));
    SyntaxIndexSymbol {
        name: symbol.name,
        kind: symbol.kind,
        namespace: symbol.namespace,
        qualified_name,
        path: path.to_string(),
        line: position.line.saturating_add(1),
        column: position.column.saturating_add(1),
        container_name: symbol.container_name,
    }
}

pub fn is_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_') && chars.all(is_identifier_char)
}

pub fn is_identifier_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

pub fn is_word_boundary(line: &str, start: usize, len: usize) -> bool {
    let before = if start == 0 {
        None
    } else {
        line[..start].chars().next_back()
    };
    let after = line[start + len..].chars().next();
    !before.is_some_and(is_identifier_char) && !after.is_some_and(is_identifier_char)
}

pub fn occurrence_matches_namespace(
    line: &str,
    column: usize,
    symbol: &str,
    namespace: &str,
) -> bool {
    match namespace {
        "type" => is_type_namespace_context(line, column, symbol),
        "value" => classify_occurrence_namespace(line, column, symbol) == "value",
        "import" => is_import_namespace_context(line, column, symbol),
        "variant" => is_variant_namespace_context(line, column, symbol),
        "constructor" => {
            is_constructor_namespace_context(line, column, symbol)
                || is_expression_constructor_call_context(line, column, symbol)
        }
        "module" => true,
        _ => true,
    }
}

pub fn occurrence_matches_qualifier(
    line: &str,
    column: usize,
    qualifier_filter: Option<&str>,
) -> bool {
    let Some(expected) = qualifier_filter else {
        return true;
    };
    qualifier_before(line, column).as_deref() == Some(expected)
}

pub fn symbol_column_at_or_after(line: &str, symbol: &str, target_column: usize) -> Option<usize> {
    let mut search_start = 0;
    while search_start < line.len() {
        let relative = line[search_start..].find(symbol)?;
        let column = search_start + relative;
        if is_word_boundary(line, column, symbol.len())
            && target_column >= column
            && target_column <= column.saturating_add(symbol.len())
        {
            return Some(column);
        }
        search_start = column + symbol.len();
    }
    None
}

pub fn qualifier_before(line: &str, column: usize) -> Option<String> {
    let before = line.get(..column)?.trim_end();
    let separator_end = before
        .strip_suffix('.')
        .or_else(|| before.strip_suffix("::"))?;
    let mut start = separator_end.len();
    for (index, character) in separator_end.char_indices().rev() {
        if is_identifier_char(character) || character == '.' || character == ':' {
            start = index;
            continue;
        }
        break;
    }
    let qualifier = separator_end[start..].trim_matches(':').trim_matches('.');
    if qualifier.is_empty() {
        None
    } else {
        Some(qualifier.to_string())
    }
}

pub fn classify_occurrence_namespace(line: &str, column: usize, symbol: &str) -> &'static str {
    if is_import_namespace_context(line, column, symbol) {
        "import"
    } else if is_constructor_namespace_context(line, column, symbol) {
        "constructor"
    } else if is_variant_namespace_context(line, column, symbol) {
        "variant"
    } else if is_type_namespace_context(line, column, symbol) {
        "type"
    } else {
        "value"
    }
}

pub fn resolve_local_reference_scope(
    content: &str,
    symbol: &str,
    target_line: u32,
    is_top_level_symbol: bool,
) -> SyntaxReferenceScope {
    if is_top_level_symbol {
        return SyntaxReferenceScope::Workspace;
    }
    let Some((start_line, end_line)) = enclosing_fn_range(content, target_line) else {
        return SyntaxReferenceScope::Workspace;
    };
    if let Some((scope_start, scope_end)) =
        local_let_scope_range(content, start_line, end_line, target_line, symbol)
    {
        SyntaxReferenceScope::Local {
            start_line: scope_start,
            end_line: scope_end,
        }
    } else if let Some((scope_start, scope_end)) =
        local_pattern_scope_range(content, start_line, end_line, target_line, symbol)
    {
        SyntaxReferenceScope::Local {
            start_line: scope_start,
            end_line: scope_end,
        }
    } else if function_params_bind_symbol(content, start_line, symbol) {
        SyntaxReferenceScope::Local {
            start_line,
            end_line,
        }
    } else {
        SyntaxReferenceScope::Workspace
    }
}

pub fn enclosing_fn_range(content: &str, zero_based_line: u32) -> Option<(u32, u32)> {
    let lines: Vec<&str> = content.lines().collect();
    let target = usize::try_from(zero_based_line).ok()?;
    if target >= lines.len() {
        return None;
    }
    let start = (0..=target).rev().find(|index| {
        parse_symbol_line(lines[*index].trim_start()).is_some_and(|(keyword, _)| keyword == "fn")
    })?;
    let mut balance = 0i32;
    let mut saw_open = false;
    for (index, line) in lines.iter().enumerate().skip(start) {
        for character in line.chars() {
            match character {
                '{' => {
                    saw_open = true;
                    balance += 1;
                }
                '}' if saw_open => {
                    balance -= 1;
                    if balance <= 0 {
                        return Some((
                            u32::try_from(start).unwrap_or(u32::MAX),
                            u32::try_from(index).unwrap_or(u32::MAX),
                        ));
                    }
                }
                _ => {}
            }
        }
    }
    Some((
        u32::try_from(start).unwrap_or(u32::MAX),
        u32::try_from(lines.len().saturating_sub(1)).unwrap_or(u32::MAX),
    ))
}

pub fn function_scope_binds_symbol(
    content: &str,
    start_line: u32,
    end_line: u32,
    symbol: &str,
) -> bool {
    let lines: Vec<&str> = content.lines().collect();
    let start = usize::try_from(start_line).unwrap_or(0);
    let end = usize::try_from(end_line).unwrap_or(start);
    if lines
        .get(start)
        .is_some_and(|line| function_params_contain_symbol(line, symbol))
    {
        return true;
    }
    for line in lines.iter().take(end.saturating_add(1)).skip(start) {
        if parse_symbol_line(line.trim_start())
            .is_some_and(|(keyword, name)| keyword == "let" && name == symbol)
        {
            return true;
        }
        if pattern_arm_binds_symbol(line.trim_start(), symbol) {
            return true;
        }
    }
    false
}

pub fn function_params_bind_symbol(content: &str, start_line: u32, symbol: &str) -> bool {
    let lines: Vec<&str> = content.lines().collect();
    let start = usize::try_from(start_line).unwrap_or(0);
    lines
        .get(start)
        .is_some_and(|line| function_params_contain_symbol(line, symbol))
}

pub fn local_let_scope_range(
    content: &str,
    fn_start_line: u32,
    fn_end_line: u32,
    target_line: u32,
    symbol: &str,
) -> Option<(u32, u32)> {
    let lines: Vec<&str> = content.lines().collect();
    let fn_start = usize::try_from(fn_start_line).ok()?;
    let fn_end = usize::try_from(fn_end_line)
        .ok()?
        .min(lines.len().saturating_sub(1));
    let target = usize::try_from(target_line).ok()?.min(fn_end);
    let binding_line = (fn_start..=target).rev().find(|index| {
        parse_symbol_line(lines[*index].trim_start())
            .is_some_and(|(keyword, name)| keyword == "let" && name == symbol)
    })?;
    let binding_depth = brace_depth_before_line(&lines, fn_start, binding_line);
    let block_depth = binding_depth.saturating_add(1);
    let mut depth = binding_depth;
    for (index, line) in lines
        .iter()
        .enumerate()
        .take(fn_end.saturating_add(1))
        .skip(binding_line)
    {
        for character in line.chars() {
            match character {
                '{' => depth += 1,
                '}' => {
                    depth = depth.saturating_sub(1);
                    if index > binding_line && depth < block_depth {
                        return Some((
                            u32::try_from(binding_line).unwrap_or(u32::MAX),
                            u32::try_from(index).unwrap_or(u32::MAX),
                        ));
                    }
                }
                _ => {}
            }
        }
    }
    Some((
        u32::try_from(binding_line).unwrap_or(u32::MAX),
        u32::try_from(fn_end).unwrap_or(u32::MAX),
    ))
}

pub fn local_pattern_scope_range(
    content: &str,
    fn_start_line: u32,
    fn_end_line: u32,
    target_line: u32,
    symbol: &str,
) -> Option<(u32, u32)> {
    let lines: Vec<&str> = content.lines().collect();
    let fn_start = usize::try_from(fn_start_line).ok()?;
    let fn_end = usize::try_from(fn_end_line)
        .ok()?
        .min(lines.len().saturating_sub(1));
    let target = usize::try_from(target_line).ok()?.min(fn_end);
    let binding_line = (fn_start..=target)
        .rev()
        .find(|index| pattern_arm_binds_symbol(lines[*index].trim_start(), symbol))?;
    let end = (binding_line + 1..=fn_end)
        .find(|index| lines[*index].trim_start().starts_with('|'))
        .map(|index| index.saturating_sub(1))
        .unwrap_or(fn_end);
    Some((
        u32::try_from(binding_line).unwrap_or(u32::MAX),
        u32::try_from(end).unwrap_or(u32::MAX),
    ))
}

pub fn is_shadowed_local_occurrence(content: &str, zero_based_line: u32, symbol: &str) -> bool {
    let Some((start_line, end_line)) = enclosing_fn_range(content, zero_based_line) else {
        return false;
    };
    function_scope_binds_symbol(content, start_line, end_line, symbol)
}

fn is_type_namespace_context(line: &str, column: usize, symbol: &str) -> bool {
    let before = &line[..column.min(line.len())];
    let trimmed = line.trim_start();
    if trimmed.starts_with(&format!("type {symbol}"))
        || trimmed.starts_with(&format!("trait {symbol}"))
    {
        return true;
    }
    if trimmed.starts_with('|') {
        return false;
    }
    if before.contains(':') || before.contains("->") || before.contains('<') {
        return true;
    }
    let after_symbol = &line[column.saturating_add(symbol.len()).min(line.len())..];
    after_symbol.trim_start().starts_with('<')
}

fn is_variant_namespace_context(line: &str, column: usize, symbol: &str) -> bool {
    if is_constructor_namespace_context(line, column, symbol) {
        return false;
    }
    let before = &line[..column.min(line.len())];
    let trimmed = line.trim_start();
    if trimmed.starts_with('|') {
        if let Some((pattern, _)) = line.split_once("->") {
            return column.saturating_add(symbol.len()) <= pattern.len()
                && qualifier_before(line, column).is_some();
        }
    }
    if !symbol.chars().next().is_some_and(char::is_uppercase) {
        return false;
    }
    let after_symbol = &line[column.saturating_add(symbol.len()).min(line.len())..];
    trimmed.starts_with(&format!("| {symbol}"))
        || (trimmed.starts_with("type ") && before.contains('='))
        || after_symbol.trim_start().starts_with('|')
}

fn is_constructor_namespace_context(line: &str, column: usize, symbol: &str) -> bool {
    let before = &line[..column.min(line.len())];
    let after_symbol = &line[column.saturating_add(symbol.len()).min(line.len())..];
    let trimmed_after = after_symbol.trim_start();
    let trimmed = line.trim_start();
    trimmed_after.starts_with('(')
        && (trimmed.starts_with('|') || (trimmed.starts_with("type ") && before.contains('=')))
}

fn is_expression_constructor_call_context(line: &str, column: usize, symbol: &str) -> bool {
    if !symbol.chars().next().is_some_and(char::is_uppercase) {
        return false;
    }
    let trimmed = line.trim_start();
    if trimmed.starts_with("fn ") || trimmed.starts_with("let ") || trimmed.starts_with("const ") {
        return false;
    }
    if is_type_namespace_context(line, column, symbol)
        || is_import_namespace_context(line, column, symbol)
    {
        return false;
    }
    let after_symbol = &line[column.saturating_add(symbol.len()).min(line.len())..];
    after_symbol.trim_start().starts_with('(')
}

fn is_import_namespace_context(line: &str, column: usize, symbol: &str) -> bool {
    let trimmed = line.trim_start();
    if trimmed.starts_with("use ") {
        return true;
    }
    let after_symbol = &line[column.saturating_add(symbol.len()).min(line.len())..];
    after_symbol.trim_start().starts_with('.') || after_symbol.trim_start().starts_with("::")
}

fn brace_depth_before_line(lines: &[&str], start: usize, before_line: usize) -> u32 {
    let mut depth = 0u32;
    for line in lines.iter().take(before_line).skip(start) {
        for character in line.chars() {
            match character {
                '{' => depth += 1,
                '}' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
    depth
}

fn function_params_contain_symbol(line: &str, symbol: &str) -> bool {
    let Some(start) = line.find('(') else {
        return false;
    };
    let Some(end) = line[start + 1..].find(')') else {
        return false;
    };
    let params = &line[start + 1..start + 1 + end];
    params.split(',').any(|param| {
        let name = param
            .trim()
            .split(|character: char| !is_identifier_char(character))
            .next()
            .unwrap_or("");
        name == symbol
    })
}

fn pattern_arm_binds_symbol(line: &str, symbol: &str) -> bool {
    let Some((pattern, _)) = line.strip_prefix('|').and_then(|arm| arm.split_once("->")) else {
        return false;
    };
    if symbol == "_" || symbol.is_empty() {
        return false;
    }
    let pattern = pattern.split_once(" when ").map_or(pattern, |(pat, _)| pat);
    pattern.match_indices(symbol).any(|(column, _)| {
        let after = pattern[column + symbol.len()..].trim_start();
        is_word_boundary(pattern, column, symbol.len())
            && qualifier_before(pattern, column).is_none()
            && !after.starts_with(['.', ':', '('])
    })
}

fn extract_heuristic_module_dependencies(content: &str, path: &str) -> Vec<SyntaxModuleDependency> {
    let mut from_module = module_name_from_path(path);
    let mut dependencies = Vec::new();
    for (index, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if let Some(module) = trimmed.strip_prefix("module ").and_then(first_symbol_name) {
            from_module = module;
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("use ") else {
            continue;
        };
        dependencies.extend(parse_heuristic_use_dependencies(
            rest,
            &from_module,
            path,
            line,
            index,
        ));
    }
    dependencies
}

fn parse_heuristic_use_dependencies(
    rest: &str,
    from_module: &str,
    path: &str,
    line: &str,
    line_index: usize,
) -> Vec<SyntaxModuleDependency> {
    let expression = rest.trim().trim_end_matches(';').trim_end_matches(',');
    let column = u32::try_from(line.find("use").unwrap_or(0) + 1).unwrap_or(u32::MAX);
    let line = u32::try_from(line_index + 1).unwrap_or(u32::MAX);
    if expression.is_empty() {
        return Vec::new();
    }

    if let Some((base, items)) = split_brace_use(expression) {
        return items
            .split(',')
            .filter_map(|item| {
                let (name, alias) = split_use_alias(item.trim());
                if name.is_empty() {
                    return None;
                }
                Some(SyntaxModuleDependency {
                    from_module: from_module.to_string(),
                    to_module: format!("{}.{}", base.trim_end_matches('.'), name)
                        .trim_start_matches("::")
                        .to_string(),
                    from_path: path.to_string(),
                    line,
                    column,
                    kind: "use".to_string(),
                    alias,
                })
            })
            .collect();
    }

    let (target, alias) = split_use_alias(expression);
    if target.is_empty() {
        return Vec::new();
    }
    vec![SyntaxModuleDependency {
        from_module: from_module.to_string(),
        to_module: target.trim_start_matches("::").to_string(),
        from_path: path.to_string(),
        line,
        column,
        kind: "use".to_string(),
        alias,
    }]
}

fn extract_heuristic_symbols(content: &str, path: &str) -> Vec<SyntaxIndexSymbol> {
    let mut symbols = Vec::new();
    let mut current_module: Option<String> = None;
    let mut current_type: Option<String> = None;
    for (index, line) in content.lines().enumerate() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("use ") {
            symbols.extend(parse_heuristic_use_symbols(
                rest,
                path,
                line,
                index,
                current_module.as_deref(),
            ));
            continue;
        }
        if let Some(type_name) = current_type.as_deref() {
            if trimmed.starts_with('|') {
                symbols.extend(parse_heuristic_variant_symbols(
                    trimmed,
                    type_name,
                    path,
                    line,
                    index,
                    current_module.as_deref(),
                ));
                continue;
            }
            current_type = None;
        }
        let leading_spaces = line.len().saturating_sub(trimmed.len());
        let Some((keyword, name)) = parse_symbol_line(trimmed) else {
            continue;
        };
        let column = leading_spaces + trimmed.find(name.as_str()).unwrap_or(0) + 1;
        if keyword == "module" {
            current_module = Some(name.clone());
        }
        let inline_variants = if keyword == "type" {
            parse_heuristic_inline_variant_symbols(
                trimmed,
                &name,
                path,
                line,
                index,
                current_module.as_deref(),
            )
        } else {
            Vec::new()
        };
        if keyword == "type" {
            current_type = Some(name.clone());
        }
        let namespace = namespace_for_keyword(&keyword, &name);
        let qualified_name = current_module
            .as_ref()
            .map(|module| format!("{module}.{name}"))
            .unwrap_or_else(|| name.clone());
        symbols.push(SyntaxIndexSymbol {
            name,
            kind: keyword,
            namespace,
            qualified_name,
            path: path.to_string(),
            line: u32::try_from(index + 1).unwrap_or(u32::MAX),
            column: u32::try_from(column).unwrap_or(u32::MAX),
            container_name: current_module.clone(),
        });
        symbols.extend(inline_variants);
    }
    symbols
}

fn parse_heuristic_inline_variant_symbols(
    trimmed: &str,
    type_name: &str,
    path: &str,
    line: &str,
    line_index: usize,
    current_module: Option<&str>,
) -> Vec<SyntaxIndexSymbol> {
    let Some((_, variants)) = trimmed.split_once('=') else {
        return Vec::new();
    };
    parse_variant_list(variants, type_name, path, line, line_index, current_module)
}

fn parse_heuristic_variant_symbols(
    trimmed: &str,
    type_name: &str,
    path: &str,
    line: &str,
    line_index: usize,
    current_module: Option<&str>,
) -> Vec<SyntaxIndexSymbol> {
    parse_variant_list(trimmed, type_name, path, line, line_index, current_module)
}

fn parse_variant_list(
    variants: &str,
    type_name: &str,
    path: &str,
    line: &str,
    line_index: usize,
    current_module: Option<&str>,
) -> Vec<SyntaxIndexSymbol> {
    variants
        .split('|')
        .filter_map(|variant| {
            let variant = variant.trim();
            if variant.is_empty() {
                return None;
            }
            let name = first_symbol_name(variant)?;
            if !name.chars().next().is_some_and(char::is_uppercase) {
                return None;
            }
            let has_payload = variant[name.len()..].trim_start().starts_with('(');
            let namespace = if has_payload {
                "constructor"
            } else {
                "variant"
            };
            Some(SyntaxIndexSymbol {
                name: name.clone(),
                kind: namespace.to_string(),
                namespace: namespace.to_string(),
                qualified_name: current_module
                    .map(|module| format!("{module}.{type_name}.{name}"))
                    .unwrap_or_else(|| format!("{type_name}.{name}")),
                path: path.to_string(),
                line: u32::try_from(line_index + 1).unwrap_or(u32::MAX),
                column: u32::try_from(line.find(&name).unwrap_or(0) + 1).unwrap_or(u32::MAX),
                container_name: Some(type_name.to_string()),
            })
        })
        .collect()
}

fn parse_heuristic_use_symbols(
    rest: &str,
    path: &str,
    line: &str,
    line_index: usize,
    current_module: Option<&str>,
) -> Vec<SyntaxIndexSymbol> {
    let expression = rest.trim().trim_end_matches(';').trim_end_matches(',');
    if expression.is_empty() {
        return Vec::new();
    }

    if let Some((base, items)) = split_brace_use(expression) {
        return items
            .split(',')
            .filter_map(|item| {
                let (name, alias) = split_use_alias(item.trim());
                if name.is_empty() {
                    return None;
                }
                let binding = alias.unwrap_or_else(|| last_path_segment(&name).to_string());
                let qualified = format!("{}.{}", base.trim_end_matches('.'), name)
                    .trim_start_matches("::")
                    .to_string();
                Some(import_symbol(
                    &binding,
                    &qualified,
                    path,
                    line,
                    line_index,
                    current_module,
                ))
            })
            .collect();
    }

    let (target, alias) = split_use_alias(expression);
    if target.is_empty() {
        return Vec::new();
    }
    let binding = alias.unwrap_or_else(|| last_path_segment(&target).to_string());
    vec![import_symbol(
        &binding,
        target.trim_start_matches("::"),
        path,
        line,
        line_index,
        current_module,
    )]
}

fn import_symbol(
    binding: &str,
    qualified_name: &str,
    path: &str,
    line: &str,
    line_index: usize,
    current_module: Option<&str>,
) -> SyntaxIndexSymbol {
    SyntaxIndexSymbol {
        name: binding.to_string(),
        kind: "use".to_string(),
        namespace: "import".to_string(),
        qualified_name: qualified_name.to_string(),
        path: path.to_string(),
        line: u32::try_from(line_index + 1).unwrap_or(u32::MAX),
        column: u32::try_from(line.find(binding).unwrap_or(0) + 1).unwrap_or(u32::MAX),
        container_name: current_module.map(ToString::to_string),
    }
}

fn parse_symbol_line(line: &str) -> Option<(String, String)> {
    let keywords = ["module", "fn", "type", "trait", "impl", "const", "let"];
    let without_visibility = line
        .strip_prefix("pub ")
        .or_else(|| line.strip_prefix("export "))
        .unwrap_or(line);
    for keyword in keywords {
        let Some(rest) = without_visibility.strip_prefix(keyword) else {
            continue;
        };
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let name = first_symbol_name(rest.trim_start())?;
        return Some((keyword.to_string(), name));
    }
    None
}

fn first_symbol_name(rest: &str) -> Option<String> {
    let mut name = String::new();
    for character in rest.chars() {
        if character.is_ascii_alphanumeric() || character == '_' || character == '.' {
            name.push(character);
            continue;
        }
        break;
    }
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

fn namespace_for_keyword(keyword: &str, name: &str) -> String {
    match keyword {
        "type" | "trait" => "type".to_string(),
        "module" => "module".to_string(),
        "use" => "import".to_string(),
        "impl" if name.chars().next().is_some_and(char::is_uppercase) => "type".to_string(),
        _ => "value".to_string(),
    }
}

fn split_brace_use(expression: &str) -> Option<(&str, &str)> {
    let open = expression.find('{')?;
    let close = expression.rfind('}')?;
    if close <= open {
        return None;
    }
    Some((&expression[..open], &expression[open + 1..close]))
}

fn split_use_alias(expression: &str) -> (String, Option<String>) {
    let mut parts = expression.split_whitespace();
    let target = parts.next().unwrap_or("").trim_end_matches(',').to_string();
    let alias = match (parts.next(), parts.next()) {
        (Some("as"), Some(alias)) => Some(alias.trim_end_matches(',').to_string()),
        _ => None,
    };
    (target, alias)
}

fn last_path_segment(path: &str) -> &str {
    path.rsplit(['.', ':'])
        .find(|segment| !segment.is_empty())
        .unwrap_or(path)
}

fn module_name_from_path(path: &str) -> String {
    path.trim_end_matches(".reml").replace('/', ".")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_symbols_and_dependencies() {
        let file = extract_project_items(
            [
                "module samples.main",
                "use std.text as Text",
                "use std.collections.{list, map as Map}",
                "",
                "pub fn run() -> Unit {}",
                "type Result = Ok",
                "trait Show",
                "",
            ]
            .join("\n")
            .as_str(),
            "samples/main.reml",
        );

        let names: Vec<_> = file
            .symbols
            .iter()
            .map(|symbol| {
                (
                    symbol.name.as_str(),
                    symbol.namespace.as_str(),
                    symbol.qualified_name.as_str(),
                )
            })
            .collect();
        assert_eq!(
            names,
            vec![
                ("samples.main", "module", "samples.main.samples.main"),
                ("Text", "import", "std.text"),
                ("list", "import", "std.collections.list"),
                ("Map", "import", "std.collections.map"),
                ("run", "value", "samples.main.run"),
                ("Result", "type", "samples.main.Result"),
                ("Ok", "variant", "samples.main.Result.Ok"),
                ("Show", "type", "samples.main.Show"),
            ]
        );

        let deps: Vec<_> = file
            .module_dependencies
            .iter()
            .map(|dependency| {
                (
                    dependency.from_module.as_str(),
                    dependency.to_module.as_str(),
                    dependency.alias.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            deps,
            vec![
                ("samples.main", "std.text", Some("Text")),
                ("samples.main", "std.collections.list", None),
                ("samples.main", "std.collections.map", Some("Map")),
            ]
        );
        assert_eq!(file.parse_state, SyntaxParseState::Heuristic);
        assert!(file.diagnostics.is_empty());
    }

    #[test]
    fn line_map_converts_offsets_to_positions() {
        let map = SyntaxLineMap::new("a\nbc\n");
        assert_eq!(map.position(0), SyntaxPosition { line: 0, column: 0 });
        assert_eq!(map.position(2), SyntaxPosition { line: 1, column: 0 });
        assert_eq!(map.position(4), SyntaxPosition { line: 1, column: 2 });
    }

    #[test]
    fn ast_entrypoint_builds_symbols_and_dependencies() {
        let file = extract_project_items_from_ast(
            "module samples.main\nuse std.text as Text\nfn run() {}\n",
            SyntaxAstIndexInput {
                path: "samples/main.reml".to_string(),
                module_name: "samples.main".to_string(),
                module_span: Some(SyntaxSpan { start: 7, end: 19 }),
                imports: vec![SyntaxAstImport {
                    target: "std.text".to_string(),
                    binding: Some("Text".to_string()),
                    alias: Some("Text".to_string()),
                    kind: "use".to_string(),
                    span: SyntaxSpan { start: 36, end: 40 },
                }],
                symbols: vec![SyntaxAstSymbol {
                    name: "run".to_string(),
                    kind: "fn".to_string(),
                    namespace: "value".to_string(),
                    qualified_name: Some("samples.main.run".to_string()),
                    span: SyntaxSpan { start: 44, end: 47 },
                    container_name: None,
                }],
            },
        );

        assert_eq!(file.parse_state, SyntaxParseState::Parsed);
        let names: Vec<_> = file
            .symbols
            .iter()
            .map(|symbol| symbol.name.as_str())
            .collect();
        assert_eq!(names, vec!["samples.main", "Text", "run"]);
        assert_eq!(file.symbols[1].namespace, "import");
        assert_eq!(file.symbols[2].qualified_name, "samples.main.run");
        assert_eq!(file.module_dependencies.len(), 1);
        assert_eq!(file.module_dependencies[0].to_module, "std.text");
        assert_eq!(file.module_dependencies[0].alias.as_deref(), Some("Text"));
    }

    #[test]
    fn extracts_adt_variants_and_constructors() {
        let file = extract_project_items(
            [
                "module samples.adt",
                "type Msg =",
                "  | Ping(Str)",
                "  | Stop",
                "type Result = Ok(int) | Err(string) | Pending",
            ]
            .join("\n")
            .as_str(),
            "samples/adt.reml",
        );

        let variants: Vec<_> = file
            .symbols
            .iter()
            .filter(|symbol| symbol.namespace == "variant" || symbol.namespace == "constructor")
            .map(|symbol| {
                (
                    symbol.name.as_str(),
                    symbol.namespace.as_str(),
                    symbol.qualified_name.as_str(),
                    symbol.container_name.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            variants,
            vec![
                ("Ping", "constructor", "samples.adt.Msg.Ping", Some("Msg")),
                ("Stop", "variant", "samples.adt.Msg.Stop", Some("Msg")),
                ("Ok", "constructor", "samples.adt.Result.Ok", Some("Result")),
                (
                    "Err",
                    "constructor",
                    "samples.adt.Result.Err",
                    Some("Result")
                ),
                (
                    "Pending",
                    "variant",
                    "samples.adt.Result.Pending",
                    Some("Result")
                ),
            ]
        );
    }

    #[test]
    fn namespace_and_qualifier_helpers_classify_occurrences() {
        let import_line = "  Text.length(\"a\")";
        let value_line = "  Text()";
        let type_line = "fn build(value: Result) -> Result {";

        assert_eq!(
            classify_occurrence_namespace(import_line, 2, "Text"),
            "import"
        );
        assert_eq!(
            classify_occurrence_namespace(value_line, 2, "Text"),
            "value"
        );
        assert_eq!(
            classify_occurrence_namespace(type_line, 16, "Result"),
            "type"
        );
        assert_eq!(
            classify_occurrence_namespace("  | Ok(value) -> value", 4, "Ok"),
            "constructor"
        );
        assert_eq!(
            classify_occurrence_namespace("  | Stop -> 0", 4, "Stop"),
            "value"
        );
        assert_eq!(
            classify_occurrence_namespace("  | Signal.Stop -> 0", 11, "Stop"),
            "variant"
        );
        assert!(occurrence_matches_namespace(
            "  Ok(value)",
            2,
            "Ok",
            "constructor"
        ));
        assert_eq!(
            classify_occurrence_namespace("  Ok(value)", 2, "Ok"),
            "value"
        );
        assert!(occurrence_matches_qualifier(import_line, 7, Some("Text")));
        assert!(!occurrence_matches_qualifier(
            "  Other.length(\"a\")",
            8,
            Some("Text")
        ));
    }

    #[test]
    fn reference_scope_limits_local_let_to_block() {
        let content = [
            "fn scoped() -> int {",
            "  item",
            "  if ready {",
            "    let item = 1",
            "    item",
            "  }",
            "  item",
            "}",
        ]
        .join("\n");

        assert_eq!(
            resolve_local_reference_scope(&content, "item", 4, false),
            SyntaxReferenceScope::Local {
                start_line: 3,
                end_line: 5,
            }
        );
        assert_eq!(
            resolve_local_reference_scope(&content, "scoped", 0, true),
            SyntaxReferenceScope::Workspace
        );
    }

    #[test]
    fn reference_scope_limits_pattern_binding_to_arm() {
        let content = [
            "fn decode(input: Option<int>) -> int {",
            "  match input with",
            "  | Some(value) -> value",
            "  | Option.None -> 0",
            "}",
        ]
        .join("\n");

        assert_eq!(
            resolve_local_reference_scope(&content, "value", 2, false),
            SyntaxReferenceScope::Local {
                start_line: 2,
                end_line: 2,
            }
        );
        assert!(function_scope_binds_symbol(&content, 0, 4, "value"));
    }

    #[test]
    fn reference_scope_distinguishes_bindings_and_constructor_names() {
        assert!(pattern_arm_binds_symbol("| Upper -> Upper", "Upper"));
        assert!(pattern_arm_binds_symbol("| packet(値) -> 値", "値"));
        assert!(!pattern_arm_binds_symbol("| packet(値) -> 値", "packet"));
        assert!(!pattern_arm_binds_symbol("| Option.None -> 0", "None"));
        assert!(!pattern_arm_binds_symbol("| Option.None -> 0", "Option"));
    }
}
