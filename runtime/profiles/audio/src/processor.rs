//! オフラインの PCM 処理。借用の寿命は1回の呼び出しに閉じ、機器のコールバックには渡さない。
pub mod check;

use super::{buffer, samples, Clip, Error, Session};
use std::ops::Range;

pub struct Block<'a> {
    pub start: u64,
    pub rate: u32,
    channels: usize,
    input: &'a [f32],
    output: &'a mut [f32],
}

impl Block<'_> {
    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn frames(&self) -> usize {
        self.input.len() / self.channels
    }

    pub fn pairs(&mut self) -> impl Iterator<Item = (&[f32], &mut [f32])> {
        self.input
            .chunks_exact(self.channels)
            .zip(self.output.chunks_exact_mut(self.channels))
    }

    pub fn channel(
        &mut self,
        index: usize,
    ) -> Result<impl Iterator<Item = (f32, &mut f32)>, Error> {
        if index >= self.channels {
            return Err(Error::Invalid);
        }
        Ok(self
            .input
            .iter()
            .copied()
            .zip(self.output.iter_mut())
            .skip(index)
            .step_by(self.channels))
    }
}

/// 状態は呼び出し間で保持できる。入出力への参照を保持することはできない。
///
/// ```compile_fail
/// use reml_runtime::profile_audio::processor::Block;
/// fn escape<'a>(mut block: Block<'a>) -> &'static mut f32 {
///     block.channel(0).unwrap().next().unwrap().1
/// }
/// ```
pub trait Processor {
    fn process(&mut self, block: Block<'_>) -> Result<(), Error>;
}

pub struct Offline<P> {
    state: P,
    rate: u32,
    channels: usize,
    position: u64,
    max_frames: usize,
}

impl<P: Processor> Offline<P> {
    pub fn new(state: P, rate: u32, channels: u32, max_frames: usize) -> Result<Self, Error> {
        if !matches!(rate, 44100 | 48000) || !(1..=2).contains(&channels) || max_frames == 0 {
            return Err(Error::Invalid);
        }
        Ok(Self {
            state,
            rate,
            channels: channels as usize,
            position: 0,
            max_frames,
        })
    }

    pub fn position(&self) -> u64 {
        self.position
    }

    pub fn process(&mut self, input: &[f32], output: &mut [f32]) -> Result<(), Error> {
        if input.len() != output.len()
            || input.len() % self.channels != 0
            || input.is_empty()
            || !input.iter().all(|x| x.is_finite())
        {
            return Err(Error::Invalid);
        }
        let frames = input.len() / self.channels;
        if frames > self.max_frames {
            return Err(Error::Capacity);
        }
        let next = self
            .position
            .checked_add(frames as u64)
            .ok_or(Error::Capacity)?;
        output.fill(0.0);
        self.state.process(Block {
            start: self.position,
            rate: self.rate,
            channels: self.channels,
            input,
            output,
        })?;
        if !output.iter().all(|x| x.is_finite()) {
            return Err(Error::Invalid);
        }
        self.position = next;
        Ok(())
    }

