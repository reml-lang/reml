//! MIR の値とネイティブ音声セッションの変換。実機の可否は各実行のホストと権限から渡す。
use reml_contracts::stdlib::v3::GraphicsProfileProvider;
use reml_interpreter::{MirAudioHandle, MirDiagnostic, MirValue as V};
use reml_runtime::profile_audio::{track::TrackId, Clip, Cue, Error, Session, Voice};
use std::cell::RefCell;

fn variant(name: &str, args: Vec<V>) -> V {
    V::Constructor {
        name: name.to_owned(),
        args,
    }
}

fn record<const N: usize>(fields: [(&str, V); N]) -> V {
    V::Record(
        fields
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    )
}

fn field<'a>(record: &'a V, key: &str) -> Result<&'a V, Error> {
    let V::Record(fields) = record else {
        return Err(Error::Invalid);
    };
    fields.get(key).ok_or(Error::Invalid)
}

fn number<T: TryFrom<i128>>(v: &V) -> Result<T, Error> {
    let V::Int(n) = v else {
        return Err(Error::Invalid);
    };
    T::try_from(*n).map_err(|_| Error::Invalid)
}

fn handle<T: 'static>(value: T) -> V {
    V::AudioHandle(MirAudioHandle::new(value))
}

fn get<T: 'static>(value: &V) -> Result<&T, Error> {
    let V::AudioHandle(h) = value else {
        return Err(Error::Invalid);
    };
    h.get().ok_or(Error::StaleId)
}

fn cue(value: &V) -> Result<Cue, Error> {
    let (V::Bool(repeat), V::Float(gain), V::Float(pan)) = (
        field(value, "repeat")?,
        field(value, "gain")?,
        field(value, "pan")?,
    ) else {
        return Err(Error::Invalid);
    };
    Ok(Cue {
        start: number(field(value, "start")?)?,
        repeat: *repeat,
        gain: *gain as f32,
        pan: *pan as f32,
        fade: number(field(value, "fade")?)?,
        bus: number(field(value, "bus")?)?,
    })
}

fn graph(items: &[V]) -> Result<Vec<reml_runtime::profile_audio::graph::Node>, Error> {
    let float = |value: &V| match value {
        V::Float(f) => Ok(*f as f32),
        _ => Err(Error::Invalid),
    };
    items
        .iter()
        .take(65)
        .map(|item| {
            Ok(reml_runtime::profile_audio::graph::Node {
                owner: number(field(item, "owner")?)?,
                key: number(field(item, "key")?)?,
                kind: number(field(item, "kind")?)?,
                source: number(field(item, "source")?)?,
                other: number(field(item, "other")?)?,
                value: float(field(item, "value")?)?,
                low: float(field(item, "low")?)?,
                high: float(field(item, "high")?)?,
                step: float(field(item, "step")?)?,
                first: number(field(item, "first")?)?,
                second: number(field(item, "second")?)?,
                third: number(field(item, "third")?)?,
            })
        })
        .collect()
}

