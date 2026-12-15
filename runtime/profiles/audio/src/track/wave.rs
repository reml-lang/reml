//! RIFF のチャンクを走査する。データ部と未知のチャンクは一括で読み込まない。
use super::{Error, BLOCK};
use std::io::{Read, Seek, SeekFrom};

pub(super) struct Wave<R> {
    reader: R,
    data: u64,
    frames: u64,
    channels: usize,
    rate: u64,
    target: u64,
    pub length: u64,
}

fn read<const N: usize>(reader: &mut impl Read) -> Result<[u8; N], Error> {
    let mut bytes = [0; N];
    reader
        .read_exact(&mut bytes)
        .map_err(|_| Error::Truncated)?;
    Ok(bytes)
}

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().unwrap())
}

impl<R: Read + Seek> Wave<R> {
    pub fn open(mut reader: R, target: u32) -> Result<Self, Error> {
        let end = reader
            .seek(SeekFrom::End(0))
            .map_err(|_| Error::Unsupported)?;
        reader.rewind().map_err(|_| Error::Unsupported)?;
        let head = read::<12>(&mut reader)?;
        if &head[..4] != b"RIFF" || &head[8..] != b"WAVE" {
            return Err(Error::Malformed);
        }
        let declared = u64::from(word(&head[4..])) + 8;
        if declared > end {
            return Err(Error::Truncated);
        }
        if declared != end {
            return Err(Error::Malformed);
        }
        let mut pos = 12;
        let mut format = None;
        let mut data = None;
        while pos < end {
            if end - pos < 8 {
                return Err(Error::Malformed);
            }
            reader
                .seek(SeekFrom::Start(pos))
                .map_err(|_| Error::Truncated)?;
            let chunk = read::<8>(&mut reader)?;
            let n = u64::from(word(&chunk[4..]));
            let start = pos + 8;
            pos = start + n + (n & 1);
            if pos > end {
                return Err(Error::Malformed);
            }
            match &chunk[..4] {
                b"fmt " => {
                    if format.is_some() || n < 16 {
                        return Err(Error::Malformed);
                    }
                    let f = read::<16>(&mut reader)?;
                    let rate = word(&f[4..]);
                    let channels = u16::from_le_bytes([f[2], f[3]]);
                    if f[..2] != [1, 0]
                        || f[14..] != [16, 0]
                        || !matches!(rate, 44100 | 48000)
                        || !matches!(channels, 1 | 2)
                    {
                        return Err(Error::Unsupported);
                    }
                    if word(&f[8..]) != 2 * u32::from(channels) * rate
                        || f[12..14] != (2 * channels).to_le_bytes()
                    {
                        return Err(Error::Malformed);
                    }
                    format = Some((u64::from(rate), channels as usize));
                }
                b"data" => {
                    if data.replace((start, n)).is_some() {
                        return Err(Error::Malformed);
                    }
                }
                _ => {}
            }
        }
        let (rate, channels) = format.ok_or(Error::Malformed)?;
        let (data, bytes) = data.ok_or(Error::Malformed)?;
        if bytes % (channels as u64 * 2) != 0 {
            return Err(Error::Malformed);
        }
        let frames = bytes / (channels as u64 * 2);
        let target = u64::from(target);
        let length = (frames * target).div_ceil(rate);
        Ok(Self {
            reader,
            data,
            frames,
            channels,
            rate,
            target,
            length,
        })
    }

    /// 変換の位相は曲の原点から算出する。末尾以外は次の補間点まで読む。
    pub fn decode(&mut self, at: u64, channels: usize) -> Result<Vec<f32>, Error> {
        if at >= self.length {
            return Ok(Vec::new());
        }
        let stop = (at + BLOCK).min(self.length);
        let first = at * self.rate / self.target;
        let end = ((stop - 1) * self.rate / self.target + 2).min(self.frames);
        let stride = self.channels * 2;
        let mut bytes = vec![0; (end - first) as usize * stride];
        self.reader
            .seek(SeekFrom::Start(self.data + first * stride as u64))
            .and_then(|_| self.reader.read_exact(&mut bytes))
            .map_err(|_| Error::Truncated)?;
        let value = |frame: u64, channel: usize| {
            let i = (frame.min(end - 1) - first) as usize * stride;
            let sample = |offset: usize| {
                f64::from(i16::from_le_bytes([
                    bytes[i + offset],
                    bytes[i + offset + 1],
                ])) / 32768.0
            };
            match (self.channels, channels) {
                (1, _) => sample(0),
                (2, 1) => (sample(0) + sample(2)) * 0.5,
                _ => sample(2 * channel),
            }
        };
        let mut pcm = Vec::with_capacity((stop - at) as usize * channels);
        for i in at..stop {
            let phase = i * self.rate;
            let frame = phase / self.target;
            let frac = (phase % self.target) as f64 / self.target as f64;
            for ch in 0..channels {
                let x = value(frame, ch);
                pcm.push((x + (value(frame + 1, ch) - x) * frac) as f32);
            }
        }
        Ok(pcm)
    }
}
