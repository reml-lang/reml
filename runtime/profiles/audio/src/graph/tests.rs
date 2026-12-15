use super::*;

fn session() -> Session {
    Session::offline(48000, 2, 32, 1, 2).unwrap()
}

fn node(kind: u32, source: usize, value: f32) -> Node {
    Node {
        owner: 1,
        kind,
        source,
        value,
        low: value,
        high: value,
        ..Node::default()
    }
}

fn star() -> Vec<Node> {
    vec![
        node(0, 0, 880.0),
        Node {
            first: 384,
            second: 31200,
            third: 31680,
            ..node(1, 1, 0.1)
        },
        node(4, 2, 6000.0),
        node(3, 3, -12.0),
        Node {
            low: -1.0,
            high: 1.0,
            step: 0.1,
            ..node(5, 4, -1.0)
        },
    ]
}

#[test]
fn graph_reports_node_and_preserves_slots() {
    let mut s = session();
    for (i, bad) in [
        (
            0,
            Node {
                owner: 0,
                ..star()[0]
            },
        ),
        (
            1,
            Node {
                owner: 2,
                ..star()[1]
            },
        ),
        (
            1,
            Node {
                source: 3,
                ..star()[1]
            },
        ),
        (
            1,
            Node {
                source: 2,
                ..star()[1]
            },
        ),
        (
            2,
            Node {
                value: f32::NAN,
                ..star()[2]
            },
        ),
        (3, node(5, 3, 0.0)),
    ] {
        let mut nodes = star();
        nodes[i] = bad;
        assert_eq!(s.graph_issue(&nodes, 31680), if i == 3 { 5 } else { i + 1 });
        assert_eq!(s.synth(nodes, 31680, Cue::at(0)), Err(Error::Invalid));
    }
    assert_eq!(s.graph_issue(&vec![node(8, 0, 0.0); 65], 100), 65);
    assert_eq!(s.graph_issue(&star(), 31679), 2);
    assert_eq!(s.graph_issue(&star(), 31680), 0);
    let mut broken = star();
    broken.push(Node {
        other: 1,
        ..node(6, 5, 0.0)
    });
    assert_eq!(s.graph_issue(&broken, 31680), 6);
    assert!(s.poll().is_none());
}

#[test]
fn star_envelope_voice_order_and_partition() {
    let mut state = State::default();
    let mut shape = star()[1];
    for (i, target) in [(0, 0.0), (384, 1.0), (31200, 0.1), (31680, 0.0)] {
        state.tick(&mut shape, [1.0; 2], [0.0; 2], i, 48000.0);
        assert!((state.sample[0] - target).abs() < 1e-6);
    }
    let render = |chunk: usize| {
        let mut s = session();
        let a = s.synth(star(), 31680, Cue::at(0)).unwrap();
        let b = s.synth(star(), 31680, Cue::at(97)).unwrap();
        assert_eq!(s.adjust(b, 5, 1.1), Err(Error::Invalid));
        assert_eq!(s.adjust(b, 5, 0.05), Err(Error::Invalid));
        assert_eq!(session().adjust(b, 5, 0.5), Err(Error::StaleId));
        s.adjust(b, 5, 1.0).unwrap();
        let mut pcm = vec![0.0; 64000];
        for block in pcm.chunks_mut(chunk * 2) {
            s.render(block).unwrap();
        }
        for (voice, frame) in [(a, 0), (b, 97), (a, 31680), (b, 31777)] {
            let e = s.poll().unwrap();
            assert_eq!((e.voice, e.frame), (voice, frame));
        }
        assert_eq!(s.adjust(b, 5, 0.5), Err(Error::StaleId));
        assert!(pcm[0..194].chunks(2).all(|p| p[1] == 0.0));
        assert!(pcm[2000..].chunks(2).any(|p| p[1].abs() > 0.01));
        pcm
    };
    let expected = render(32000);
    for n in [1, 63, 127, 256, 512, 2048] {
        let actual = render(n);
        let err = actual
            .iter()
            .zip(&expected)
            .map(|(a, b)| (a - b).abs())
            .fold(0f32, f32::max);
        assert!(err < 1e-6, "分割 {n}, 最大誤差 {err}");
    }
}

#[test]
fn shared_signal_advanced_once_and_finite_cross_taps() {
    let mut s = session();
    let graph = vec![
        node(8, 0, 0.0),
        node(2, 1, 0.25),
        Node {
            other: 2,
            ..node(6, 2, 0.0)
        },
        node(5, 3, -1.0),
        Node {
            first: 4,
            second: 3,
            third: 1,
            ..node(7, 4, 0.5)
        },
    ];
    s.synth(graph, 20, Cue::at(0)).unwrap();
    let mut pcm = [0.0; 40];
    s.render(&mut pcm).unwrap();
    let mut expected = [0.0; 40];
    for (i, v) in [(0, 0.5), (9, 0.25), (16, 0.125), (25, 0.0625)] {
        expected[i] = v;
    }
    assert_eq!(pcm, expected);
    let mut t = session();
    let graph = vec![
        node(0, 0, 12000.0),
        node(2, 1, 0.25),
        Node {
            other: 2,
            ..node(6, 2, 0.0)
        },
        node(5, 3, -1.0),
    ];
    t.synth(graph, 20, Cue::at(0)).unwrap();
    t.render(&mut pcm).unwrap();
    assert!((pcm[2] - 0.5).abs() < 1e-6);
}

