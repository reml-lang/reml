//! `reml-gltf` が glTF を読み、壊れた入力を失敗として返すことを、公開 CLI で確かめる。
//! ファイルの読み取りと base64 は MIR にないので、AOT だけを使う。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]
use base64::Engine;
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

/// 三角形1つの位置・法線・u16 の添字。
fn body() -> Vec<u8> {
    let points = [0f32, 0., 0., 1., 0., 0., 0., 1., 0.];
    let normals = [0f32, 0., 1., 0., 0., 1., 0., 0., 1.];
    let floats = points.into_iter().chain(normals);
    floats
        .flat_map(f32::to_le_bytes)
        .chain([0u16, 1, 2].into_iter().flat_map(u16::to_le_bytes))
        .collect()
}

fn document() -> Value {
    let data = base64::engine::general_purpose::STANDARD.encode(body());
    json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0, 2]}],
        "nodes": [
            {"mesh": 0, "translation": [1, 2, 3], "scale": [2, 2, 2], "children": [1]},
            {"mesh": 0, "matrix": [1,0,0,0, 0,1,0,0, 0,0,1,0, 5,0,0,1]},
            {"mesh": 0, "rotation": [0, 0, 0.70710678, 0.70710678]}
        ],
        "meshes": [{"primitives": [
            {"attributes": {"POSITION": 0, "NORMAL": 1}, "indices": 2, "material": 0}
        ]}],
        "materials": [{"pbrMetallicRoughness": {"baseColorFactor": [1, 0.2140411, 0, 1]}}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
            {"bufferView": 0, "byteOffset": 36, "componentType": 5126, "count": 3, "type": "VEC3"},
            {"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteLength": 72},
            {"buffer": 0, "byteOffset": 72, "byteLength": 6}
        ],
        "buffers": [{"byteLength": 78, "uri": format!("data:application/octet-stream;base64,{data}")}]
    })
}

/// 本体を後ろに付けた `.glb` にする。
fn packed(mut document: Value) -> Vec<u8> {
    let chunk = |kind: &[u8], body: &[u8], pad: u8| {
        let mut body = body.to_vec();
        body.resize(body.len().next_multiple_of(4), pad);
        [&(body.len() as u32).to_le_bytes()[..], kind, &body].concat()
    };
    document["buffers"][0].as_object_mut().unwrap().remove("uri");
    let chunks = [
        chunk(b"JSON", &serde_json::to_vec(&document).unwrap(), b' '),
        chunk(b"BIN\0", &body(), 0),
    ]
    .concat();
    let head = [2, chunks.len() as u32 + 12].map(u32::to_le_bytes).concat();
    [&b"glTF"[..], &head, &chunks].concat()
}

fn change(edits: &[(&str, Option<Value>)]) -> Value {
    let mut document = document();
    for (path, value) in edits {
        let (parent, name) = path.rsplit_once('/').unwrap();
        let name: &str = name;
        match (document.pointer_mut(parent).unwrap(), value) {
            (Value::Array(items), Some(value)) => {
                items[name.parse::<usize>().unwrap()] = value.clone();
            }
            (object, Some(value)) => object[name] = value.clone(),
            (object, None) => {
                object.as_object_mut().unwrap().remove(name);
            }
        }
    }
    document
}

const MAIN: &str = include_str!("fixtures/packages/gltf/main.reml");

/// 名前付きの入力を1つの実行ファイルで順に読み、結果の行を返す。
fn read_all(inputs: &[(String, Vec<u8>)]) -> Vec<String> {
    let directory = tempfile::tempdir().expect("glTF の試験領域");
    let root = directory.path();
    let write = |name: &str, data: &[u8]| std::fs::write(root.join(name), data).expect(name);
    let package = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../libraries/packages/reml-gltf/gltf.reml");
    write(
        "reml.toml",
        b"[package]\nname = 'gltf-test'\nversion = '0.1.0'\n[build]\nentry = 'main.reml'\nsource_root = '.'\n",
    );
    write("gltf.reml", &std::fs::read(package).expect("reml-gltf を読む"));
    write("main.reml", MAIN.as_bytes());
    // 入力は、長さを前に付けて1つにまとめる。
    let joined = inputs.iter().flat_map(|(_, data)| {
        let size = (data.len() as u32).to_le_bytes();
        size.into_iter().chain(data.iter().copied())
    });
    write("inputs.bin", &joined.collect::<Vec<_>>());
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(root)
        .args(["run", "--capability", "io.fs.read"])
        .arg(root)
        .output()
        .expect("glTF を読むプログラムを実行する");
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    let lines = stdout.lines().map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(lines.len(), inputs.len(), "{stdout}");
    lines
}

