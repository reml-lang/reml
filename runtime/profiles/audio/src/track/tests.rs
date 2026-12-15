use super::*;
use crate::profile_audio::Cue;
use std::io::{self, Cursor, SeekFrom};
use std::sync::atomic::AtomicUsize;

fn song(rate: u32, channels: u32, count: usize) -> Vec<u8> {
    let mut session = Session::offline(rate, channels, 1, 1, 1).unwrap();
    let pcm = (0..count * channels as usize)
        .map(|i| ((i % 32) as f32 - 16.) / 64.)
        .collect();
    let clip = session.clip(pcm).unwrap();
    session.play(clip, Cue::at(0)).unwrap();
    session.render_wav(count as u32).unwrap().0
}

fn player() -> Session {
    Session::offline(48000, 2, 1, 1, 1).unwrap()
}

#[test]
fn streamed_resampling_matches_clips_across_seeks_and_boundaries() {
    for (rate, ch) in [(44100, 1), (48000, 2)] {
        let wav = song(rate, ch, 19377);
        let mut reference = player();
        let clip = reference.decode_wav(&wav).unwrap();
        reference.play(clip, Cue::at(0)).unwrap();
        let mut s = player();
        let id = s.replace_track(Cursor::new(wav)).unwrap();
        for n in [3, 2045, 27, 11711, 9856] {
            assert_eq!(reference.render_wav(n).unwrap(), s.render_wav(n).unwrap());
        }
        let pos = s.track(id).unwrap().position();
        assert_eq!((pos.frame, pos.missing), (pos.length, 0));
        let track = s.track(id).unwrap();
        assert_eq!(track.seek(pos.length + 1), Err(Error::Invalid));
        track.seek(8191).unwrap();
        track.seek(11).unwrap();
        track.pause(true);
        assert_eq!(
            s.render_wav(2100).unwrap(),
            player().render_wav(2100).unwrap()
        );
        assert_eq!(s.track(id).unwrap().position().frame, 11);
        s.track(id).unwrap().pause(false);
        while reference.poll().is_some() {}
        reference
            .play(clip, Cue::at(reference.next_frame()))
            .unwrap();
        reference.render_wav(11).unwrap();
        assert_eq!(
            s.render_wav(2079).unwrap(),
            reference.render_wav(2079).unwrap()
        );
    }
}

#[test]
fn replacement_invalidates_old_responses_and_preserves_current_track_on_error() {
    let mut s = player();
    let id = s.replace_track(Cursor::new(song(48000, 2, 20000))).unwrap();
    s.track(id).unwrap().seek(5000).unwrap();
    assert_eq!(
        s.replace_track(Cursor::new(vec![0; 4])),
        Err(Error::Truncated)
    );
    assert_eq!(s.track(id).unwrap().position().frame, 5000);
    let next = s
        .replace_track(Cursor::new(player().render_wav(5000).unwrap().0))
        .unwrap();
    assert_eq!(s.remove_track(id), Err(Error::StaleId));
    assert_eq!(player().remove_track(next), Err(Error::StaleId));
    assert_eq!(
        s.render_wav(5000).unwrap(),
        player().render_wav(5000).unwrap()
    );
    s.stop_all();
    assert_eq!(s.remove_track(next), Err(Error::StaleId));
}

struct Slow {
    data: Cursor<Vec<u8>>,
    gate: Receiver<()>,
    read: Arc<AtomicUsize>,
}
impl Seek for Slow {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.data.seek(pos)
    }
}
impl Read for Slow {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.data.position() > 44 && self.data.position() < 44 + BLOCK * 8 {
            let _ = self.gate.recv_timeout(Duration::from_secs(2));
        }
        let n = self.data.read(out)?;
        self.read.fetch_add(n, Ordering::Relaxed);
        Ok(n)
    }
}

#[test]
fn delayed_read_only_silences_track_and_never_catches_up_with_old_samples() {
    let (sender, gate) = sync_channel(1);
    let read = Arc::new(AtomicUsize::new(0));
    let wav = song(48000, 2, 80000);
    let mut s = player();
    let id = s
        .replace_track(Slow {
            data: Cursor::new(wav.clone()),
            gate,
            read: read.clone(),
        })
        .unwrap();
    let clip = s.clip(vec![0.25, 0.5]).unwrap();
    s.play(clip, Cue::at(BLOCK)).unwrap();
    let mut dst = vec![0.; 2 * (BLOCK as usize + 7)];
    s.render(&mut dst).unwrap();
    assert_eq!(&dst[BLOCK as usize * 2..][..2], &[0.25, 0.5]);
    assert_eq!(s.track(id).unwrap().position().last_gap, Some((BLOCK, 7)));
    sender.send(()).unwrap();
    let mut reference = player();
    let clip = reference.decode_wav(&wav).unwrap();
    reference.play(clip, Cue::at(0)).unwrap();
    reference.render_wav(BLOCK as u32 + 7).unwrap();
    assert_eq!(
        s.render_wav(100).unwrap(),
        reference.render_wav(100).unwrap()
    );
    assert!(read.load(Ordering::Relaxed) < 44 + 8 * 4 * BLOCK as usize);
}

// 曲の長さではなく、現在の区間、先読みキュー、送信待ち1区間で上限が決まる。
#[test]
fn read_ahead_is_bounded_and_errors_after_open_reach_the_waiter() {
    struct Reader {
        wav: Cursor<Vec<u8>>,
        read: Arc<AtomicUsize>,
        fault: bool,
    }
    impl Seek for Reader {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            self.wav.seek(pos)
        }
    }
    impl Read for Reader {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            if self.fault && self.wav.position() >= 44 + BLOCK * 4 {
                return Err(io::Error::other("読み取り中断"));
            }
            let n = self.wav.read(out)?;
            self.read.fetch_add(n, Ordering::Relaxed);
            Ok(n)
        }
    }
    for length in [32000, 320000] {
        let mut s = player();
        let bytes = song(48000, 2, length);
        for fault in [false, true] {
            let read = Arc::new(AtomicUsize::new(0));
            s.replace_track(Reader {
                wav: Cursor::new(bytes.clone()),
                read: read.clone(),
                fault,
            })
            .unwrap();
            if fault {
                use reml_contracts::stdlib::v3::GraphicsProfileProvider;
                s.connect_interpreted_output(GraphicsProfileProvider::Conformance, false)
                    .unwrap();
                assert_eq!(s.wait_output(BLOCK as u32 + 1), Err(Error::Truncated));
            } else {
                let upper = 44 + (AHEAD + 2) * (BLOCK as usize + 1) * 4;
                let deadline = std::time::Instant::now() + Duration::from_secs(2);
                while read.load(Ordering::Acquire) < upper && std::time::Instant::now() < deadline {
                    thread::sleep(Duration::from_millis(1));
                }
                assert_eq!(read.load(Ordering::Acquire), upper);
            }
        }
    }
}