fn operation(
    name: &str,
    args: &[V],
    provider: GraphicsProfileProvider,
    granted: bool,
) -> Result<V, Error> {
    let Some((first, tail)) = args.split_first() else {
        return Err(Error::Invalid);
    };
    if name == "profile.audio.offline" && tail.is_empty() {
        let read = |key| number(field(first, key)?);
        let session = Session::offline(
            read("rate")?,
            read("channels")?,
            read("voices")?,
            read("buses")?,
            read("clips")?,
        )?;
        return Ok(handle(RefCell::new(Some(session))));
    }
    use reml_runtime::profile_audio::input::{Stop, Take, TakeId};
    if let ("profile.audio.save_take", [V::String(path)]) = (name, tail) {
        let saved = get::<RefCell<Take>>(first)?
            .try_borrow_mut()
            .map_err(|_| Error::Invalid)?
            .save(path.as_ref(), granted)?;
        return Ok(record([
            ("id", handle(saved.id)),
            ("frames", V::Int(saved.frames as i128)),
            ("clipped", V::Int(saved.clipped.into())),
        ]));
    }
    if let ("profile.audio.waveform", [columns]) = (name, tail) {
        let ranges = get::<RefCell<Take>>(first)?
            .try_borrow()
            .map_err(|_| Error::Invalid)?
            .waveform(number(columns)?);
        return Ok(V::Array(
            ranges
                .into_iter()
                .map(|(low, high)| {
                    record([
                        ("low", V::Float(low as f64)),
                        ("high", V::Float(high as f64)),
                    ])
                })
                .collect(),
        ));
    }
    let mut owner = get::<RefCell<Option<Session>>>(first)?
        .try_borrow_mut()
        .map_err(|_| Error::Invalid)?;
    if name == "profile.audio.close" && tail.is_empty() {
        owner.take().ok_or(Error::StaleId)?;
        return Ok(V::Unit);
    }
    let session = owner.as_mut().ok_or(Error::StaleId)?;
    match (name, tail) {
        ("profile.audio.start_input", [frames]) => session
            .start_interpreted_input(provider, granted, number(frames)?)
            .map(handle),
        ("profile.audio.input_level", [id]) => {
            let (frames, peak) = session.input_level(*get::<TakeId>(id)?)?;
            Ok(record([
                ("frames", V::Int(frames as i128)),
                ("peak", V::Float(peak as f64)),
            ]))
        }
        ("profile.audio.finish_input", [id, mode]) => {
            let stop = Stop::from_mode(number::<u8>(mode)?)?;
            let Some(take) = session.finish_input(*get::<TakeId>(id)?, stop)? else {
                return Ok(variant("None", vec![]));
            };
            let gaps = take
                .gaps
                .iter()
                .map(|g| {
                    record([
                        ("start", V::Int(g.start as i128)),
                        ("frames", V::Int(g.frames as i128)),
                    ])
                })
                .collect();
            let (id, frames, reason, recoverable) =
                (take.id, take.frames(), take.reason, take.recoverable());
            Ok(variant(
                "Some",
                vec![record([
                    ("id", handle(id)),
                    ("take", handle(RefCell::new(take))),
                    ("frames", V::Int(frames as i128)),
                    (
                        "reason",
                        variant(&format!("AudioTakeReason::{reason:?}"), vec![]),
                    ),
                    ("gaps", V::Array(gaps)),
                    ("recoverable", V::Bool(recoverable)),
                ])],
            ))
        }
        ("profile.audio.open_track", [V::String(path)]) => {
            session.open_track(path, granted).map(handle)
        }
        ("profile.audio.track_position", [track]) => {
            let p = session.track(*get::<TrackId>(track)?)?.position();
            let (start, count) = p.last_gap.unwrap_or_default();
            Ok(record([
                ("frame", V::Int(p.frame.into())),
                ("length", V::Int(p.length.into())),
                ("paused", V::Bool(p.paused)),
                ("missing", V::Int(p.missing.into())),
                ("gap_start", V::Int(start.into())),
                ("gap_length", V::Int(count.into())),
            ]))
        }
        ("profile.audio.seek_track", [track, frame]) => {
            session
                .track(*get::<TrackId>(track)?)?
                .seek(number(frame)?)?;
            Ok(V::Unit)
        }
        ("profile.audio.pause_track", [track, V::Bool(paused)]) => {
            session.track(*get::<TrackId>(track)?)?.pause(*paused);
            Ok(V::Unit)
        }
        ("profile.audio.remove_track", [track]) => session
            .remove_track(*get::<TrackId>(track)?)
            .map(|_| V::Unit),
        ("profile.audio.read_block", [clip, start, frames]) => {
            let start = number(start)?;
            let (rate, channels, pcm) =
                session.read_block(*get::<Clip>(clip)?, start, number(frames)?)?;
            Ok(record([
                ("start", V::Int(start as i128)),
                ("rate", V::Int(rate.into())),
                ("channels", V::Int(channels.into())),
                (
                    "samples",
                    V::Array(pcm.into_iter().map(|x| V::Float(x.into())).collect()),
                ),
            ]))
        }
        ("profile.audio.block_clip", [block]) => {
            let _start: usize = number(field(block, "start")?)?;
            let V::Array(data) = field(block, "samples")? else {
                return Err(Error::Invalid);
            };
            if data.len() > 2 * reml_runtime::profile_audio::processor::BLOCK_LIMIT {
                return Err(Error::Capacity);
            }
            let pcm = data
                .iter()
                .map(|x| match x {
                    V::Float(value) => Ok(*value as f32),
                    _ => Err(Error::Invalid),
                })
                .collect::<Result<Vec<_>, _>>()?;
            session
                .block_clip(
                    number(field(block, "rate")?)?,
                    number(field(block, "channels")?)?,
                    pcm,
                )
                .map(handle)
        }
        ("profile.audio.check_graph", [V::Array(items), frames]) => Ok(V::Int(
            session.graph_issue(&graph(items)?, number(frames)?) as i128,
        )),
        ("profile.audio.synth", [V::Array(items), frames, options]) => session
            .synth(graph(items)?, number(frames)?, cue(options)?)
            .map(handle),
        ("profile.audio.control", [voice, change]) => {
            let V::Float(value) = field(change, "value")? else {
                return Err(Error::Invalid);
            };
            let change = reml_runtime::profile_audio::graph::Change {
                owner: number(field(change, "owner")?)?,
                key: number(field(change, "key")?)?,
                kind: number(field(change, "kind")?)?,
                value: *value as f32,
                frames: number(field(change, "frames")?)?,
            };
            session
                .control(*get::<Voice>(voice)?, change)
                .map(|_| V::Unit)
        }
        ("profile.audio.adjust", [voice, node, V::Float(value)]) => session
            .adjust(*get::<Voice>(voice)?, number(node)?, *value as f32)
            .map(|_| V::Unit),
        ("profile.audio.apply_mix", [V::Array(items)]) => {
            let mut desired = Vec::with_capacity(items.len());
            for item in items {
                desired.push((
                    number(field(item, "key")?)?,
                    reml_runtime::profile_audio::mix::Layer {
                        clip: *get::<Clip>(field(item, "clip")?)?,
                        bus: number(field(item, "bus")?)?,
                        exit_fade: number(field(item, "exit_fade")?)?,
                    },
                ));
            }
            session.apply_mix(desired).map(|_| V::Unit)
        }
        ("profile.audio.bus_gain", [bus, V::Float(gain)]) => session
            .bus_gain(number(bus)?, *gain as f32)
            .map(|_| V::Unit),
        ("profile.audio.duck", [bus, env]) => {
            let V::Float(db) = field(env, "db")? else {
                return Err(Error::Invalid);
            };
            session
                .duck(
                    number(bus)?,
                    *db as f32,
                    number(field(env, "attack")?)?,
                    number(field(env, "hold")?)?,
                    number(field(env, "release")?)?,
                )
                .map(|_| V::Unit)
        }
        ("profile.audio.decode", [V::ByteBuffer(bytes)]) => {
            Ok(handle(session.decode_wav(&bytes.snapshot())?))
        }
        ("profile.audio.play", [clip, options]) => {
            Ok(handle(session.play(*get::<Clip>(clip)?, cue(options)?)?))
        }
        ("profile.audio.connect_output", []) => session
            .connect_interpreted_output(provider, granted)
            .map(|_| V::Unit),
        ("profile.audio.disconnect_output", []) => session.disconnect_output().map(|_| V::Unit),
        ("profile.audio.queue_output", [length]) => {
            session.queue_output(number(length)?).map(|_| V::Unit)
        }
        ("profile.audio.write_chunk", [V::String(path), length, V::Bool(last)]) => {
            let clipped = session.write_chunk(path.as_ref(), number(length)?, *last, granted)?;
            Ok(V::Int(clipped.into()))
        }
        ("profile.audio.pump", [length]) => Ok(V::Int(session.pump(number(length)?)?.into())),
        ("profile.audio.wait_output", [length]) => {
            session.wait_output(number(length)?).map(|_| V::Unit)
        }
        ("profile.audio.next_frame", []) => Ok(V::Int(session.next_frame().into())),
        ("profile.audio.stop", [voice, frame]) => session
            .stop(*get::<Voice>(voice)?, number(frame)?)
            .map(|_| V::Unit),
        ("profile.audio.stop_all", []) => {
            session.stop_all();
            Ok(V::Unit)
        }
        ("profile.audio.release", [clip]) => session.release(*get::<Clip>(clip)?).map(|_| V::Unit),
        ("profile.audio.render_wav", [length]) => {
            let (bytes, clipped) = session.render_wav(number(length)?)?;
            Ok(record([
                ("wav", V::ByteBuffer(bytes.into())),
                ("clipped", V::Int(clipped.into())),
            ]))
        }
        ("profile.audio.poll", []) => Ok(match session.poll() {
            None => variant("None", vec![]),
            Some(event) => variant(
                "Some",
                vec![record([
                    ("voice", handle(event.voice)),
                    ("frame", V::Int(event.frame.into())),
                    (
                        "kind",
                        variant(&format!("AudioEventKind::{:?}", event.kind), vec![]),
                    ),
                ])],
            ),
        }),
        _ => Err(Error::Invalid),
    }
}

pub(super) fn dispatch(
    name: &str,
    args: &[V],
    provider: GraphicsProfileProvider,
    granted: bool,
) -> Result<V, MirDiagnostic> {
    Ok(match operation(name, args, provider, granted) {
        Ok(value) => variant("Ok", vec![value]),
        Err(error) => {
            let (code, message) = error.diagnostic();
            variant(
                "Err",
                vec![record([
                    (
                        "kind",
                        variant(&format!("AudioErrorKind::{error:?}"), vec![]),
                    ),
                    ("code", V::String(code.to_owned())),
                    ("message", V::String(message.to_owned())),
                    ("context", V::Map(vec![])),
                ])],
            )
        }
    })
}
