use super::*;
use tempfile::tempdir;

fn measure(root: &Path, args: &[&str]) -> Snapshot {
    status(
        root,
        &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
    )
    .unwrap()
}

#[test]
fn distinguishes_unbuilt_empty_and_failed_measurements() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("empty")).unwrap();
    fs::write(root.join("file"), b"ignored").unwrap();
    let mut inventory = Inventory::default();
    for name in ["empty", "file", "absent", "unbuilt"] {
        inventory.register(
            Source {
                kind: Kind::Cargo,
                id: name.into(),
                path: root.join(name),
            },
            name == "unbuilt",
        );
    }
    let report = inventory.measure(None).unwrap();
    assert_eq!(report.outputs.len(), 1);
    assert_eq!(report.outputs[0].logical_bytes, 0);
    assert_eq!(report.missing.len(), 1);
    assert_eq!(report.errors.len(), 2);
    assert!(!root.join("absent").exists());
    #[cfg(unix)]
    {
        assert!(report.outputs[0].available_bytes.is_some());
        assert_eq!(report.outputs[0].allocated_bytes, Some(0));
    }
}

#[test]
fn nested_roots_have_exclusive_counts_and_signed_deltas() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("job/kept")).unwrap();
    fs::write(root.join("job/kept/log"), b"abc").unwrap();
    fs::write(root.join("job/cache"), b"12345").unwrap();
    let args = [
        "--root", "archive", "proof", "job/kept", "--root", "run", "test", "job",
    ];
    let first = measure(root, &args);
    assert_eq!(first.measured_bytes, 8);
    assert_eq!(first.outputs[0].logical_bytes, 5);
    assert_eq!(first.outputs[1].logical_bytes, 3);
    assert!(first.outputs.iter().all(|r| r.delta_bytes.is_none()));
    let prior = root.join("first.json");
    fs::write(&prior, serde_json::to_vec(&first).unwrap()).unwrap();
    fs::write(root.join("job/kept/log"), b"abcd").unwrap();
    fs::write(root.join("job/cache"), b"1").unwrap();
    let mut next = args.to_vec();
    next.extend(["--previous", prior.to_str().unwrap()]);
    let second = measure(root, &next);
    assert_eq!(second.measured_bytes, 5);
    assert_eq!(second.outputs[0].delta_bytes, Some(-4));
    assert_eq!(second.outputs[1].delta_bytes, Some(1));
}

#[cfg(unix)]
#[test]
fn aliases_hard_links_and_cycles_do_not_expand_the_scan() {
    use std::os::unix::fs::symlink;
    let dir = tempdir().unwrap();
    let root = dir.path();
    for name in ["first", "second"] {
        fs::create_dir(root.join(name)).unwrap();
    }
    let file = root.join("first/object");
    fs::write(&file, b"one").unwrap();
    fs::hard_link(&file, root.join("second/shared")).unwrap();
    fs::write(root.join("outside"), b"not counted").unwrap();
    symlink("first", root.join("alias")).unwrap();
    symlink("..", root.join("first/cycle")).unwrap();
    symlink("../outside", root.join("second/link")).unwrap();
    symlink("loop", root.join("loop")).unwrap();
    let args = [
        "--root", "run", "b", "second", "--root", "other", "a", "alias", "--root", "cargo", "a",
        "first", "--root", "run", "bad", "loop",
    ];
    let report = measure(root, &args);
    assert_eq!(report.measured_bytes, 3);
    assert_eq!(report.outputs.len(), 2);
    assert_eq!(report.outputs[0].sources.len(), 2);
    assert_eq!(report.outputs[0].logical_bytes, 3);
    assert_eq!(report.outputs[1].logical_bytes, 0);
    assert_eq!(report.errors.len(), 1);
    assert_eq!(fs::read(file).unwrap(), b"one");
    assert_eq!(
        fs::read_link(root.join("first/cycle")).unwrap(),
        Path::new("..")
    );
}

#[test]
fn rejects_unknown_kinds_and_invalid_snapshots() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let args = ["--root", "expire", "id", "data"].map(String::from);
    assert!(status(root, &args).is_err());
    let mut old = Inventory::default().measure(None).unwrap();
    old.schema = "other".into();
    assert!(Inventory::default().measure(Some(old)).is_err());
    assert!(run(root, &["delete".into()]).is_err());
}
