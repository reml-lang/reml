use super::*;
use crate::launch_capability_abi::{
    reml_capture_graphics_launch_v5 as capture_launch,
    reml_release_launch_capabilities_v1 as release, with_native_launch_capabilities,
};
use reml_contracts::stdlib::v3::{AUDIO_CONFORMANCE_MASK, AUDIO_SYSTEM_MASK};
use std::time::{Duration, Instant};

fn session() -> Session {
    Session::offline(48000, 1, 1, 1, 1).unwrap()
}
fn start(s: &mut Session, limit: u32) -> TakeId {
    let recording = s.prepare_input(limit).unwrap();
    s.install_input(recording)
}

#[test]
fn wait_for_limit_or_return_control_if_the_input_stalls() {
    let mut s = session();
    let id = start(&mut s, 32);
    assert_eq!(Stop::from_mode(4), Err(Error::Invalid));
    assert_eq!(
        s.wait_input(id, Duration::ZERO).unwrap_err(),
        Error::TooLate
    );
    let input = s.recording.as_ref().unwrap().input.clone();
    let writer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(5));
        input.push(Some(&[0.25; 32]), 32);
    });
    let take = s
        .finish_input(id, Stop::from_mode(3).unwrap())
        .unwrap()
        .unwrap();
    writer.join().unwrap();
    assert_eq!((take.reason, take.frames()), (Reason::Limit, 32));
    assert_eq!(s.finish_input(id, Stop::Wait).unwrap_err(), Error::StaleId);
}

#[test]
fn five_seconds_persist_once_after_manual_stop_races_deadline() {
    let mut s = session();
    let id = start(&mut s, 240000);
    let input = s.recording.as_ref().unwrap().input.clone();
    for _ in 0..500 {
        input.push(Some(&[0.25; 480]), 480);
    }
    input.push(Some(&[0.75; 128]), 128);
    assert_eq!(s.input_level(id).unwrap(), (240000, 0.25));
    assert_eq!(s.input_level(id).unwrap(), (240000, 0.0));
    let mut take = s.finish_input(id, Stop::Manual).unwrap().unwrap();
    assert_eq!((take.reason, take.frames()), (Reason::Limit, 240000));
    assert_eq!(s.finish_input(id, Stop::Poll).unwrap_err(), Error::StaleId);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("take.wav");
    assert_eq!(take.save(&path, false).unwrap_err(), Error::Denied);
    assert!(!path.exists());
    std::fs::write(&path, b"original").unwrap();
    assert_eq!(take.save(&path, true).unwrap_err(), Error::File);
    assert_eq!(std::fs::read(&path).unwrap(), b"original");
    let new = dir.path().join("saved.wav");
    let saved = take.save(&new, true).unwrap();
    assert_eq!((saved.id, saved.frames, saved.clipped), (id, 240000, 0));
    assert_eq!(std::fs::metadata(&new).unwrap().len(), 480044);
    assert_eq!(take.save(&new, true).unwrap_err(), Error::StaleId);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn manual_cancel_gap_and_old_generation_do_not_complete_the_next_take() {
    let mut s = session();
    let old = start(&mut s, 100);
    assert!(s.finish_input(old, Stop::Poll).unwrap().is_none());
    let buf = &s.recording.as_ref().unwrap().input;
    buf.push(Some(&[-0.5, 0.25, 0.75, -0.25]), 4);
    let take = s.finish_input(old, Stop::Manual).unwrap().unwrap();
    assert_eq!(take.reason, Reason::Manual);
    assert_eq!(take.waveform(2), [(-0.5, 0.25), (-0.25, 0.75)]);
    let id = start(&mut s, 100);
    assert_eq!(
        s.finish_input(old, Stop::Cancel).unwrap_err(),
        Error::StaleId
    );
    let buf = &s.recording.as_ref().unwrap().input;
    buf.push(Some(&[0.5; 3]), 3);
    buf.push(None, 4);
    buf.push(None, 1);
    buf.push(Some(&[0.25; 3]), 3);
    let mut take = s.finish_input(id, Stop::Manual).unwrap().unwrap();
    assert_eq!(
        take.gaps,
        [Gap {
            start: 3,
            frames: 5
        }]
    );
    assert_eq!(take.reason, Reason::Missing);
    assert!(take.recoverable());
    assert_eq!(
        take.save(Path::new("never.wav"), true).unwrap_err(),
        Error::Interrupted
    );
    let id = start(&mut s, 1);
    s.recording.as_ref().unwrap().input.push(Some(&[0.4]), 1);
    let cancelled = s.finish_input(id, Stop::Cancel).unwrap().unwrap();
    assert_eq!(
        (cancelled.reason, cancelled.frames()),
        (Reason::Cancelled, 0)
    );
    let r = s.prepare_input(200).unwrap();
    r.input.push(Some(&[0.3; 20]), 20);
    let interrupted = r.finish(48000, Reason::Interrupted);
    assert!(interrupted.recoverable());
    assert_eq!(interrupted.reason, Reason::Interrupted);
}

#[test]
fn denied_input_never_opens_device_and_virtual_input_does_not_monitor() {
    for (grant, os) in [("", true), ("audio.input@stable", false)] {
        let launch =
            with_native_launch_capabilities(grant.into(), || capture_launch(AUDIO_SYSTEM_MASK));
        let mut s = session();
        assert_eq!(s.start_checked(launch, || os, 11), Err(Error::Denied));
        assert!(s.render_wav(32).is_ok());
        release(launch);
    }
    let launch =
        with_native_launch_capabilities(String::new(), || capture_launch(AUDIO_CONFORMANCE_MASK));
    let mut s = session();
    let id = s.start_input(launch, 960).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    let take = loop {
        if let Some(take) = s.finish_input(id, Stop::Poll).unwrap() {
            break take;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    };
    assert_eq!((take.frames(), take.reason), (960, Reason::Limit));
    assert_eq!(s.next_frame(), 0);
    assert!(s.output.is_none());
    s.connect_output(launch).unwrap();
    s.wait_output(64).unwrap();
    release(launch);
}