#[test]
fn two_songs_and_gui_have_independent_clocks() {
    let mut s = session();
    let sound = s.clip(vec![0.125; 12]).unwrap();
    let a = s.play(sound, Cue::at(12)).unwrap();
    let b = s.play(sound, Cue::at(18)).unwrap();
    let gui = s.play(sound, Cue::at(8)).unwrap();
    s.stop(a, 0).unwrap();
    let mut pcm = [0.0; 60];
    s.render(&mut pcm).unwrap();
    let started: Vec<_> = std::iter::from_fn(|| s.poll())
        .filter(|e| e.kind == super::super::EventKind::Started)
        .map(|e| e.voice)
        .collect();
    assert_eq!(started, [gui, b]);
}

#[test]
fn virtual_output_matches_file_through_pan_and_echo() {
    use reml_contracts::stdlib::v3::GraphicsProfileProvider;
    let mut file = session();
    let mut live = session();
    let mut nodes = star();
    nodes.push(Node {
        first: 18000,
        second: 3,
        third: 1,
        ..node(7, 5, 0.45)
    });
    let a = file.synth(nodes.clone(), 85680, Cue::at(0)).unwrap();
    let b = live.synth(nodes, 85680, Cue::at(0)).unwrap();
    live.connect_interpreted_output(GraphicsProfileProvider::Conformance, false)
        .unwrap();
    let mut offset = 0;
    let mut pcm = Vec::new();
    for frames in [12000, 73680] {
        if offset > 0 {
            file.adjust(a, 5, 1.0).unwrap();
            live.adjust(b, 5, 1.0).unwrap();
        }
        let (bytes, clipped) = file.render_wav(frames).unwrap();
        assert_eq!(clipped, 0);
        let mut remaining = frames;
        while remaining > 0 {
            let count = remaining.min(2048);
            live.wait_output(count).unwrap();
            pcm.extend(
                live.output
                    .as_ref()
                    .unwrap()
                    .recent_samples(count as usize * 2),
            );
            remaining -= count;
        }
        for (pair, &x) in bytes[44..].chunks_exact(2).zip(&pcm[offset..]) {
            let encoded = i16::from_le_bytes([pair[0], pair[1]]) as f32;
            assert!((encoded - x * 32768.0).abs() <= 1.0);
        }
        offset = pcm.len();
    }
    assert_eq!(pcm.len(), 85680 * 2);
    live.disconnect_output().unwrap();
}

#[test]
fn keyed_control_follows_nodes_and_retargets_from_the_current_value() {
    let mut s = session();
    let mut nodes = star();
    nodes[4].key = 17;
    let pan = Change {
        owner: 1,
        key: 17,
        kind: 5,
        value: 1.0,
        frames: 4,
    };
    let voice = s.synth(nodes.clone(), 32000, Cue::at(0)).unwrap();
    s.control(voice, pan).unwrap();
    s.render(&mut [0.0; 4]).unwrap();
    assert_eq!(s.active_synth(voice).unwrap().nodes[4].value, 0.0);
    s.control(
        voice,
        Change {
            value: -1.0,
            frames: 2,
            ..pan
        },
    )
    .unwrap();
    s.render(&mut [0.0; 2]).unwrap();
    assert_eq!(s.active_synth(voice).unwrap().nodes[4].value, -0.5);
    s.render(&mut [0.0; 2]).unwrap();
    assert_eq!(s.active_synth(voice).unwrap().nodes[4].value, -1.0);
    for change in [
        Change { owner: 2, ..pan },
        Change { key: 77, ..pan },
        Change { kind: 2, ..pan },
    ] {
        assert_eq!(s.control(voice, change), Err(Error::StaleId));
    }
    for value in [f32::NAN, f32::INFINITY, -1.1, 0.05] {
        assert_eq!(
            s.control(voice, Change { value, ..pan }),
            Err(Error::Invalid)
        );
    }
    s.stop(voice, 8).unwrap();
    s.render(&mut [0.0; 8]).unwrap();
    assert_eq!(s.control(voice, pan), Err(Error::StaleId));
    nodes.insert(4, node(2, 4, 1.0));
    nodes[5].source = 5;
    let next = s.synth(nodes.clone(), 32000, Cue::at(8)).unwrap();
    s.control(next, Change { frames: 0, ..pan }).unwrap();
    assert_eq!(s.active_synth(next).unwrap().nodes[5].value, 1.0);
    nodes[3].key = 17;
    assert_eq!(s.graph_issue(&nodes, 32000), 6);
    s.stop_all();
    assert_eq!(s.control(next, pan), Err(Error::StaleId));
}
