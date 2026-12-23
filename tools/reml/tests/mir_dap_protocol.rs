use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

fn write_message(writer: &mut impl Write, value: Value) {
    let payload = value.to_string();
    write!(
        writer,
        "Content-Length: {}\r\n\r\n{}",
        payload.len(),
        payload
    )
    .unwrap();
    writer.flush().unwrap();
}

fn read_message(reader: &mut impl BufRead) -> Value {
    let mut length = None;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length:") {
            length = value.trim().parse::<usize>().ok();
        }
    }
    let mut body = vec![0; length.unwrap()];
    reader.read_exact(&mut body).unwrap();
    serde_json::from_slice(&body).unwrap()
}

#[test]
fn handles_initialize_and_unsupported_requests_without_panicking() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_reml_mir_dap"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());

    write_message(
        &mut stdin,
        json!({"seq":1,"type":"request","command":"initialize","arguments":{}}),
    );
    let response = read_message(&mut stdout);
    assert_eq!(response["success"], true);
    assert_eq!(response["body"]["supportsConfigurationDoneRequest"], true);
    assert_eq!(read_message(&mut stdout)["event"], "initialized");

    write_message(
        &mut stdin,
        json!({"seq":2,"type":"request","command":"mutateMemory","arguments":{}}),
    );
    let response = read_message(&mut stdout);
    assert_eq!(response["success"], false);
    assert!(response["message"]
        .as_str()
        .unwrap()
        .contains("unsupported"));

    let fixture = format!(
        "{}/tests/fixtures/mir-dap-basic.mir.json",
        env!("CARGO_MANIFEST_DIR")
    );
    write_message(
        &mut stdin,
        json!({"seq":3,"type":"request","command":"launch","arguments":{"program":fixture,"args":["hello"]}}),
    );
    assert_eq!(read_message(&mut stdout)["success"], true);
    write_message(
        &mut stdin,
        json!({"seq":4,"type":"request","command":"setBreakpoints","arguments":{"source":{"path":"/workspace/src/main.reml"},"breakpoints":[{"line":2,"condition":"input == [hello]"}]}}),
    );
    let response = read_message(&mut stdout);
    assert_eq!(response["body"]["breakpoints"][0]["verified"], true);
    write_message(
        &mut stdin,
        json!({"seq":5,"type":"request","command":"configurationDone","arguments":{}}),
    );
    let messages = [
        read_message(&mut stdout),
        read_message(&mut stdout),
        read_message(&mut stdout),
    ];
    assert!(messages
        .iter()
        .any(|item| item["request_seq"] == 5 && item["success"] == true));
    assert!(messages
        .iter()
        .any(|item| item["event"] == "stopped" && item["body"]["reason"] == "breakpoint"));

    write_message(
        &mut stdin,
        json!({"seq":6,"type":"request","command":"stackTrace","arguments":{"threadId":1}}),
    );
    let response = read_message(&mut stdout);
    assert_eq!(response["body"]["stackFrames"][0]["line"], 2);
    write_message(
        &mut stdin,
        json!({"seq":7,"type":"request","command":"variables","arguments":{"variablesReference":1}}),
    );
    let response = read_message(&mut stdout);
    assert_eq!(response["body"]["variables"][0]["name"], "input");
    assert!(response["body"]["variables"][0]["value"]
        .as_str()
        .unwrap()
        .contains("hello"));
    let aggregate_reference = response["body"]["variables"][0]["variablesReference"]
        .as_u64()
        .unwrap();
    assert!(aggregate_reference > 0);
    write_message(
        &mut stdin,
        json!({"seq":70,"type":"request","command":"variables","arguments":{"variablesReference":aggregate_reference}}),
    );
    let children = read_message(&mut stdout);
    assert_eq!(children["body"]["variables"][0]["name"], "0");
    assert_eq!(children["body"]["variables"][0]["value"], "hello");
    write_message(
        &mut stdin,
        json!({"seq":8,"type":"request","command":"evaluate","arguments":{"expression":"input","frameId":1}}),
    );
    assert!(read_message(&mut stdout)["body"]["result"]
        .as_str()
        .unwrap()
        .contains("hello"));
    write_message(
        &mut stdin,
        json!({"seq":9,"type":"request","command":"continue","arguments":{"threadId":1}}),
    );
    assert_eq!(read_message(&mut stdout)["success"], true);
    let mut terminated = false;
    for _ in 0..3 {
        if read_message(&mut stdout)["event"] == "terminated" {
            terminated = true;
        }
    }
    assert!(terminated);

    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