    /// 同じストレージでは区間の重なりとチャンネル境界を貸し出す前に検査する。
    pub fn ranges(
        &mut self,
        pcm: &mut [f32],
        input: Range<usize>,
        output: Range<usize>,
    ) -> Result<(), Error> {
        if input.is_empty()
            || output.is_empty()
            || input.end > pcm.len()
            || output.end > pcm.len()
            || input.start % self.channels != 0
            || output.start % self.channels != 0
        {
            return Err(Error::Invalid);
        }
        if input.end <= output.start {
            let (a, b) = pcm.split_at_mut(output.start);
            self.process(&a[input], &mut b[..output.len()])
        } else if output.end <= input.start {
            let (a, b) = pcm.split_at_mut(input.start);
            self.process(&b[..input.len()], &mut a[output])
        } else {
            Err(Error::Invalid)
        }
    }
}

/// 全区間のピークが既知のときだけ一括で正規化する。無音はそのままにする。
pub fn normalize(pcm: &mut [f32], target: f32) -> Result<f32, Error> {
    if !(0.0..=1.0).contains(&target) || pcm.is_empty() || !pcm.iter().all(|x| x.is_finite()) {
        return Err(Error::Invalid);
    }
    let peak = pcm.iter().map(|x| x.abs()).fold(0.0, f32::max);
    if peak > 0.0 {
        for x in pcm {
            *x = (*x / peak) * target;
        }
    }
    Ok(peak)
}

pub const BLOCK_LIMIT: usize = 4096;

impl Session {
    /// Reml 側には時間を限定したコピーを渡す。機器の借用を持ち出さない。
    pub fn read_block(
        &mut self,
        clip: Clip,
        start: usize,
        frames: usize,
    ) -> Result<(u32, u32, Vec<f32>), Error> {
        if self.output.is_some() || frames == 0 {
            return Err(Error::Invalid);
        }
        if frames > BLOCK_LIMIT {
            return Err(Error::Capacity);
        }
        let rate = self.rate;
        let channels = self.channels;
        let offset = start.checked_mul(channels as usize).ok_or(Error::Invalid)?;
        let data = self.asset(clip)?.data.as_ref().ok_or(Error::StaleId)?;
        let rest = data.get(offset..).ok_or(Error::Invalid)?;
        let len = rest.len().min(frames * channels as usize);
        Ok((rate, channels, rest[..len].to_vec()))
    }

    pub fn block_clip(&mut self, rate: u32, channels: u32, data: Vec<f32>) -> Result<Clip, Error> {
        if self.output.is_some() || self.rate != rate || self.channels != channels {
            return Err(Error::Invalid);
        }
        if data.len() > BLOCK_LIMIT * channels as usize {
            return Err(Error::Capacity);
        }
        self.clip(data)
    }

