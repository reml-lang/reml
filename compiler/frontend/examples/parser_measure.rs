use reml_frontend::parser::ParserDriver;
use reml_runtime::parse::{combinator::space, identifier_value, lexeme, run_shared, symbol};
use reml_runtime::run_config::RunConfig;
use serde_json::json;
use std::error::Error;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

struct Rss {
    resident: u64,
    high_water: u64,
}

#[cfg(target_os = "macos")]
#[allow(deprecated)]
fn rss() -> Result<Rss, Box<dyn Error>> {
    use std::mem::MaybeUninit;

    let mut info = MaybeUninit::<libc::mach_task_basic_info>::uninit();
    let mut words = libc::MACH_TASK_BASIC_INFO_COUNT;
    // SAFETY: The buffer and its word count match MACH_TASK_BASIC_INFO.
    let status = unsafe {
        libc::task_info(
            libc::mach_task_self_,
            libc::MACH_TASK_BASIC_INFO,
            info.as_mut_ptr().cast(),
            &mut words,
        )
    };
    if status != libc::KERN_SUCCESS || words != libc::MACH_TASK_BASIC_INFO_COUNT {
        return Err(format!("task_info の取得に失敗しました ({status}, {words})").into());
    }
    // SAFETY: A successful call with the original word count fills the buffer.
    let info = unsafe { info.assume_init() };
    Ok(Rss {
        resident: info.resident_size,
        high_water: info.resident_size_max,
    })
}

#[cfg(target_os = "linux")]
fn rss() -> Result<Rss, Box<dyn Error>> {
    let status = std::fs::read_to_string("/proc/self/status")?;
    let read_kib = |field| -> Result<u64, Box<dyn Error>> {
        let value = status
            .lines()
            .find_map(|line| line.strip_prefix(field))
            .and_then(|value| value.split_whitespace().next())
            .ok_or("RSS が取得できません")?;
        Ok(value.parse::<u64>()? * 1024)
    };
    Ok(Rss {
        resident: read_kib("VmRSS:")?,
        high_water: read_kib("VmHWM:")?,
    })
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn rss() -> Result<Rss, Box<dyn Error>> {
    Err("RSS の取得は macOS と Linux に対応しています".into())
}

fn measure<T>(
    input_bytes: usize,
    parse: impl FnOnce() -> T,
    summarize: impl FnOnce(T) -> (Option<usize>, usize),
) -> Result<serde_json::Value, Box<dyn Error>> {
    let before = rss()?;
    let started = Instant::now();
    let result = black_box(parse());
    let elapsed_ns = started.elapsed().as_nanos() as u64;
    let after = rss()?;

    let lower = after.resident.saturating_sub(before.resident);
    let upper = after
        .high_water
        .max(after.resident)
        .saturating_sub(before.resident);
    let lower = if after.high_water > before.high_water {
        upper
    } else {
        lower
    };
    let (parsed_items, diagnostics) = summarize(result);

    Ok(json!({
        "input_bytes": input_bytes,
        "elapsed_ns": elapsed_ns,
        "initial_rss_bytes": before.resident,
        "initial_high_water_bytes": before.high_water,
        "final_rss_bytes": after.resident,
        "final_high_water_bytes": after.high_water,
        "additional_peak_rss_lower_bytes": lower,
        "additional_peak_rss_upper_bytes": upper,
        "parsed_items": parsed_items,
        "diagnostics": diagnostics,
    }))
}

fn main() -> Result<(), Box<dyn Error>> {
    let [mode, path]: [String; 2] = std::env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "使い方: parser_measure <reml|dsl> <入力ファイル>")?;
    let input = std::fs::read_to_string(path)?;
    let bytes = input.len();
    let sample = match mode.as_str() {
        "reml" => measure(
            bytes,
            || ParserDriver::parse(&input),
            |result| {
                (
                    result.value.map(|module| module.functions.len()),
                    result.diagnostics.len(),
                )
            },
        )?,
        "dsl" => {
            let input = Arc::<str>::from(input);
            let config = RunConfig {
                require_eof: true,
                packrat: false,
                ..RunConfig::default()
            };
            let whitespace = space();
            let identifier = lexeme(Some(whitespace.clone()), identifier_value());
            let assignment = identifier
                .clone()
                .skip_r(symbol(Some(whitespace.clone()), "="))
                .then(identifier)
                .skip_r(symbol(Some(whitespace), ";"));
            let parser = assignment.many1();
            measure(
                bytes,
                || run_shared(&parser, Arc::clone(&input), &config),
                |result| {
                    (
                        result.value.map(|items| items.len()),
                        result.diagnostics.len(),
                    )
                },
            )?
        }
        _ => return Err("モードには reml または dsl を指定してください".into()),
    };
    println!("{sample}");
    Ok(())
}
