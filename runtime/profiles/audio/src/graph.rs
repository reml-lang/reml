//! 有限の音色を制御側で準備し、ミキサーの読出し直前に次の区間だけを生成する。
use super::{buffer, check, ffi, samples, Cue, Error, Playing, Session, Voice};
use std::f32::consts::{FRAC_PI_4, TAU};

#[cfg(test)]
mod tests;

const MAX_NODES: usize = 64;
const MAX_SAMPLES: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default)]
pub struct Node {
    pub owner: u32,
    pub key: u32,
    pub kind: u32,
    pub source: usize,
    pub other: usize,
    pub value: f32,
    pub low: f32,
    pub high: f32,
    pub step: f32,
    pub first: usize,
    pub second: usize,
    pub third: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct Change {
    pub owner: u32,
    pub key: u32,
    pub kind: u32,
    pub value: f32,
    pub frames: u32,
}

impl Node {
    fn accepts(&self, value: f32) -> bool {
        if !value.is_finite() || !(self.low..=self.high).contains(&value) {
            return false;
        }
        if self.step == 0.0 {
            return true;
        }
        let ticks = (value - self.low) / self.step;
        ticks.is_finite() && (ticks - ticks.round()).abs() <= 0.0001
    }

    fn bounds(&self, rate: u32) -> Option<(f32, f32)> {
        Some(match self.kind {
            0 | 4 => (1.0, rate as f32 * 0.49),
            1 | 7 => (0.0, 1.0),
            2 => (0.0, 16.0),
            3 => (-120.0, 24.0),
            5 => (-1.0, 1.0),
            6 | 8 => (0.0, 0.0),
            _ => return None,
        })
    }
}

// ノード番号は1から。0は入力なし。先行するノードだけを参照できる。
fn validate(nodes: &[Node], rate: u32, channels: u32, frames: usize) -> Result<(), usize> {
    if nodes.is_empty() || frames == 0 || frames > MAX_SAMPLES / channels as usize {
        return Err(1);
    }
    if nodes.len() > MAX_NODES {
        return Err(MAX_NODES + 1);
    }
    let mut widths = [0; MAX_NODES + 1];
    let mut total = frames * channels as usize;
    for (i, n) in nodes.iter().enumerate() {
        let id = i + 1;
        let (lo, hi) = n.bounds(rate).ok_or(id)?;
        if n.owner == 0
            || n.owner != nodes[0].owner
            || (n.key != 0
                && (matches!(n.kind, 6 | 8) || nodes[..i].iter().any(|old| old.key == n.key)))
            || n.source >= id
            || n.other >= id
            || n.low < lo
            || n.high > hi
            || !n.accepts(n.value)
            || !n.step.is_finite()
            || n.step < 0.0
            || (n.source == 0) != matches!(n.kind, 0 | 8)
            || (n.other != 0) != (n.kind == 6)
        {
            return Err(id);
        }
        let input = widths[n.source];
        widths[id] = match n.kind {
            0 | 8 => 1,
            1 if n.first > n.second || n.second >= n.third || n.third > frames => return Err(id),
            5 if input != 1 => return Err(id),
            5 => 2,
            6 if input != widths[n.other] => return Err(id),
            7 => {
                if n.first == 0
                    || n.first >= frames
                    || !(1..=32).contains(&n.second)
                    || n.third > 1
                    || (n.third == 1 && input != 2)
                {
                    return Err(id);
                }
                total += n.first * n.second * 2;
                if total > MAX_SAMPLES {
                    return Err(id);
                }
                input
            }
            _ => input,
        };
    }
    if widths[nodes.len()] != channels {
        return Err(nodes.len());
    }
    Ok(())
}

#[derive(Default)]
struct State {
    phase: f32,
    sample: [f32; 2],
    history: Vec<[f32; 2]>,
    target: f32,
    remaining: u32,
}

impl State {
    fn tick(&mut self, n: &mut Node, input: [f32; 2], other: [f32; 2], frame: usize, rate: f32) {
        if self.remaining != 0 {
            n.value += (self.target - n.value) / self.remaining as f32;
            self.remaining -= 1;
        }
        let x = n.value;
        self.sample = match n.kind {
            0 => {
                let wave = self.phase.sin();
                self.phase += TAU * x / rate;
                if self.phase >= TAU {
                    self.phase -= TAU;
                }
                [wave; 2]
            }
            1 => {
                let gain = if frame < n.first {
                    frame as f32 / n.first as f32
                } else if frame < n.second {
                    1.0 - (1.0 - x) * (frame - n.first) as f32 / (n.second - n.first) as f32
                } else if frame < n.third {
                    x * (n.third - frame) as f32 / (n.third - n.second) as f32
                } else {
                    0.0
                };
                input.map(|v| v * gain)
            }
            2 => input.map(|v| v * x),
            3 => {
                let gain = 10f32.powf(x / 20.0);
                input.map(|v| v * gain)
            }
            4 => {
                let k = 1.0 - (-TAU * x / rate).exp();
                std::array::from_fn(|c| self.sample[c] + k * (input[c] - self.sample[c]))
            }
            5 => {
                let angle = (x + 1.0) * FRAC_PI_4;
                [input[0] * angle.cos(), input[0] * angle.sin()]
            }
            6 => [input[0] + other[0], input[1] + other[1]],
            7 => {
                // 反射を再入力しない。過去の原音から有限個のタップを取る。
                let size = self.history.len();
                let mut out = input;
                let mut gain = x;
                for tap in 1..=n.second {
                    let pair = self.history[(frame + size - n.first * tap) % size];
                    let left = n.third * (tap % 2);
                    out[0] += gain * pair[left];
                    out[1] += gain * pair[1 - left];
                    gain *= x;
                }
                self.history[frame % size] = input;
                out
            }
            8 => [if frame == 0 { 1.0 } else { 0.0 }; 2],
            _ => unreachable!(),
        };
    }
}

pub(super) struct Synth {
    start: u64,
    pub(super) until: u64,
    nodes: Vec<Node>,
    states: Vec<State>,
    pcm: Vec<f32>,
}

impl Session {
    pub fn graph_issue(&self, nodes: &[Node], frames: u32) -> usize {
        validate(nodes, self.rate, self.channels, frames as usize)
            .err()
            .unwrap_or(0)
    }

