//! Reads a directory of append-only JSONL files, returning only what was
//! written since the previous pass.
//!
//! Both CLIs append to their transcripts while we read, so the last line of a
//! file is regularly incomplete. A pass hands out complete lines only and holds
//! the rest back until the writer finishes it.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Where reading of one file stopped.
#[derive(Debug, Default)]
struct FileCursor {
    /// Bytes already consumed, so the next pass seeks straight past them.
    offset: u64,
    /// Trailing bytes after the last complete line, prepended next pass.
    partial: Vec<u8>,
}

/// Complete lines appended to one file since the previous pass.
#[derive(Debug)]
pub struct Chunk {
    pub path: PathBuf,
    pub text: String,
    /// The file shrank or was replaced, so it was read again from the start
    /// and anything derived from its earlier content is void.
    pub restarted: bool,
}

#[derive(Debug, Default)]
pub struct Pass {
    pub chunks: Vec<Chunk>,
    /// Files that existed on the previous pass and are gone now.
    pub removed: Vec<PathBuf>,
    pub files_touched: usize,
    pub files_restarted: usize,
}

#[derive(Debug, Default)]
pub struct TailReader {
    cursors: HashMap<PathBuf, FileCursor>,
}

impl TailReader {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn file_count(&self) -> usize {
        self.cursors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cursors.is_empty()
    }

    /// Walks `root` and returns what every `.jsonl` file under it gained.
    pub fn read(&mut self, root: &Path) -> Pass {
        let mut pass = Pass::default();

        let mut files = Vec::new();
        collect_jsonl(root, &mut files);
        let present: HashSet<PathBuf> = files.iter().cloned().collect();
        let gone: Vec<PathBuf> = self
            .cursors
            .keys()
            .filter(|path| !present.contains(*path))
            .cloned()
            .collect();
        for path in &gone {
            self.cursors.remove(path);
        }
        pass.removed = gone;

        for path in files {
            let Ok(metadata) = fs::metadata(&path) else {
                continue;
            };
            let size = metadata.len();
            let cursor = self.cursors.entry(path.clone()).or_default();

            // A file smaller than where we stopped was truncated or replaced,
            // so anything remembered about it no longer describes its content.
            let mut restarted = false;
            if size < cursor.offset {
                *cursor = FileCursor::default();
                restarted = true;
                pass.files_restarted += 1;
            }
            if size == cursor.offset {
                continue;
            }

            let Ok(appended) = read_from(&path, cursor.offset) else {
                continue;
            };
            cursor.offset += appended.len() as u64;
            pass.files_touched += 1;

            let mut buffer = std::mem::take(&mut cursor.partial);
            buffer.extend_from_slice(&appended);
            let complete_upto = terminated_prefix(&buffer);
            if complete_upto == 0 {
                // Nothing usable yet; hold everything for the next pass.
                cursor.partial = buffer;
                continue;
            }
            cursor.partial = buffer[complete_upto..].to_vec();

            pass.chunks.push(Chunk {
                path,
                text: String::from_utf8_lossy(&buffer[..complete_upto]).into_owned(),
                restarted,
            });
        }

        pass
    }
}

/// How many bytes of `buffer` are safe to parse now.
///
/// Everything up to the last newline always is. The bytes after it are the
/// awkward case: a file whose writer has finished often has no trailing
/// newline, and holding that tail back would lose one record per session
/// permanently — but a file still being written ends mid-record, and parsing
/// that would produce a bogus one. Valid JSON tells the two apart, because a
/// half-written object does not parse.
fn terminated_prefix(buffer: &[u8]) -> usize {
    let after_newline = buffer
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |index| index + 1);

    let tail = &buffer[after_newline..];
    if !tail.is_empty() && serde_json::from_slice::<serde::de::IgnoredAny>(tail).is_ok() {
        return buffer.len();
    }
    after_newline
}

fn read_from(path: &Path, offset: u64) -> std::io::Result<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = fs::File::open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut buffer = Vec::new();
    file.read_to_end(&mut buffer)?;
    Ok(buffer)
}

fn collect_jsonl(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_jsonl(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "jsonl") {
            out.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unterminated_object_is_held_back() {
        assert_eq!(terminated_prefix(b"{\"a\":1}\n{\"b\""), 8);
    }

    #[test]
    fn a_finished_last_line_without_newline_is_released() {
        assert_eq!(terminated_prefix(b"{\"a\":1}\n{\"b\":2}"), 15);
    }

    #[test]
    fn a_removed_file_is_reported_once() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("a.jsonl");
        fs::write(&file, "{}\n").expect("write");

        let mut reader = TailReader::new();
        assert_eq!(reader.read(dir.path()).chunks.len(), 1);
        fs::remove_file(&file).expect("remove");

        assert_eq!(reader.read(dir.path()).removed, vec![file]);
        assert!(reader.read(dir.path()).removed.is_empty());
        assert!(reader.is_empty());
    }
}
