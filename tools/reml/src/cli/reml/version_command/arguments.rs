//! Reuse the common option parser with the original index and unknown rejection.
use super::super::{parse_common_option, take_value, CliGlobalOptions, ExecutionEngineId};
use reml_contracts::cli::CanonicalTarget;
use std::path::PathBuf;

pub(super) struct UnicodeSelection {
    pub engine: ExecutionEngineId,
    pub target: CanonicalTarget,
    pub project: Option<PathBuf>,
}

pub(super) fn parse(args: &[String]) -> (CliGlobalOptions, Option<UnicodeSelection>) {
    let mut common = CliGlobalOptions::default();
    let mut unicode = false;
    let mut engine = None;
    let mut target = None;
    let mut project = None;
    let mut index = 0;
    while index < args.len() {
        let option = args[index].as_str();
        match option {
            "--unicode" => unicode = true,
            "--project" => {
                let value = take_value(args, &mut index, option)
                    .unwrap_or_else(|error| fail("cli.option.value_missing", &error));
                project = Some(PathBuf::from(value));
            }
            "--engine" | "--target" => {
                let value = take_value(args, &mut index, option)
                    .unwrap_or_else(|error| fail("cli.option.value_missing", &error));
                if option == "--engine" {
                    engine = Some(match value.as_str() {
                        "mir" => ExecutionEngineId::Mir,
                        "aot" => ExecutionEngineId::Aot,
                        "llvm_jit" => ExecutionEngineId::LlvmJit,
                        "cranelift_jit" => ExecutionEngineId::CraneliftJit,
                        _ => fail("cli.option.engine_invalid", &value),
                    });
                } else {
                    target = Some(
                        CanonicalTarget::parse(&value).unwrap_or_else(|code| fail(code, &value)),
                    );
                }
            }
            _ if parse_common_option(args, &mut index, &mut common) => {}
            _ => fail("cli.option.unknown", option),
        }
        index += 1;
    }
    if !unicode && (engine.is_some() || target.is_some() || project.is_some()) {
        fail(
            "cli.version.unicode_required",
            "--engine / --target / --project",
        );
    }
    let target = target.unwrap_or(CanonicalTarget::Native);
    let engine = engine.unwrap_or(if target == CanonicalTarget::Native {
        ExecutionEngineId::Mir
    } else {
        ExecutionEngineId::Aot
    });
    if target != CanonicalTarget::Native && engine != ExecutionEngineId::Aot {
        fail("cli.version.unicode_target_unsupported", target.as_str());
    }
    (
        common,
        unicode.then_some(UnicodeSelection {
            engine,
            target,
            project,
        }),
    )
}

fn fail(code: &str, detail: &str) -> ! {
    eprintln!("{code}: {detail}");
    std::process::exit(2);
}