#[test]
fn reads_static_meshes_and_rejects_broken_input() {
    let text = |document: &Value| serde_json::to_vec(document).unwrap();
    let normal = "/meshes/0/primitives/0/attributes/NORMAL";
    let whole = packed(document());
    let expected = "3 color 16744192 false normal 0 0 1 at 1 2 3 | 11 2 3 | 0 0 0";
    let plain = expected.replace("16744192", "16777215");
    let mut cases = vec![
        ("gltf".to_owned(), text(&document()), expected.to_owned()),
        ("glb".to_owned(), whole.clone(), expected.to_owned()),
        ("法線なし".to_owned(), text(&change(&[(normal, None)])), expected.to_owned()),
        (
            "場面と表面なし".to_owned(),
            text(&change(&[
                ("/scene", None),
                ("/scenes", None),
                ("/materials", None),
                ("/meshes/0/primitives/0/material", None),
            ])),
            plain,
        ),
    ];
    for (path, value) in [
        ("/scene", json!(9)),
        ("/scenes/0/nodes/0", json!(9)),
        ("/nodes/0/mesh", json!(9)),
        ("/nodes/0/children/0", json!(0)),
        ("/nodes/0/translation/0", json!(1e300)),
        ("/nodes/0/translation", json!([1, 2])),
        ("/meshes/0/primitives/0/material", json!(9)),
        ("/meshes/0/primitives/0/indices", json!(0)),
        ("/accessors/0/count", json!(0)),
        ("/accessors/0/count", json!(-1)),
        ("/accessors/0/count", json!(4)),
        ("/accessors/0/count", json!(7)),
        ("/accessors/1/byteOffset", json!(i64::MAX)),
        ("/accessors/2/count", json!(2)),
        ("/bufferViews/0/buffer", json!(9)),
        ("/bufferViews/0/byteStride", json!(4)),
        ("/bufferViews/0/byteLength", json!(i64::MAX)),
        ("/bufferViews/1/byteOffset", json!(i64::MAX)),
        ("/buffers/0/byteLength", json!(79)),
    ] {
        let data = text(&change(&[(path, Some(value))]));
        cases.push((path.into(), data, "gltf.invalid".into()));
    }
    for (path, value) in [
        ("/asset/version", json!("1.0")),
        ("/meshes/0/primitives/0/mode", json!(1)),
        ("/buffers/0/uri", json!("mesh.bin")),
        ("/accessors/0/sparse", json!({})),
        ("/accessors/0/count", json!((1 << 20) + 1)),
        ("/extensionsRequired", json!(["KHR_draco_mesh_compression"])),
    ] {
        let data = text(&change(&[(path, Some(value))]));
        cases.push((path.into(), data, "gltf.unsupported".into()));
    }
    let wrong = change(&[("/nodes/1/mesh", Some(json!("house")))]);
    let mismatch = "std.encode.data.mismatch".to_owned();
    cases.push(("種類".into(), text(&wrong), mismatch));
    // 途中で切れた入力は、どの長さでも失敗として返す。
    for length in (0..whole.len()).step_by(7) {
        cases.push((format!("長さ {length}"), whole[..length].to_vec(), "失敗".into()));
    }

    let inputs = cases
        .iter()
        .map(|(name, data, _)| (name.clone(), data.clone()))
        .collect::<Vec<_>>();
    for ((name, _, expected), line) in cases.iter().zip(read_all(&inputs)) {
        if expected == "失敗" {
            assert!(!line.contains("color"), "{name}: {line}");
        } else {
            assert_eq!(&line, expected, "{name}");
        }
    }
}
