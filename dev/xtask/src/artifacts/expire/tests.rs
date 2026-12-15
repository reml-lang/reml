use super::*;
use std::os::unix::fs::symlink;
use time::Duration;

fn trial(test: impl FnOnce(&Request, &Path)) {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().canonicalize().unwrap();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    super::super::run::execute(&repo,&[
        "--runs".into(),root.display().to_string(),"--input".into(),"Cargo.lock".into(),
        "--".into(),"sh".into(),"-ec".into(),
        r#"cd "$CARGO_TARGET_DIR"; mkdir debug; touch debug/.cargo-lock; echo cache > debug/item"#.into(),
    ]).unwrap();
    let dir = fs::read_dir(&root).unwrap().next().unwrap().unwrap().path();
    let ledger = dir.join("ledger.json");
    let req = Request {
        ledger: &ledger,
        root: &root,
        device: root.metadata().unwrap().dev(),
        policy: None,
        catalog: None,
        now: OffsetDateTime::now_utc() + Duration::days(2),
    };
    assert_eq!(req.evaluate().unwrap().candidates, 1);
    test(&req, &dir);
}

#[test]
fn wrong_device_missing_root_and_links_never_expand_scope() {
    trial(|req, dir| {
        let missing = req.root.join("missing");
        assert!(Request {
            root: &missing,
            ..*req
        }
        .apply(|| {})
        .is_err());
        assert!(!missing.exists());
        assert!(Request {
            device: req.device + 1,
            ..*req
        }
        .apply(|| {})
        .is_err());
        let target = dir.join("target");
        let keep = dir.join("keep");
        fs::rename(&target, &keep).unwrap();
        symlink(&keep, &target).unwrap();
        assert!(req.apply(|| {}).is_err());
        assert_eq!(fs::read(keep.join("debug/item")).unwrap(), b"cache\n");
    });
}

#[test]
fn locks_and_incomplete_operations_block_reentry() {
    trial(|req, dir| {
        let lock = File::open(dir.join("target/debug/.cargo-lock")).unwrap();
        lock.try_lock().unwrap();
        assert_eq!(req.apply(|| {}).unwrap_err().to_string(), "cargo_busy");
        drop(lock);
        fs::create_dir(dir.join("pending-previous")).unwrap();
        assert_eq!(req.apply(|| {}).unwrap_err().to_string(), "pending_review");
        assert!(dir.join("target/debug/item").exists());
    });
}

#[test]
fn changes_under_a_registered_root_invalidate_the_snapshot() {
    trial(|req, dir| {
        let target = dir.join("target");
        let file = target.join("debug/item");
        fs::write(&file, b"other\n").unwrap();
        assert_eq!(req.evaluate().unwrap().candidates, 0);
        fs::hard_link(&file, dir.join("outside")).unwrap();
        assert!(snapshot(&target).is_err());
        req.apply(|| panic!("protected")).unwrap();
        assert!(file.exists());
    });
}

#[test]
fn replacement_after_selection_stops_before_rename() {
    trial(|req, dir| {
        let target = dir.join("target");
        let keep = dir.join("keep");
        let result = req.apply(|| {
            fs::rename(&target, &keep).unwrap();
            symlink(&keep, &target).unwrap();
        });
        assert!(result.is_err());
        assert!(target.is_symlink());
        assert_eq!(fs::read(keep.join("debug/item")).unwrap(), b"cache\n");
    });
}

#[test]
fn disconnect_does_not_recreate_mount_point() {
    trial(|req, dir| {
        let moved = req.root.join("elsewhere");
        let status = req.apply(|| fs::rename(dir, &moved).unwrap());
        assert!(status.is_err());
        assert!(!dir.exists());
        assert!(moved.join("target/debug/item").is_file());
    });
}

#[test]
fn reference_across_block_boundary_blocks_cleanup() {
    trial(|req, dir| {
        let target = dir.join("target");
        let mut body = vec![b'x'; 65534];
        body.extend_from_slice(target.as_os_str().as_bytes());
        fs::write(dir.join("bin/current"), body).unwrap();
        assert_eq!(req.apply(|| {}).unwrap_err().to_string(), "saved_reference");
        assert!(target.is_dir());
    });
}

#[cfg(target_os = "macos")]
#[test]
fn expired_temporary_is_removed_once_and_evidence_survives() {
    trial(|req, dir| {
        req.apply(|| {}).unwrap();
        assert!(!dir.join("target").exists());
        req.apply(|| panic!("second removal")).unwrap();
        for name in ["ledger.json", "transcript.log", "result.json"] {
            assert!(dir.join(name).is_file())
        }
    });
}
