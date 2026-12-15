//! 一つのセッションで一つの WAV を順次作成する。未確定のファイルは破棄する。
use super::{Error, Session};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

pub(super) struct Export {
    path: PathBuf,
    file: NamedTempFile,
    bytes: u32,
    next: u64,
}

impl Session {
    pub fn write_chunk(
        &mut self,
        path: &Path,
        frames: u32,
        last: bool,
        granted: bool,
    ) -> Result<u64, Error> {
        let previous = self.export.take();
        if !granted {
            return Err(Error::Denied);
        }
        if frames == 0 || frames > 65536 || path.file_name().is_none() {
            return Err(Error::Invalid);
        }
        let mut out = match previous {
            Some(out) if out.path == path && out.next == self.next_frame() => out,
            Some(_) => return Err(Error::Invalid),
            None => {
                let dir = path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new("."));
                Export {
                    file: NamedTempFile::new_in(dir).map_err(|_| Error::File)?,
                    path: path.to_owned(),
                    bytes: 0,
                    next: self.next_frame(),
                }
            }
        };
        // 共通ミキサーが返す PCM16 の RIFF ヘッダーは最初の区間だけ書き込む。
        let (wav, clipped) = self.render_wav(frames)?;
        let bytes = frames * self.channels * 2;
        if wav.len() != 44 + bytes as usize || &wav[36..40] != b"data" {
            return Err(Error::Engine);
        }
        let offset = if out.bytes == 0 { 0 } else { 44 };
        out.bytes = out.bytes.checked_add(bytes).ok_or(Error::Capacity)?;
        let size = out.bytes.checked_add(36).ok_or(Error::Capacity)?;
        out.file
            .write_all(&wav[offset..])
            .map_err(|_| Error::File)?;
        if last {
            let file = &mut out.file;
            file.seek(SeekFrom::Start(4))
                .and_then(|_| file.write_all(&size.to_le_bytes()))
                .and_then(|_| file.seek(SeekFrom::Start(40)))
                .and_then(|_| file.write_all(&out.bytes.to_le_bytes()))
                .and_then(|_| file.as_file().sync_all())
                .map_err(|_| Error::File)?;
            out.file.persist(path).map_err(|_| Error::File)?;
        } else {
            out.next = self.next_frame();
            self.export = Some(out);
        }
        Ok(clipped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publish_only_complete_wav() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.wav");
        let mut s = Session::offline(44100, 2, 2, 1, 1).unwrap();
        std::fs::write(&path, b"original").unwrap();
        assert_eq!(s.write_chunk(&path, 4, false, false), Err(Error::Denied));
        s.write_chunk(&path, 4, false, true).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        assert_eq!(s.write_chunk(&path, 0, true, true), Err(Error::Invalid));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        s.write_chunk(&path, 4, false, true).unwrap();
        s.write_chunk(&path, 1, true, true).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), s.render_wav(5).unwrap().0);
        s.write_chunk(&path, 1, false, true).unwrap();
        drop(s);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
