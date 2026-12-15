mod core;
mod protocol;

use std::cell::RefCell;
use std::io::{self, BufRead, Write};
use std::rc::Rc;
use std::sync::{Mutex, OnceLock};

use anyhow::{Context, Result};
use protocol::{EventEnvelope, RequestEnvelope, ResponseEnvelope};
use serde_json::json;

static LSP_MANAGER: OnceLock<Mutex<core::lsp::LspProcessManager>> = OnceLock::new();
static PROJECT_INDEX: OnceLock<Mutex<core::project_index::ProjectIndexState>> = OnceLock::new();

fn main() -> Result<()> {
    emit_boot_banner()?;

    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut line = String::new();

    loop {
        line.clear();
        let bytes_read = reader.read_line(&mut line)?;
        if bytes_read == 0 {
            break;
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let response = match handle_line(trimmed, &mut stdout) {
            Ok(response) => response,
            Err(error) => ResponseEnvelope::error("invalid-request".to_string(), error.to_string()),
        };

        let encoded = serde_json::to_string(&response)?;
        writeln!(stdout, "{encoded}")?;
        stdout.flush()?;
    }

    Ok(())
}

fn emit_boot_banner() -> Result<()> {
    let ready = ResponseEnvelope::ok(
        "boot".to_string(),
        serde_json::json!({
            "status": "ready"
        }),
    );
    println!("{}", serde_json::to_string(&ready)?);
    Ok(())
}

fn handle_line(line: &str, stdout: &mut impl Write) -> Result<ResponseEnvelope, String> {
    let request: RequestEnvelope = serde_json::from_str(line)
        .context("failed to decode request envelope")
        .map_err(|error| error.to_string())?;

    match request.method.as_str() {
        "health.check" => {
            let health = core::health::health_check();
            let result = serde_json::to_value(health).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "workspace.open" => {
            let path = required_string_param(&request, "path")?;
            let workspace = core::workspace::open(path)?;
            let result = serde_json::to_value(workspace).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "workspace.listTree" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let tree = core::workspace::list_tree(root_path)?;
            let result = serde_json::to_value(tree).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "workspace.listChildren" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let parent_path = required_string_param(&request, "parentPath")?;
            let tree = core::workspace::list_children(root_path, parent_path)?;
            let result = serde_json::to_value(tree).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "workspace.createFile" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let parent_path = required_string_param(&request, "parentPath")?;
            let name = required_string_param(&request, "name")?;
            let created = core::workspace::create_file(root_path, parent_path, name)?;
            let result = serde_json::to_value(created).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "workspace.createDirectory" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let parent_path = required_string_param(&request, "parentPath")?;
            let name = required_string_param(&request, "name")?;
            let created = core::workspace::create_directory(root_path, parent_path, name)?;
            let result = serde_json::to_value(created).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "workspace.deleteEntry" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let target_path = required_string_param(&request, "targetPath")?;
            core::workspace::delete_entry(root_path, target_path)?;
            Ok(ResponseEnvelope::ok(request.id, serde_json::json!({})))
        }
        "workspace.renameEntry" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let target_path = required_string_param(&request, "targetPath")?;
            let new_name = required_string_param(&request, "newName")?;
            let renamed = core::workspace::rename_entry(root_path, target_path, new_name)?;
            let result = serde_json::to_value(renamed).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "workspace.searchFiles" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let query = optional_string_param(&request, "query").unwrap_or("");
            let max_results = optional_usize_param(&request, "maxResults").unwrap_or(120);
            let results = core::workspace::search_files(root_path, query, max_results)?;
            let result = serde_json::to_value(results).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "workspace.searchText" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let query = required_string_param(&request, "query")?;
            let case_sensitive = optional_bool_param(&request, "caseSensitive").unwrap_or(false);
            let whole_word = optional_bool_param(&request, "wholeWord").unwrap_or(false);
            let max_results = optional_usize_param(&request, "maxResults").unwrap_or(120);
            let results = core::workspace::search_text(
                root_path,
                query,
                case_sensitive,
                whole_word,
                max_results,
            )?;
            let result = serde_json::to_value(results).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "projectIndex.build" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let snapshot = with_project_index(|index| index.build(root_path))?;
            let result = serde_json::to_value(snapshot).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "projectIndex.status" => {
            let status = with_project_index(|index| Ok(index.status()))?;
            let result = serde_json::to_value(status).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "projectIndex.benchmark" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let iterations = optional_usize_param(&request, "iterations").unwrap_or(3);
            let benchmark = with_project_index(|index| index.benchmark(root_path, iterations))?;
            let result = serde_json::to_value(benchmark).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "projectIndex.updateFile" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let path = required_string_param(&request, "path")?;
            let content = optional_string_param(&request, "content");
            let update = with_project_index(|index| index.update_file(root_path, path, content))?;
            let result = serde_json::to_value(update).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "projectIndex.removeFile" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let path = required_string_param(&request, "path")?;
            let remove = with_project_index(|index| index.remove_file(root_path, path))?;
            let result = serde_json::to_value(remove).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "projectIndex.benchmarkIncremental" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let path = required_string_param(&request, "path")?;
            let content = required_string_param(&request, "content")?;
            let iterations = optional_usize_param(&request, "iterations").unwrap_or(5);
            let benchmark = with_project_index(|index| {
                index.benchmark_incremental(root_path, path, content, iterations)
            })?;
            let result = serde_json::to_value(benchmark).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "projectIndex.searchSymbols" => {
            let query = optional_string_param(&request, "query").unwrap_or("");
            let max_results = optional_usize_param(&request, "maxResults").unwrap_or(120);
            let results = with_project_index(|index| Ok(index.search_symbols(query, max_results)))?;
            let result = serde_json::to_value(results).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "projectIndex.searchReferences" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let symbol = required_string_param(&request, "symbol")?;
            let max_results = optional_usize_param(&request, "maxResults").unwrap_or(1000);
            let target_path = optional_string_param(&request, "targetPath");
            let target_line = optional_u32_param(&request, "targetLine");
            let target_character = optional_u32_param(&request, "targetCharacter");
            let results = with_project_index(|index| {
                index.search_references(
                    root_path,
                    symbol,
                    max_results,
                    target_path,
                    target_line,
                    target_character,
                )
            })?;
            let result = serde_json::to_value(results).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "projectIndex.renamePreview" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let symbol = required_string_param(&request, "symbol")?;
            let new_name = required_string_param(&request, "newName")?;
            let max_results = optional_usize_param(&request, "maxResults").unwrap_or(1000);
            let target_path = optional_string_param(&request, "targetPath");
            let target_line = optional_u32_param(&request, "targetLine");
            let target_character = optional_u32_param(&request, "targetCharacter");
            let preview = with_project_index(|index| {
                index.rename_preview(
                    root_path,
                    symbol,
                    new_name,
                    max_results,
                    target_path,
                    target_line,
                    target_character,
                )
            })?;
            let result = serde_json::to_value(preview).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "git.status" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let status = core::git::status(root_path)?;
            let result = serde_json::to_value(status).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "git.graph" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let options = request
                .params
                .as_ref()
                .and_then(|params| params.get("options").cloned())
                .map(serde_json::from_value)
                .transpose()
                .map_err(|error| format!("git.graph options が不正です: {error}"))?
                .unwrap_or(core::git::GitGraphOptions {
                    max_count: None,
                    all: None,
                    branch: None,
                    include_remotes: None,
                    include_tags: None,
                });
            let graph = core::git::graph(root_path, options)?;
            let result = serde_json::to_value(graph).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "git.commitFiles" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let commit_hash = required_string_param(&request, "commitHash")?;
            let files = core::git::commit_files(root_path, commit_hash)?;
            let result = serde_json::to_value(files).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "git.commitFileDiff" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let commit_hash = required_string_param(&request, "commitHash")?;
            let path = required_string_param(&request, "path")?;
            let diff = core::git::commit_file_diff(root_path, commit_hash, path)?;
            let result = serde_json::to_value(diff).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "git.diff" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let path = required_string_param(&request, "path")?;
            let staged = request
                .params
                .as_ref()
                .and_then(|params| params.get("staged"))
                .and_then(|value| value.as_bool())
                .unwrap_or(false);
            let diff = core::git::diff(root_path, path, staged)?;
            let result = serde_json::to_value(diff).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "git.showFile" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let path = required_string_param(&request, "path")?;
            let revision = optional_string_param(&request, "revision").unwrap_or("HEAD");
            let content = core::git::show_file(root_path, path, revision)?;
            let result = serde_json::to_value(content).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "git.stage" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let path = required_string_param(&request, "path")?;
            let result = core::git::stage(root_path, path)?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "git.stageAll" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let result = core::git::stage_all(root_path)?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "git.unstage" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let path = required_string_param(&request, "path")?;
            let result = core::git::unstage(root_path, path)?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "git.unstageAll" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let result = core::git::unstage_all(root_path)?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "git.discard" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let path = required_string_param(&request, "path")?;
            let untracked = optional_bool_param(&request, "untracked").unwrap_or(false);
            let result = core::git::discard(root_path, path, untracked)?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "git.applyPatch" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let patch = required_string_param(&request, "patch")?;
            let staged = optional_bool_param(&request, "staged").unwrap_or(false);
            let reverse = optional_bool_param(&request, "reverse").unwrap_or(false);
            let result = core::git::apply_patch(root_path, patch, staged, reverse)?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "git.commit" => {
            let root_path = required_string_param(&request, "rootPath")?;
            let message = required_string_param(&request, "message")?;
            let result = core::git::commit(root_path, message)?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "document.open" => {
            let path = required_string_param(&request, "path")?;
            let document = core::document::open(path)?;
            let result = serde_json::to_value(document).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "document.save" => {
            let path = required_string_param(&request, "path")?;
            let content = required_string_param(&request, "content")?;
            let saved = core::document::save(path, content)?;
            let result = serde_json::to_value(saved).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, result))
        }
        "task.runTests" => {
            let result = core::task::run_tests(
                required_string_param(&request, "targetPath")?,
                optional_string_param(&request, "workingDirectory"),
                optional_bool_param(&request, "compatMain").unwrap_or(false),
                optional_string_param(&request, "testId"),
            );
            match result {
                Ok(summary) => {
                    let value = serde_json::to_value(summary).map_err(|error| error.to_string())?;
                    Ok(ResponseEnvelope::ok(request.id, value))
                }
                Err(error) => Ok(ResponseEnvelope::error(request.id, error)),
            }
        }
        "task.runCheck" => {
            let target_path = required_string_param(&request, "targetPath")?;
            let task_id = request.id.clone();
            let emit_error = Rc::new(RefCell::new(None::<String>));
            let stdout_cell = Rc::new(RefCell::new(&mut *stdout));
            let emit_error_for_output = Rc::clone(&emit_error);
            let stdout_for_output = Rc::clone(&stdout_cell);
            let task_id_for_output = task_id.clone();
            let mut emit =
                move |output_channel: &str, stream_channel: &str, phase: &str, line: &str| {
                    if emit_error_for_output.borrow().is_some() {
                        return;
                    }
                    let mut stdout = stdout_for_output.borrow_mut();
                    if let Err(error) = emit_task_event(
                        &mut **stdout,
                        &task_id_for_output,
                        "check",
                        output_channel,
                        stream_channel,
                        phase,
                        line.to_string(),
                    ) {
                        *emit_error_for_output.borrow_mut() = Some(error);
                    }
                };
            let emit_error_for_process = Rc::clone(&emit_error);
            let stdout_for_process = Rc::clone(&stdout_cell);
            let task_id_for_process = task_id.clone();
            let target_path_for_process = target_path.to_string();
            let mut emit_process = move |event: core::task::TaskProcessEvent| {
                if emit_error_for_process.borrow().is_some() {
                    return;
                }
                let mut stdout = stdout_for_process.borrow_mut();
                if let Err(error) = emit_task_process_event(
                    &mut **stdout,
                    &task_id_for_process,
                    "check",
                    &target_path_for_process,
                    event,
                ) {
                    *emit_error_for_process.borrow_mut() = Some(error);
                }
            };
            let result =
                core::task::run_check_with_events(target_path, &mut emit, &mut emit_process)?;
            if let Some(error) = emit_error.borrow_mut().take() {
                return Err(error);
            }
            let mut value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            if let Some(object) = value.as_object_mut() {
                object.insert("runId".to_string(), serde_json::Value::String(task_id));
            }
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "task.engineInspect" => {
            let task_id = request.id.clone();
            let emit_error = Rc::new(RefCell::new(None::<String>));
            let stdout_cell = Rc::new(RefCell::new(&mut *stdout));
            let emit_error_for_output = Rc::clone(&emit_error);
            let stdout_for_output = Rc::clone(&stdout_cell);
            let task_id_for_output = task_id.clone();
            let mut emit =
                move |output_channel: &str, stream_channel: &str, phase: &str, line: &str| {
                    if emit_error_for_output.borrow().is_some() {
                        return;
                    }
                    let mut stdout = stdout_for_output.borrow_mut();
                    if let Err(error) = emit_task_event(
                        &mut **stdout,
                        &task_id_for_output,
                        "system",
                        output_channel,
                        stream_channel,
                        phase,
                        line.to_string(),
                    ) {
                        *emit_error_for_output.borrow_mut() = Some(error);
                    }
                };
            let emit_error_for_process = Rc::clone(&emit_error);
            let stdout_for_process = Rc::clone(&stdout_cell);
            let task_id_for_process = task_id.clone();
            let mut emit_process = move |event: core::task::TaskProcessEvent| {
                if emit_error_for_process.borrow().is_some() {
                    return;
                }
                let mut stdout = stdout_for_process.borrow_mut();
                if let Err(error) = emit_task_process_event(
                    &mut **stdout,
                    &task_id_for_process,
                    "system",
                    "engine-inspect",
                    event,
                ) {
                    *emit_error_for_process.borrow_mut() = Some(error);
                }
            };
            let result = core::task::inspect_execution_engines(&mut emit, &mut emit_process)?;
            if let Some(error) = emit_error.borrow_mut().take() {
                return Err(error);
            }
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "task.execute" => {
            let target_path = required_string_param(&request, "targetPath")?;
            let options = request
                .params
                .as_ref()
                .and_then(|params| params.get("options"))
                .cloned()
                .map(serde_json::from_value::<core::task::CanonicalExecutionOptions>)
                .transpose()
                .map_err(|error| format!("canonical execution options が不正です: {error}"))?
                .ok_or_else(|| "canonical execution options が必要です".to_string())?;
            let task_id = request.id.clone();
            let emit_error = Rc::new(RefCell::new(None::<String>));
            let stdout_cell = Rc::new(RefCell::new(&mut *stdout));
            let emit_error_for_output = Rc::clone(&emit_error);
            let stdout_for_output = Rc::clone(&stdout_cell);
            let task_id_for_output = task_id.clone();
            let mut emit =
                move |output_channel: &str, stream_channel: &str, phase: &str, line: &str| {
                    if emit_error_for_output.borrow().is_some() {
                        return;
                    }
                    let mut stdout = stdout_for_output.borrow_mut();
                    if let Err(error) = emit_task_event(
                        &mut **stdout,
                        &task_id_for_output,
                        "run",
                        output_channel,
                        stream_channel,
                        phase,
                        line.to_string(),
                    ) {
                        *emit_error_for_output.borrow_mut() = Some(error);
                    }
                };
            let emit_error_for_process = Rc::clone(&emit_error);
            let stdout_for_process = Rc::clone(&stdout_cell);
            let task_id_for_process = task_id.clone();
            let target_path_for_process = target_path.to_string();
            let mut emit_process = move |event: core::task::TaskProcessEvent| {
                if emit_error_for_process.borrow().is_some() {
                    return;
                }
                let mut stdout = stdout_for_process.borrow_mut();
                if let Err(error) = emit_task_process_event(
                    &mut **stdout,
                    &task_id_for_process,
                    "run",
                    &target_path_for_process,
                    event,
                ) {
                    *emit_error_for_process.borrow_mut() = Some(error);
                }
            };
            let result = core::task::execute_canonical_with_events(
                target_path,
                &options,
                &mut emit,
                &mut emit_process,
            )?;
            if let Some(error) = emit_error.borrow_mut().take() {
                return Err(error);
            }
            let mut value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            if let Some(object) = value.as_object_mut() {
                object.insert("runId".to_string(), serde_json::Value::String(task_id));
            }
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "task.buildRun" => {
            let target_path = required_string_param(&request, "targetPath")?;
            let options = request
                .params
                .as_ref()
                .and_then(|params| params.get("options"))
                .cloned()
                .map(serde_json::from_value::<core::task::RunConfigurationOptions>)
                .transpose()
                .map_err(|error| format!("run configuration options が不正です: {error}"))?
                .unwrap_or_default();
            let task_id = request.id.clone();
            let emit_error = Rc::new(RefCell::new(None::<String>));
            let stdout_cell = Rc::new(RefCell::new(&mut *stdout));
            let emit_error_for_output = Rc::clone(&emit_error);
            let stdout_for_output = Rc::clone(&stdout_cell);
            let task_id_for_output = task_id.clone();
            let mut emit =
                move |output_channel: &str, stream_channel: &str, phase: &str, line: &str| {
                    if emit_error_for_output.borrow().is_some() {
                        return;
                    }
                    let task_kind = if output_channel == "run" {
                        "run"
                    } else {
                        "build"
                    };
                    let mut stdout = stdout_for_output.borrow_mut();
                    if let Err(error) = emit_task_event(
                        &mut **stdout,
                        &task_id_for_output,
                        task_kind,
                        output_channel,
                        stream_channel,
                        phase,
                        line.to_string(),
                    ) {
                        *emit_error_for_output.borrow_mut() = Some(error);
                    }
                };
            let emit_error_for_process = Rc::clone(&emit_error);
            let stdout_for_process = Rc::clone(&stdout_cell);
            let task_id_for_process = task_id.clone();
            let target_path_for_process = target_path.to_string();
            let mut emit_process = move |event: core::task::TaskProcessEvent| {
                if emit_error_for_process.borrow().is_some() {
                    return;
                }
                let task_kind = match &event {
                    core::task::TaskProcessEvent::Started { stage, .. }
                    | core::task::TaskProcessEvent::Exited { stage, .. } => {
                        if stage == "run" {
                            "run"
                        } else {
                            "build"
                        }
                    }
                };
                let mut stdout = stdout_for_process.borrow_mut();
                if let Err(error) = emit_task_process_event(
                    &mut **stdout,
                    &task_id_for_process,
                    task_kind,
                    &target_path_for_process,
                    event,
                ) {
                    *emit_error_for_process.borrow_mut() = Some(error);
                }
            };
            let result = core::task::build_and_run_with_options_and_events(
                target_path,
                &options,
                &mut emit,
                &mut emit_process,
            )?;
            if let Some(error) = emit_error.borrow_mut().take() {
                return Err(error);
            }
            let mut value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            if let Some(object) = value.as_object_mut() {
                object.insert("runId".to_string(), serde_json::Value::String(task_id));
            }
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "task.debugBuild" => {
            let target_path = required_string_param(&request, "targetPath")?;
            let options = request
                .params
                .as_ref()
                .and_then(|params| params.get("options"))
                .cloned()
                .map(serde_json::from_value::<core::task::DebugBuildOptions>)
                .transpose()
                .map_err(|error| format!("debug build options が不正です: {error}"))?
                .unwrap_or_default();
            let task_id = request.id.clone();
            let emit_error = Rc::new(RefCell::new(None::<String>));
            let stdout_cell = Rc::new(RefCell::new(&mut *stdout));
            let emit_error_for_output = Rc::clone(&emit_error);
            let stdout_for_output = Rc::clone(&stdout_cell);
            let task_id_for_output = task_id.clone();
            let mut emit =
                move |output_channel: &str, stream_channel: &str, phase: &str, line: &str| {
                    if emit_error_for_output.borrow().is_some() {
                        return;
                    }
                    let mut stdout = stdout_for_output.borrow_mut();
                    if let Err(error) = emit_task_event(
                        &mut **stdout,
                        &task_id_for_output,
                        "build",
                        output_channel,
                        stream_channel,
                        phase,
                        line.to_string(),
                    ) {
                        *emit_error_for_output.borrow_mut() = Some(error);
                    }
                };
            let emit_error_for_process = Rc::clone(&emit_error);
            let stdout_for_process = Rc::clone(&stdout_cell);
            let task_id_for_process = task_id.clone();
            let target_path_for_process = target_path.to_string();
            let mut emit_process = move |event: core::task::TaskProcessEvent| {
                if emit_error_for_process.borrow().is_some() {
                    return;
                }
                let mut stdout = stdout_for_process.borrow_mut();
                if let Err(error) = emit_task_process_event(
                    &mut **stdout,
                    &task_id_for_process,
                    "build",
                    &target_path_for_process,
                    event,
                ) {
                    *emit_error_for_process.borrow_mut() = Some(error);
                }
            };
            let result = core::task::debug_build_with_options_and_events(
                target_path,
                &options,
                &mut emit,
                &mut emit_process,
            )?;
            if let Some(error) = emit_error.borrow_mut().take() {
                return Err(error);
            }
            let mut value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            if let Some(object) = value.as_object_mut() {
                object.insert("runId".to_string(), serde_json::Value::String(task_id));
            }
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.start" => {
            let workspace_root = required_string_param(&request, "workspaceRoot")?;
            let result = with_lsp_manager(|manager| manager.start(workspace_root))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.stop" => {
            let result = with_lsp_manager(|manager| manager.stop())?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.state" => {
            let result = with_lsp_manager(|manager| manager.state())?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.notifyDidOpen" => {
            let path = required_string_param(&request, "path")?;
            let content = required_string_param(&request, "content")?;
            let language_id = optional_string_param(&request, "languageId").unwrap_or("reml");
            let result =
                with_lsp_manager(|manager| manager.notify_did_open(path, content, language_id))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.notifyDidChange" => {
            let path = required_string_param(&request, "path")?;
            let content = required_string_param(&request, "content")?;
            let result = with_lsp_manager(|manager| manager.notify_did_change(path, content))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.notifyDidSave" => {
            let path = required_string_param(&request, "path")?;
            let content = optional_string_param(&request, "content");
            let result = with_lsp_manager(|manager| manager.notify_did_save(path, content))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.notifyDidClose" => {
            let path = required_string_param(&request, "path")?;
            let result = with_lsp_manager(|manager| manager.notify_did_close(path))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.drainDiagnostics" => {
            let result = with_lsp_manager(|manager| Ok(manager.drain_diagnostics()))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.requestHover" => {
            let path = required_string_param(&request, "path")?;
            let line = required_u32_param(&request, "line")?;
            let character = required_u32_param(&request, "character")?;
            let result = with_lsp_manager(|manager| manager.request_hover(path, line, character))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.requestDefinition" => {
            let path = required_string_param(&request, "path")?;
            let line = required_u32_param(&request, "line")?;
            let character = required_u32_param(&request, "character")?;
            let result =
                with_lsp_manager(|manager| manager.request_definition(path, line, character))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.requestReferences" => {
            let path = required_string_param(&request, "path")?;
            let line = required_u32_param(&request, "line")?;
            let character = required_u32_param(&request, "character")?;
            let result =
                with_lsp_manager(|manager| manager.request_references(path, line, character))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.requestDocumentSymbols" => {
            let path = required_string_param(&request, "path")?;
            let result = with_lsp_manager(|manager| manager.request_document_symbols(path))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.requestRename" => {
            let path = required_string_param(&request, "path")?;
            let line = required_u32_param(&request, "line")?;
            let character = required_u32_param(&request, "character")?;
            let new_name = required_string_param(&request, "newName")?;
            let result = with_lsp_manager(|manager| {
                manager.request_rename(path, line, character, new_name)
            })?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.requestFormatting" => {
            let path = required_string_param(&request, "path")?;
            let result = with_lsp_manager(|manager| manager.request_formatting(path))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.requestRangeFormatting" => {
            let path = required_string_param(&request, "path")?;
            let start_line = required_u32_param(&request, "startLine")?;
            let start_character = required_u32_param(&request, "startCharacter")?;
            let end_line = required_u32_param(&request, "endLine")?;
            let end_character = required_u32_param(&request, "endCharacter")?;
            let result = with_lsp_manager(|manager| {
                manager.request_range_formatting(
                    path,
                    start_line,
                    start_character,
                    end_line,
                    end_character,
                )
            })?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.requestCodeActions" => {
            let path = required_string_param(&request, "path")?;
            let line = required_u32_param(&request, "line")?;
            let character = required_u32_param(&request, "character")?;
            let result =
                with_lsp_manager(|manager| manager.request_code_actions(path, line, character))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.requestCommandDryRun" => {
            let command = required_string_param(&request, "command")?;
            let arguments = request
                .params
                .as_ref()
                .and_then(|params| params.get("arguments"))
                .cloned()
                .unwrap_or_else(|| json!([]));
            let result =
                with_lsp_manager(|manager| manager.request_command_dry_run(command, arguments))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.requestCompletion" => {
            let path = required_string_param(&request, "path")?;
            let line = required_u32_param(&request, "line")?;
            let character = required_u32_param(&request, "character")?;
            let result =
                with_lsp_manager(|manager| manager.request_completion(path, line, character))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.requestSignatureHelp" => {
            let path = required_string_param(&request, "path")?;
            let line = required_u32_param(&request, "line")?;
            let character = required_u32_param(&request, "character")?;
            let result =
                with_lsp_manager(|manager| manager.request_signature_help(path, line, character))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.requestInlayHints" => {
            let path = required_string_param(&request, "path")?;
            let result = with_lsp_manager(|manager| manager.request_inlay_hints(path))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.requestSemanticTokens" => {
            let path = required_string_param(&request, "path")?;
            let result = with_lsp_manager(|manager| manager.request_semantic_tokens(path))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.requestWorkspaceSymbols" => {
            let query = optional_string_param(&request, "query").unwrap_or("");
            let result = with_lsp_manager(|manager| manager.request_workspace_symbols(query))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        "lsp.requestExecuteCommand" => {
            let command = required_string_param(&request, "command")?;
            let arguments = request
                .params
                .as_ref()
                .and_then(|params| params.get("arguments"))
                .cloned()
                .unwrap_or_else(|| serde_json::json!([]));
            let result =
                with_lsp_manager(|manager| manager.request_execute_command(command, arguments))?;
            let value = serde_json::to_value(result).map_err(|error| error.to_string())?;
            Ok(ResponseEnvelope::ok(request.id, value))
        }
        _ => Ok(ResponseEnvelope::error(
            request.id,
            format!("unknown method: {}", request.method),
        )),
    }
}

fn required_string_param<'a>(request: &'a RequestEnvelope, key: &str) -> Result<&'a str, String> {
    let params = request
        .params
        .as_ref()
        .ok_or_else(|| format!("missing params for method: {}", request.method))?;
    params
        .get(key)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| {
            format!(
                "missing string param `{key}` for method: {}",
                request.method
            )
        })
}

fn optional_string_param<'a>(request: &'a RequestEnvelope, key: &str) -> Option<&'a str> {
    request
        .params
        .as_ref()
        .and_then(|params| params.get(key))
        .and_then(serde_json::Value::as_str)
}

fn optional_bool_param(request: &RequestEnvelope, key: &str) -> Option<bool> {
    request
        .params
        .as_ref()
        .and_then(|params| params.get(key))
        .and_then(serde_json::Value::as_bool)
}

fn optional_usize_param(request: &RequestEnvelope, key: &str) -> Option<usize> {
    request
        .params
        .as_ref()
        .and_then(|params| params.get(key))
        .and_then(serde_json::Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
}

fn optional_u32_param(request: &RequestEnvelope, key: &str) -> Option<u32> {
    request
        .params
        .as_ref()
        .and_then(|params| params.get(key))
        .and_then(serde_json::Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
}

fn required_u32_param(request: &RequestEnvelope, key: &str) -> Result<u32, String> {
    let params = request
        .params
        .as_ref()
        .ok_or_else(|| format!("missing params for method: {}", request.method))?;
    let value = params
        .get(key)
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| {
            format!(
                "missing integer param `{key}` for method: {}",
                request.method
            )
        })?;
    u32::try_from(value).map_err(|_| format!("param `{key}` is out of range for u32"))
}

fn emit_task_event(
    stdout: &mut impl Write,
    task_id: &str,
    task_kind: &str,
    output_channel: &str,
    stream_channel: &str,
    phase: &str,
    line: String,
) -> Result<(), String> {
    let payload = serde_json::json!({
        "taskId": task_id,
        "taskKind": task_kind,
        "outputChannel": output_channel,
        "streamChannel": stream_channel,
        "phase": phase,
        "line": line,
        "timestampUnixMs": timestamp_unix_ms(),
    });
    let event = EventEnvelope::new("task.event", payload);
    let encoded = serde_json::to_string(&event).map_err(|error| error.to_string())?;
    writeln!(stdout, "{encoded}").map_err(|error| error.to_string())?;
    stdout.flush().map_err(|error| error.to_string())
}

fn emit_task_process_event(
    stdout: &mut impl Write,
    task_id: &str,
    task_kind: &str,
    target_path: &str,
    event: core::task::TaskProcessEvent,
) -> Result<(), String> {
    let payload = match event {
        core::task::TaskProcessEvent::Started {
            stage,
            pid,
            command,
            args,
        } => serde_json::json!({
            "taskId": task_id,
            "taskKind": task_kind,
            "stage": stage,
            "pid": pid,
            "targetPath": target_path,
            "command": command,
            "args": args,
            "timestampUnixMs": timestamp_unix_ms(),
        }),
        core::task::TaskProcessEvent::Exited {
            stage,
            pid,
            exit_code,
            success,
        } => serde_json::json!({
            "taskId": task_id,
            "taskKind": task_kind,
            "stage": stage,
            "pid": pid,
            "targetPath": target_path,
            "exitCode": exit_code,
            "success": success,
            "timestampUnixMs": timestamp_unix_ms(),
        }),
    };
    let event_name = if payload.get("command").is_some() {
        "task.processStarted"
    } else {
        "task.processExited"
    };
    let event = EventEnvelope::new(event_name, payload);
    let encoded = serde_json::to_string(&event).map_err(|error| error.to_string())?;
    writeln!(stdout, "{encoded}").map_err(|error| error.to_string())?;
    stdout.flush().map_err(|error| error.to_string())
}

fn timestamp_unix_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

fn with_lsp_manager<T>(
    operation: impl FnOnce(&mut core::lsp::LspProcessManager) -> Result<T, String>,
) -> Result<T, String> {
    let manager = LSP_MANAGER.get_or_init(|| Mutex::new(core::lsp::LspProcessManager::default()));
    let mut manager = manager
        .lock()
        .map_err(|_| "LSP プロセス管理状態のロック取得に失敗しました。".to_string())?;
    operation(&mut manager)
}

fn with_project_index<T>(
    operation: impl FnOnce(&mut core::project_index::ProjectIndexState) -> Result<T, String>,
) -> Result<T, String> {
    let index =
        PROJECT_INDEX.get_or_init(|| Mutex::new(core::project_index::ProjectIndexState::default()));
    let mut index = index
        .lock()
        .map_err(|_| "Project Index 状態のロック取得に失敗しました。".to_string())?;
    operation(&mut index)
}
