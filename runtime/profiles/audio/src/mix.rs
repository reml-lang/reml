//! 望むループの集合を、前回受理された集合との差分に変換する。
use super::{check, ffi, Clip, Error, Playing, Session, Voice};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
pub struct Layer {
    pub clip: Clip,
    pub bus: u32,
    pub exit_fade: u64,
}

pub struct Mix<K> {
    session: u64,
    epoch: u64,
    active: BTreeMap<K, (Layer, Voice)>,
}

impl<K: Ord> Mix<K> {
    pub fn new(session: &Session) -> Self {
        Self {
            session: session.id,
            epoch: session.mix_epoch,
            active: BTreeMap::new(),
        }
    }

    /// 同じキー・素材・バスなら再生位置を保持し、退出時間だけを更新する。
    pub fn apply(
        &mut self,
        session: &mut Session,
        desired: impl IntoIterator<Item = (K, Layer)>,
    ) -> Result<(), Error> {
        if self.session != session.id {
            return Err(Error::StaleId);
        }
        if self.epoch != session.mix_epoch {
            self.active.clear();
            self.epoch = session.mix_epoch;
        }
        let mut next = BTreeMap::new();
        let mut entries = Vec::new();
        let mut assets = Vec::new();
        let now = session.next_frame();
        for (key, layer) in desired {
            session.asset(layer.clip)?;
            if next.contains_key(&key) || layer.exit_fade >= u64::MAX - now {
                return Err(Error::Invalid);
            }
            if next.len() >= session.voices.len() {
                return Err(Error::Capacity);
            }
            let mut voice = Voice {
                session: session.id,
                raw: ffi::Voice::default(),
            };
            if let Some((old, current)) = self.active.get(&key) {
                if old.clip == layer.clip && old.bus == layer.bus {
                    voice = *current;
                }
            }
            next.insert(key, (layer, voice));
        }
        // 挿入順と照合順が異なっても、作成された ID は同じキーに対応させる。
        for (layer, voice) in next.values() {
            if voice.raw.generation != 0 {
                continue;
            }
            let pcm = session
                .asset(layer.clip)?
                .data
                .clone()
                .ok_or(Error::StaleId)?;
            entries.push(ffi::Cue {
                pcm: pcm.as_ptr(),
                frames: (pcm.len() / session.channels as usize) as u64,
                start: now,
                fade: 0,
                bus: layer.bus,
                repeat: 1,
                gain: 1.0,
                pan: 0.0,
            });
            assets.push(pcm);
        }
        let exits: Vec<_> = self
            .active
            .iter()
            .filter_map(|(key, (layer, voice))| {
                if next.get(key).is_some_and(|(_, v)| v == voice) {
                    return None;
                }
                Some(ffi::Exit {
                    voice: voice.raw,
                    fade: layer.exit_fade,
                })
            })
            .collect();
        if !entries.is_empty() || !exits.is_empty() {
            let mut added = vec![ffi::Voice::default(); entries.len()];
            check(unsafe {
                ffi::am_change_loops(
                    session.mixer.as_ptr(),
                    exits.as_ptr(),
                    exits.len() as u32,
                    entries.as_ptr(),
                    added.as_mut_ptr(),
                    entries.len() as u32,
                )
            })?;
            for ((_, voice), (raw, pcm)) in next
                .values_mut()
                .filter(|(_, v)| v.raw.generation == 0)
                .zip(added.into_iter().zip(assets))
            {
                voice.raw = raw;
                session.voices[raw.slot as usize] = Some(Playing {
                    generation: raw.generation,
                    _data: Some(pcm),
                    synth: None,
                });
            }
        }
        self.active = next;
        Ok(())
    }
}

impl Session {
    /// Reml のキーを利用者が指定した安定した整数に写した後の照合。
    pub fn apply_mix(&mut self, desired: Vec<(i64, Layer)>) -> Result<(), Error> {
        let mut mix = self.keyed_mix.take().unwrap_or_else(|| Mix::new(self));
        let result = mix.apply(self, desired);
        self.keyed_mix = Some(mix);
        result
    }

