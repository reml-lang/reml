//! 機器の要求に応じてキューを読む時間を測る。物理的な往復遅延は含まない。
use super::*;
use crate::std_audio::Cue;

#[derive(Default)]
struct Request {
    frames: AtomicU32,
    nanos: AtomicU64,
}

pub(super) struct Probe {
    entries: Box<[Request]>,
    count: AtomicU64,
    gaps: AtomicU64,
}

impl Probe {
    pub(super) fn record(&self, frames: u32, elapsed: Duration, gap: bool) {
        let index = self.count.fetch_add(1, Ordering::Relaxed);
        if let Some(row) = self.entries.get(index as usize) {
            row.frames.store(frames, Ordering::Relaxed);
            row.nanos
                .store(elapsed.as_nanos() as u64, Ordering::Relaxed);
        }
        if gap {
            self.gaps.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[test]
#[ignore = "既定の実出力で無音を各5秒供給する"]
fn silent_output_cost() {
    for voices in [1, 16] {
        let mut session = Session::offline(48000, 2, voices, 1, 1).unwrap();
        let silence = session.clip(vec![0.0; 2048]).unwrap();
        for _ in 0..voices {
            session
                .play(
                    silence,
                    Cue {
                        repeat: true,
                        ..Cue::at(0)
                    },
                )
                .unwrap();
        }
        let mut out = Output::open(&session, Device::System, true, 4800).unwrap();
        let queue = out.queue.clone();
        assert!(queue
            .probe
            .set(Probe {
                entries: (0..16384).map(|_| Request::default()).collect(),
                count: AtomicU64::new(0),
                gaps: AtomicU64::new(0),
            })
            .is_ok());
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            out.fill(&mut session, 4800).unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
        out.stop().unwrap();
        drop(out);
        let probe = queue.probe.get().unwrap();
        let n = probe.count.load(Ordering::Acquire) as usize;
        assert!((1..=probe.entries.len()).contains(&n));
        let mut times = Vec::new();
        let mut requests = std::collections::BTreeMap::new();
        let mut overruns = 0;
        for row in &probe.entries[..n] {
            let frames = row.frames.load(Ordering::Acquire);
            let nanos = row.nanos.load(Ordering::Acquire);
            *requests.entry(frames).or_insert(0) += 1;
            times.push(nanos);
            if nanos * 48000 > u64::from(frames) * 1_000_000_000 {
                overruns += 1;
            }
        }
        times.sort_unstable();
        let p = |percent: usize| times[(n * percent).div_ceil(100) - 1];
        println!("48kHz 2ch {voices}声 要求={requests:?} 中央={}ns p99={}ns 最大={}ns 超過={overruns}回 不足={}回 {}フレーム",
            p(50), p(99), p(100), probe.gaps.load(Ordering::Acquire), queue.missing.load(Ordering::Acquire));
    }
}
