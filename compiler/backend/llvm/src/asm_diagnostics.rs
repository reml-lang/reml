//! Leads the assembler's errors about inline assembly back to the source.
//!
//! LLVM keeps the numbers in `!srcloc` with an assembly statement, through inlining, and prints
//! the one that belongs to the failing line. Each number here holds a source file and an offset.
use reml_mir::{MirDebugInfo, MirDebugLocation};

/// An error in one line of an `asm` template.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AsmError {
    /// The source file.
    pub file: String,
    /// The line, from 1.
    pub line: u32,
    /// The column of the instruction in bytes, from 1.
    pub column: u32,
    /// What the assembler reported.
    pub message: String,
    /// The instruction after operands were filled in, if the assembler printed it.
    pub instruction: Option<String>,
}

pub(crate) fn line_marks(location: &MirDebugLocation) -> Vec<u64> {
    let file = u64::from(location.source.file_id) << 32;
    location
        .asm_lines
        .iter()
        .map(|offset| file | u64::from(*offset))
        .collect()
}

/// Splits tool output into the errors that carry a mark and the remaining text.
///
/// One statement can be assembled many times after inlining, so equal errors are given once.
pub fn read_errors(output: &str, debug: &MirDebugInfo) -> (Vec<AsmError>, String) {
    let mut errors: Vec<AsmError> = Vec::new();
    let mut rest = String::new();
    // The lines of an error, held until the mark that follows them.
    let mut pending: Vec<&str> = Vec::new();
    let flush = |pending: &mut Vec<&str>, rest: &mut String| {
        for line in pending.drain(..) {
            rest.push_str(line);
            rest.push('\n');
        }
    };
    for line in output.lines() {
        if line.starts_with("<inline asm>:") {
            flush(&mut pending, &mut rest);
            pending.push(line);
            continue;
        }
        let error = if let Some(mark) = line.strip_prefix("note: !srcloc = ") {
            pending.first().and_then(|head| {
                let (_, message) = head.split_once(": error: ")?;
                let instruction = pending.get(1).map(|line| line.trim().to_string());
                locate(mark, message, instruction, debug)
            })
        } else {
            line.split_once("error: ")
                .and_then(|(_, message)| message.rsplit_once(" at line "))
                .and_then(|(message, mark)| locate(mark, message, None, debug))
        };
        match error {
            Some(error) => {
                pending.clear();
                let known = errors.iter().any(|known| {
                    (&known.file, known.line, known.column, &known.message)
                        == (&error.file, error.line, error.column, &error.message)
                });
                if !known {
                    errors.push(error);
                }
            }
            None if pending.is_empty() => {
                rest.push_str(line);
                rest.push('\n');
            }
            None => pending.push(line),
        }
    }
    flush(&mut pending, &mut rest);
    (errors, rest)
}

fn locate(
    mark: &str,
    message: &str,
    instruction: Option<String>,
    debug: &MirDebugInfo,
) -> Option<AsmError> {
    let mark: u64 = mark.trim().parse().ok()?;
    let (file, offset) = ((mark >> 32) as u32, mark as u32);
    let source = debug.sources.iter().find(|source| source.id == file)?;
    let line = source.line_starts.partition_point(|start| *start <= offset);
    let start = source.line_starts.get(line.checked_sub(1)?)?;
    Some(AsmError {
        file: source
            .workspace_relative_path
            .as_ref()
            .unwrap_or(&source.path)
            .clone(),
        line: line as u32,
        column: offset - start + 1,
        message: message.to_string(),
        instruction,
    })
}

#[cfg(test)]
mod tests {
    use super::read_errors;
    use reml_mir::{MirDebugInfo, MirDebugSource};

    #[test]
    fn marked_errors_are_located_once() {
        let debug = MirDebugInfo {
            schema_version: String::new(),
            sources: vec![MirDebugSource {
                id: 2,
                path: "a.reml".into(),
                workspace_relative_path: None,
                line_starts: vec![0, 10, 20],
            }],
            functions: Vec::new(),
            locations: Vec::new(),
        };
        let mark = |offset: u64| (2 << 32) | offset;
        let repeated = format!(
            "<inline asm>:2:2: error: bad name\n bogus x1\n ^\nnote: !srcloc = {}\n",
            mark(14)
        );
        let output = format!(
            "{repeated}{}error: no registers at line {}\n\
             <inline asm>:1:1: error: unmarked\n nop\nother error at line 3\n",
            repeated.replace("x1", "x2"),
            mark(20),
        );
        let (errors, rest) = read_errors(&output, &debug);
        let errors: Vec<_> = errors
            .iter()
            .map(|error| {
                let instruction = error.instruction.as_deref();
                (
                    error.line,
                    error.column,
                    error.message.as_str(),
                    instruction,
                )
            })
            .collect();
        assert_eq!(
            errors,
            [
                (2, 5, "bad name", Some("bogus x1")),
                (3, 1, "no registers", None)
            ]
        );
        assert_eq!(
            rest,
            "<inline asm>:1:1: error: unmarked\n nop\nother error at line 3\n"
        );
    }
}