    /// 同じ出力バスへの指示は、基準音量に対する一つの包絡線を更新する。
    pub fn duck(
        &mut self,
        bus: u32,
        db: f32,
        attack: u32,
        hold: u32,
        release: u32,
    ) -> Result<(), Error> {
        if !db.is_finite() || db > 0.0 {
            return Err(Error::Invalid);
        }
        check(unsafe {
            ffi::am_duck(
                self.mixer.as_ptr(),
                bus,
                10f32.powf(db / 20.0),
                attack,
                hold,
                release,
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile_audio::EventKind;

    #[test]
    fn changes_are_atomic_and_keep_position() {
        let mut s = Session::offline(48000, 1, 2, 1, 2).unwrap();
        let mut mix = Mix::new(&s);
        let a = Layer {
            clip: s.clip(vec![0.25, 0.5]).unwrap(),
            bus: 0,
            exit_fade: 2,
        };
        let b = Layer {
            clip: s.clip(vec![1.0]).unwrap(),
            ..a
        };
        mix.apply(&mut s, [("music", a)]).unwrap();
        let mut sample = [0.0];
        s.render(&mut sample).unwrap();
        let start = s.poll().unwrap();
        assert_eq!(start.kind, EventKind::Started);
        mix.apply(&mut s, [("music", a)]).unwrap();
        assert_eq!(
            mix.apply(&mut s, [("music", b), ("music", a)]),
            Err(Error::Invalid)
        );
        assert_eq!(
            mix.apply(&mut s, [("music", b), ("other", a)]),
            Err(Error::Capacity)
        );
        assert_eq!(
            mix.apply(&mut s, [("music", Layer { bus: 1, ..a })]),
            Err(Error::Invalid)
        );
        s.render(&mut sample).unwrap();
        assert_eq!(sample, [0.5]);
        assert!(s.poll().is_none());
        mix.apply(&mut s, [("music", b)]).unwrap();
        s.release(a.clip).unwrap();
        let mut out = [0.0; 3];
        s.render(&mut out).unwrap();
        assert_eq!(out, [1.25, 1.25, 1.0]);
        assert_eq!(s.poll().unwrap().kind, EventKind::Started);
        let stop = s.poll().unwrap();
        assert_eq!(
            (stop.kind, stop.voice, stop.frame),
            (EventKind::Stopped, start.voice, 4)
        );
        s.stop_all();
        s.poll().unwrap();
        mix.apply(&mut s, [("music", b)]).unwrap();
        s.render(&mut sample).unwrap();
        assert_eq!(sample, [1.0]);
        assert_eq!(s.poll().unwrap().kind, EventKind::Started);
    }

    #[test]
    fn repeated_duck_uses_current_base() {
        let mut s = Session::offline(48000, 1, 1, 1, 1).unwrap();
        let mut mix = Mix::new(&s);
        let layer = Layer {
            clip: s.clip(vec![1.0]).unwrap(),
            bus: 0,
            exit_fade: 0,
        };
        mix.apply(&mut s, [(0, layer)]).unwrap();
        let duck = |s: &mut Session| s.duck(0, -9.0, 1920, 6720, 17280).unwrap();
        duck(&mut s);
        s.render(&mut [0.0; 1920]).unwrap();
        duck(&mut s);
        let mut low = [0.0];
        s.render(&mut low).unwrap();
        assert!((low[0] - 10f32.powf(-9.0 / 20.0)).abs() < 1e-6);
        s.bus_gain(0, 0.5).unwrap();
        let mut out = vec![0.0; 24000];
        s.render(&mut out).unwrap();
        assert!((out[6719] - low[0] * 0.5).abs() < 1e-6);
        assert_eq!(out[23999], 0.5);
    }
}