    pub fn synth(&mut self, nodes: Vec<Node>, frames: u32, cue: Cue) -> Result<Voice, Error> {
        if cue.repeat || self.graph_issue(&nodes, frames) != 0 {
            return Err(Error::Invalid);
        }
        let mut states = Vec::with_capacity(nodes.len() + 1);
        states.push(State::default());
        for n in &nodes {
            let size = if n.kind == 7 { n.first * n.second } else { 0 };
            states.push(State {
                history: buffer(size)?,
                target: n.value,
                ..State::default()
            });
        }
        let mut synth = Box::new(Synth {
            start: cue.start,
            until: cue
                .start
                .checked_add(u64::from(frames))
                .ok_or(Error::Capacity)?,
            nodes,
            states,
            pcm: buffer(samples(frames.into(), self.channels)?)?,
        });
        let c = ffi::Cue {
            pcm: synth.pcm.as_mut_ptr(),
            frames: frames.into(),
            start: cue.start,
            fade: cue.fade,
            bus: cue.bus,
            repeat: 0,
            gain: cue.gain,
            pan: cue.pan,
        };
        let mut raw = ffi::Voice::default();
        check(unsafe { ffi::am_play_generated(self.mixer.as_ptr(), c, &mut raw) })?;
        self.voices[raw.slot as usize] = Some(Playing {
            generation: raw.generation,
            _data: None,
            synth: Some(synth),
        });
        Ok(Voice {
            session: self.id,
            raw,
        })
    }

    fn active_synth(&mut self, voice: Voice) -> Result<&mut Synth, Error> {
        if voice.session != self.id {
            return Err(Error::StaleId);
        }
        let now = self.next_frame();
        self.voices
            .get_mut(voice.raw.slot as usize)
            .and_then(Option::as_mut)
            .filter(|v| v.generation == voice.raw.generation)
            .and_then(|v| v.synth.as_deref_mut())
            .filter(|s| now < s.until)
            .ok_or(Error::StaleId)
    }

    pub fn adjust(&mut self, voice: Voice, id: usize, value: f32) -> Result<(), Error> {
        let duration = self.rate / 200;
        self.active_synth(voice)?.change(id, value, duration)
    }

    pub fn control(&mut self, voice: Voice, change: Change) -> Result<(), Error> {
        let synth = self.active_synth(voice)?;
        if change.key == 0 {
            return Err(Error::Invalid);
        }
        let index = synth
            .nodes
            .iter()
            .position(|n| n.owner == change.owner && n.key == change.key && n.kind == change.kind)
            .ok_or(Error::StaleId)?;
        synth.change(index + 1, change.value, change.frames)
    }
}

impl Synth {
    fn change(&mut self, id: usize, value: f32, frames: u32) -> Result<(), Error> {
        let n = self
            .nodes
            .get_mut(id.checked_sub(1).ok_or(Error::Invalid)?)
            .ok_or(Error::Invalid)?;
        if !n.accepts(value) {
            return Err(Error::Invalid);
        }
        if frames == 0 {
            n.value = value;
        }
        self.states[id].target = value;
        self.states[id].remaining = frames;
        Ok(())
    }
}

impl Session {
    pub(super) fn generate(&mut self, frames: u32) -> Result<(), Error> {
        let now = self.next_frame();
        let end = now.checked_add(frames.into()).ok_or(Error::Capacity)?;
        let channels = self.channels as usize;
        for v in self
            .voices
            .iter_mut()
            .flatten()
            .filter_map(|v| v.synth.as_mut())
        {
            let first = now.saturating_sub(v.start) as usize;
            let last = end.min(v.until).saturating_sub(v.start) as usize;
            for frame in first..last {
                for (i, n) in v.nodes.iter_mut().enumerate() {
                    let input = v.states[n.source].sample;
                    let other = v.states[n.other].sample;
                    v.states[i + 1].tick(n, input, other, frame, self.rate as f32);
                }
                let pair = v.states[v.nodes.len()].sample;
                if !pair.iter().all(|x| x.is_finite()) {
                    return Err(Error::Invalid);
                }
                // C が保持する基底ポインタは固定。読取りと書込みは同じスレッドで直列化する。
                for (c, sample) in pair.iter().take(channels).enumerate() {
                    unsafe { v.pcm.as_mut_ptr().add(frame * channels + c).write(*sample) };
                }
            }
        }
        Ok(())
    }
}
