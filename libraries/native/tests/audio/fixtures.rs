//! S0・V1 用の機器に依存しない入力と期待値。製品の復号器やミキサーは使わない。
use std::env;
use std::fs;
use std::io;
use std::path::Path;

const PULSES: [usize; 7] = [0, 63, 64, 127, 128, 255, 256];
const FRAMES: usize = 320;
const LEFT: i16 = 8192;
const RIGHT: i16 = -16384;

// 小さな固定長試験用の RIFF。左右は同じ時刻の順に交互に並べる。
fn pcm16(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
    assert!(matches!(channels, 1 | 2));
    assert_eq!(samples.len() % usize::from(channels), 0);
    let bytes = u32::try_from(samples.len() * 2).unwrap();
    let stride = channels * 2;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16_u32.to_le_bytes());
    wav.extend(1_u16.to_le_bytes());
    wav.extend(channels.to_le_bytes());
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * u32::from(stride)).to_le_bytes());
    wav.extend(stride.to_le_bytes());
    wav.extend(16_u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    wav.extend(samples.iter().flat_map(|v| v.to_le_bytes()));
    wav
}

// 操作列を再実行せず、数学的に定めた区間と標本値から期待波形を作る。
fn expected(name: &str, frame: usize) -> [i16; 2] {
    match name {
        "edges" if PULSES.contains(&frame) => [LEFT, RIGHT],
        "gate" if (63..128).contains(&frame) => [LEFT, LEFT],
        "overlap" if frame == 127 => [32767, 32767],
        "loop" if (63..128).contains(&frame) => {
            let value = [0, LEFT, 0, -LEFT][(frame - 63) % 4];
            [value, value]
        }
        "fade" if (64..128).contains(&frame) => [((128 - frame) * 128) as i16; 2],
        _ => [0, 0],
    }
}

fn generate(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    for rate in [44100, 48000] {
        for channels in [1, 2] {
            let signal: Vec<_> = (0..FRAMES)
                .flat_map(|i| expected("edges", i).into_iter().take(usize::from(channels)))
                .collect();
            let bytes = pcm16(rate, channels, &signal);
            fs::write(dir.join(format!("edges-{rate}-{channels}.wav")), &bytes)?;
        }
    }

    for (name, samples) in [
        ("pulse", &[LEFT, RIGHT][..]),
        ("hold", &[LEFT, LEFT]),
        ("loud", &[24576, 24576]),
        ("silence", &[0, 0]),
        ("cycle", &[0, 0, LEFT, LEFT, 0, 0, -LEFT, -LEFT]),
    ] {
        fs::write(dir.join(format!("{name}.wav")), pcm16(48000, 2, samples))?;
    }
    let mut invalid = pcm16(48000, 2, &[LEFT, RIGHT]);
    fs::write(dir.join("truncated.wav"), &invalid[..47])?;
    invalid[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
    fs::write(dir.join("oversize.wav"), invalid)?;

    let mut commands = String::from("case,voice,clip,start,stop,repeat,cancel,fade_frames\n");
    let mut events = String::from("case,voice,frame,event\n");
    for (id, start) in PULSES.iter().enumerate() {
        commands.push_str(&format!("edges,{id},pulse,{start},-,0,0,0\n"));
        events.push_str(&format!(
            "edges,{id},{start},start\nedges,{id},{},end\n",
            start + 1
        ));
    }
    commands.push_str(concat!(
        "gate,0,hold,63,128,1,0,0\n",
        "gate,1,loud,64,-,0,1,0\n",
        "overlap,0,loud,127,-,0,0,0\n",
        "overlap,1,loud,127,-,0,0,0\n",
        "loop,0,cycle,63,128,1,0,0\n",
        "fade,0,hold,64,128,1,0,64\n",
    ));
    events.push_str(concat!(
        "gate,1,0,cancel\ngate,0,63,start\ngate,0,128,stop\n",
        "overlap,0,127,start\noverlap,1,127,start\n",
        "overlap,0,128,end\noverlap,1,128,end\n",
        "loop,0,63,start\nloop,0,128,stop\n",
        "fade,0,64,start\nfade,0,128,stop\n",
    ));
    fs::write(dir.join("commands.csv"), commands)?;
    fs::write(dir.join("events.csv"), events)?;
    for name in ["edges", "gate", "overlap", "loop", "fade"] {
        let samples: Vec<_> = (0..FRAMES).flat_map(|i| expected(name, i)).collect();
        fs::write(
            dir.join(format!("expected-{name}.wav")),
            pcm16(48000, 2, &samples),
        )?;
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let dir = env::args_os().nth(1).expect("出力先を指定してください");
    generate(Path::new(&dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_and_signed_stereo() {
        let wav = pcm16(48000, 2, &[LEFT, RIGHT]);
        assert_eq!(wav.len(), 48);
        assert_eq!(&wav[4..8], &[40, 0, 0, 0]);
        assert_eq!(&wav[24..28], &[128, 187, 0, 0]);
        assert_eq!(&wav[32..36], &[4, 0, 16, 0]);
        assert_eq!(&wav[40..], &[4, 0, 0, 0, 0, 32, 0, 192]);
    }

    #[test]
    fn boundaries_and_levels() {
        assert_eq!(
            (0..FRAMES)
                .filter(|&i| expected("edges", i) != [0; 2])
                .count(),
            7
        );
        assert_eq!(
            (0..FRAMES)
                .filter(|&i| expected("gate", i) != [0; 2])
                .count(),
            65
        );
        assert_eq!(expected("loop", 66), [-8192; 2]);
        assert_eq!(expected("loop", 68), [8192; 2]);
        assert_eq!(expected("loop", 128), [0; 2]);
        assert_eq!(expected("fade", 64), [8192; 2]);
        assert_eq!(expected("fade", 96), [4096; 2]);
        assert_eq!(expected("fade", 127), [128; 2]);
        assert_eq!(expected("fade", 128), [0; 2]);
        assert_eq!(expected("overlap", 127), [i16::MAX; 2]);
    }
}
