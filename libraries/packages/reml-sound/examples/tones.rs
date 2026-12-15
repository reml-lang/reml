//! サンプル用の短い音を、指定した新規ディレクトリに生成する。
use std::f64::consts::TAU;
use std::fs::{create_dir, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

const RATE: u32 = 48000;

fn melody(path: &Path, notes: &[u8], duration_ms: u32) -> io::Result<()> {
    let mut wav = BufWriter::new(File::create_new(path)?);
    let frames = RATE * duration_ms / 1000;
    let data = 2 * frames * notes.len() as u32;
    wav.write_all(b"RIFF")?;
    wav.write_all(&(36 + data).to_le_bytes())?;
    wav.write_all(b"WAVEfmt ")?;
    wav.write_all(&16u32.to_le_bytes())?;
    wav.write_all(&[1, 0, 1, 0])?;
    wav.write_all(&RATE.to_le_bytes())?;
    wav.write_all(&(RATE * 2).to_le_bytes())?;
    wav.write_all(&[2, 0, 16, 0])?;
    wav.write_all(b"data")?;
    wav.write_all(&data.to_le_bytes())?;
    for &note in notes {
        let hz = 440.0 * 2.0_f64.powf((f64::from(note) - 69.0) / 12.0);
        for i in 0..frames {
            let t = f64::from(i) / f64::from(RATE);
            let gain = (t / 0.003).min(1.0) * (1.0 - f64::from(i) / f64::from(frames - 1)).powi(2);
            let phase = TAU * hz * t;
            let sample = (gain * (phase.sin() + 0.18 * (2.0 * phase).sin()) * 16000.0) as i16;
            wav.write_all(&sample.to_le_bytes())?;
        }
    }
    wav.flush()
}

fn main() -> io::Result<()> {
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .expect("新規の出力先を指定してください"),
    );
    create_dir(&dir)?;
    melody(&dir.join("confirm.wav"), &[81], 75)?;
    melody(&dir.join("star.wav"), &[76, 83, 88], 60)?;
    let song = [
        57, 64, 69, 71, 60, 67, 72, 76, 53, 60, 69, 72, 55, 62, 71, 67,
    ];
    melody(&dir.join("music.wav"), &song, 250)?;
    melody(&dir.join("preview.wav"), &song[..8], 250)
}