    /// 機器に接続していないセッションの処理結果を新しい素材として保持する。
    pub fn process_clip<P: Processor>(
        &mut self,
        clip: Clip,
        state: P,
        chunk: u32,
    ) -> Result<Clip, Error> {
        if self.output.is_some() {
            return Err(Error::Invalid);
        }
        let mut processor = Offline::new(state, self.rate, self.channels, chunk as usize)?;
        let source = self.asset(clip)?.data.clone().ok_or(Error::StaleId)?;
        let mut pcm = buffer(source.len())?;
        let n = samples(chunk.into(), self.channels)?;
        for (a, b) in source.chunks(n).zip(pcm.chunks_mut(n)) {
            processor.process(a, b)?;
        }
        self.clip(pcm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile_audio::Cue;
    use std::f32::consts::TAU;

    struct Clicks {
        phase: f32,
    }
    impl Processor for Clicks {
        fn process(&mut self, mut block: Block<'_>) -> Result<(), Error> {
            let start = block.start;
            let rate = block.rate;
            let beat = rate as u64 / 2;
            for (i, (_, pair)) in block.pairs().enumerate() {
                let frame = start + i as u64;
                let pitch = [1320.0, 660.0, 660.0, 990.0, 660.0][(frame / beat % 5) as usize];
                if frame % beat == 0 {
                    self.phase = 0.0;
                }
                let t = (frame % beat) as f32 / rate as f32;
                let click = self.phase.sin() * (1.0 - t / 0.08).max(0.0);
                self.phase = (self.phase + TAU * pitch / rate as f32) % TAU;
                pair[0] = click;
                pair[1] = click * 0.5;
            }
            Ok(())
        }
    }

    #[test]
    fn five_beats_and_final_partial_block() {
        let render = |chunk| {
            let mut p = Offline::new(Clicks { phase: 0.0 }, 48000, 2, chunk).unwrap();
            let silence = vec![0.0; chunk * 2];
            let mut pcm = vec![0.0; 480000];
            for out in pcm.chunks_mut(chunk * 2) {
                p.process(&silence[..out.len()], out).unwrap();
            }
            assert_eq!(p.position(), 240000);
            pcm
        };
        let mut pcm = render(240000);
        assert_eq!(pcm, render(127));
        for pair in pcm.chunks_exact(2) {
            assert_eq!(pair[0] * 0.5, pair[1]);
        }
        for frame in pcm.chunks_exact(48000) {
            assert!(frame[..7680].iter().any(|x| x.abs() > 0.9));
            assert!(frame[7680..].iter().all(|x| *x == 0.0));
        }
        assert!(normalize(&mut pcm, 0.5).unwrap() > 0.9);
        assert_eq!(pcm.iter().map(|x| x.abs()).fold(0.0, f32::max), 0.5);
        assert_eq!(normalize(&mut [0.0; 2], 1.0), Ok(0.0));
    }

    struct Half;
    impl Processor for Half {
        fn process(&mut self, mut block: Block<'_>) -> Result<(), Error> {
            for i in 0..block.channels {
                for (input, out) in block.channel(i)? {
                    *out = input * 0.5;
                }
            }
            assert!(block.channel(block.channels).is_err());
            Ok(())
        }
    }

    #[test]
    fn copied_blocks_match_format_lifetime_and_offline_boundary() {
        use reml_contracts::stdlib::v3::GraphicsProfileProvider;

        let mut session = Session::offline(44100, 1, 1, 1, 1).unwrap();
        assert!(matches!(
            session.block_clip(48000, 1, vec![0.0]),
            Err(Error::Invalid)
        ));
        assert!(matches!(
            session.block_clip(44100, 2, vec![0.0, 1.0]),
            Err(Error::Invalid)
        ));
        assert!(matches!(
            session.block_clip(44100, 1, vec![f32::NAN]),
            Err(Error::Invalid)
        ));
        assert!(matches!(
            session.block_clip(44100, 1, vec![0.0; BLOCK_LIMIT + 1]),
            Err(Error::Capacity)
        ));
        let clip = session.block_clip(44100, 1, vec![0.5, 0.25]).unwrap();
        assert_eq!(session.read_block(clip, 0, 0), Err(Error::Invalid));
        assert_eq!(
            session.read_block(clip, 0, BLOCK_LIMIT + 1),
            Err(Error::Capacity)
        );
        assert_eq!(session.read_block(clip, 3, 1), Err(Error::Invalid));
        assert_eq!(session.read_block(clip, 2, 1).unwrap().2, Vec::<f32>::new());
        let copy = session.read_block(clip, 1, BLOCK_LIMIT).unwrap();
        session
            .connect_interpreted_output(GraphicsProfileProvider::Conformance, false)
            .unwrap();
        assert_eq!(session.read_block(clip, 0, 1), Err(Error::Invalid));
        assert!(matches!(
            session.block_clip(44100, 1, vec![0.0]),
            Err(Error::Invalid)
        ));
        session.disconnect_output().unwrap();
        session.release(clip).unwrap();
        assert_eq!(session.read_block(clip, 0, 1), Err(Error::StaleId));
        assert_eq!(copy, (44100, 1, vec![0.25]));
    }

    #[test]
    fn reject_aliases_and_reuse_pcm() {
        let mut pcm = [0.25; 12];
        let mut p = Offline::new(Half, 48000, 2, 2).unwrap();
        assert_eq!(p.ranges(&mut pcm, 0..4, 2..6), Err(Error::Invalid));
        assert_eq!(p.ranges(&mut pcm, 0..3, 6..9), Err(Error::Invalid));
        assert_eq!(p.ranges(&mut pcm, 0..4, 6..12), Err(Error::Invalid));
        assert_eq!(p.ranges(&mut pcm, 0..6, 6..12), Err(Error::Capacity));
        assert_eq!(p.position(), 0);
        p.ranges(&mut pcm, 0..4, 4..8).unwrap();
        p.ranges(&mut pcm, 4..8, 0..4).unwrap();
        assert_eq!(&pcm[..4], &[0.0625; 4]);
        let mut session = Session::offline(48000, 2, 1, 1, 2).unwrap();
        let original = session.clip(pcm.to_vec()).unwrap();
        let half = session.process_clip(original, Half, 4).unwrap();
        session.play(half, Cue::at(0)).unwrap();
        let mut out = [0.0; 12];
        session.render(&mut out).unwrap();
        assert_eq!(out, pcm.map(|x| x * 0.5));
    }
}
