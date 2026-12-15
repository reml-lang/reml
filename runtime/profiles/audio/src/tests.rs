use super::*;

fn session() -> Session {
    Session::offline(48000, 2, 1, 1, 1).unwrap()
}

#[test]
fn generations_keep_pcm_alive_and_separate_sessions() {
    let mut a = session();
    let mut b = session();
    let clip = a.clip(vec![0.25, -0.5]).unwrap();
    let voice = a.play(clip, Cue::at(63)).unwrap();
    assert_eq!(a.play(clip, Cue::at(127)), Err(Error::Capacity));
    a.release(clip).unwrap();
    let other = a.clip(vec![0.0, 0.25]).unwrap();
    assert_eq!(a.play(clip, Cue::at(0)), Err(Error::StaleId));
    let b_clip = b.clip(vec![0.5, 0.5]).unwrap();
    let b_voice = b.play(b_clip, Cue::at(0)).unwrap();
    assert_eq!(b.play(clip, Cue::at(0)), Err(Error::StaleId));
    assert_eq!(a.release(b_clip), Err(Error::StaleId));
    assert_eq!(b.stop(voice, 0), Err(Error::StaleId));
    assert_eq!(a.stop(b_voice, 0), Err(Error::StaleId));
    let mut pcm = [0.0; 128];
    a.render(&mut pcm).unwrap();
    assert!(pcm[..126].iter().all(|v| *v == 0.0));
    assert_eq!(&pcm[126..], &[0.25, -0.5]);
    assert_eq!(a.next_frame(), 64);
    assert_eq!(
        a.poll(),
        Some(Event {
            voice,
            frame: 63,
            kind: EventKind::Started
        })
    );
    assert_eq!(a.play(other, Cue::at(64)), Err(Error::Capacity));
    assert_eq!(
        a.poll(),
        Some(Event {
            voice,
            frame: 64,
            kind: EventKind::Ended
        })
    );
    assert_eq!(a.play(other, Cue::at(63)), Err(Error::TooLate));
    let next = a.play(other, Cue::at(127)).unwrap();
    assert_eq!(a.stop(voice, 64), Err(Error::StaleId));
    a.stop(next, 64).unwrap();
    assert_eq!(
        a.poll(),
        Some(Event {
            voice: next,
            frame: 64,
            kind: EventKind::Cancelled
        })
    );
    assert_eq!(a.poll(), None);
    b.stop_all();
    assert_eq!(b.poll().unwrap().voice, b_voice);
}

#[test]
fn wav_pair_round_trips_without_device_or_files() {
    let mut a = Session::offline(48000, 2, 2, 1, 1).unwrap();
    let pulse = a.clip(vec![0.25, -0.5]).unwrap();
    for frame in [63, 127] {
        a.play(pulse, Cue::at(frame)).unwrap();
    }
    let (wav, clipped) = a.render_wav(320).unwrap();
    assert_eq!(clipped, 0);
    let mut b = session();
    assert_eq!(b.decode_wav(&wav[..wav.len() - 1]), Err(Error::Truncated));
    let clip = b.decode_wav(&wav).unwrap();
    b.play(clip, Cue::at(0)).unwrap();
    let mut out = [0.0; 640];
    b.render(&mut out).unwrap();
    for (i, pair) in out.chunks_exact(2).enumerate() {
        assert_eq!(
            pair,
            if i == 63 || i == 127 {
                &[0.25, -0.5]
            } else {
                &[0.0, 0.0]
            }
        );
    }
    let mut c = Session::offline(44100, 1, 1, 1, 1).unwrap();
    let mono = c.decode_wav(&wav).unwrap();
    c.play(mono, Cue::at(0)).unwrap();
    c.render(&mut [0.0; 294]).unwrap();
    assert_eq!(c.poll().unwrap().kind, EventKind::Started);
    assert_eq!(c.poll().unwrap().frame, 294);
}