fn reverse_debugging_restores_recorded_locals_and_stops_at_external_file_writes() {
    let workspace = tempfile::tempdir().unwrap();
    let program = workspace.path().join("history.reml");
    let target = workspace.path().join("effect.txt");
    std::fs::write(
        &program,
        format!(
            "fn main() -> int = {{\n  let before = 10\n  let _ = std.io.fs.write_atomic(std.path.from_string({}), std.text.utf8.encode(\"executed\"), AtomicWriteDurability.VisibilityOnly)\n  let after = before + 5\n  after\n}}\n",
            serde_json::to_string(&target).unwrap()
        ),
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["debug", "--dap"])
        .current_dir(workspace.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut sequence = 0u64;
    let mut send = |command: &str, arguments: Value| {
        sequence += 1;
        write_message(
            &mut stdin,
            json!({"seq":sequence,"type":"request","command":command,"arguments":arguments}),
        );
        sequence
    };
    let response = |stdout: &mut BufReader<_>, sequence| loop {
        let message = read_message(stdout);
        if message["request_seq"] == sequence {
            return message;
        }
        assert_ne!(
            message["event"], "terminated",
            "停止前に終了しました: {message}"
        );
    };
    let initialize = send("initialize", json!({}));
    assert_eq!(
        response(&mut stdout, initialize)["body"]["supportsStepBack"],
        true
    );
    let launch = send(
        "launch",
        json!({"program":program,"capabilities":["filesystem"],"engineOptions":{"maxTraceEvents":256}}),
    );
    assert_eq!(response(&mut stdout, launch)["success"], true);
    let breakpoint = send(
        "setBreakpoints",
        json!({"source":{"path":program},"breakpoints":[{"line":5}]}),
    );
    assert_eq!(response(&mut stdout, breakpoint)["success"], true);
    let configuration = send("configurationDone", json!({}));
    let mut configured = false;
    let mut stopped = false;
    while !configured || !stopped {
        let message = read_message(&mut stdout);
        if message["request_seq"] == configuration {
            assert_eq!(message["success"], true, "{message}");
            configured = true;
        }
        stopped |= message["event"] == "stopped";
        assert_ne!(message["event"], "terminated");
    }
    assert_eq!(std::fs::read(&target).unwrap(), b"executed");
    std::fs::write(&target, b"changed after stop").unwrap();

    let variable =
        |send: &mut dyn FnMut(&str, Value) -> u64, stdout: &mut BufReader<_>, name: &str| {
            let request = send("evaluate", json!({"expression":name,"frameId":1}));
            response(stdout, request)
        };
    assert_eq!(
        variable(&mut send, &mut stdout, "after")["body"]["result"],
        "15"
    );
    let first = send("stepBack", json!({"threadId":1}));
    assert_eq!(response(&mut stdout, first)["success"], true);
    let next = send("stepIn", json!({"threadId":1}));
    assert_eq!(
        response(&mut stdout, next)["body"]["remlHistoricalStep"],
        true
    );
    let mut moved = 0;
    let mut reason = String::new();
    for _ in 0..32 {
        let step = send("stepBack", json!({"threadId":1}));
        let reply = response(&mut stdout, step);
        if reply["success"] == false {
            reason = reply["message"].as_str().unwrap().to_owned();
            break;
        }
        moved += 1;
    }
    assert!(moved > 0);
    assert!(reason.contains("外部効果の境界") && reason.contains("std.io.fs.write_atomic"));
    assert!(reason.contains(target.to_str().unwrap()));
    assert_eq!(
        variable(&mut send, &mut stdout, "before")["body"]["result"],
        "10"
    );
    assert_eq!(variable(&mut send, &mut stdout, "after")["success"], false);

    let history = send("remlHistory", json!({"firstSequence":0,"count":256}));
    let recorded = response(&mut stdout, history);
    let records = recorded["body"]["records"].as_array().unwrap();
    let effect = records
        .iter()
        .position(|record| record["kind"] == "external_effect")
        .unwrap();
    assert!(records[..effect].iter().any(|record| {
        record["snapshot"]["locals"]
            .as_array()
            .is_some_and(|locals| {
                locals
                    .iter()
                    .any(|local| local["name"] == "before" && local["value"] == "10")
            })
    }));
    assert_eq!(std::fs::read(&target).unwrap(), b"changed after stop");
    send("disconnect", json!({}));
    drop(send);
    drop(stdin);
    assert!(child.wait().unwrap().success());
}
