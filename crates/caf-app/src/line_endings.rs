//! Keeps a file's Windows (CRLF) line endings across saves.
//!
//! The editor always hands over text with `\n`, so the endings are decided here from the file
//! being replaced. Files known to use CRLF are also remembered, because a file that was emptied
//! or deleted no longer shows which endings it had.

use std::borrow::Cow;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

static CRLF_FILES: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);

fn crlf_files() -> MutexGuard<'static, HashSet<PathBuf>> {
    CRLF_FILES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether most lines end in CRLF, or `None` when there is no line break to judge by.
fn uses_crlf(bytes: &[u8]) -> Option<bool> {
    let total = bytes.iter().filter(|b| **b == b'\n').count();
    let crlf = bytes.windows(2).filter(|w| w == b"\r\n").count();
    (total > 0).then_some(crlf * 2 > total)
}

/// Records the endings found in `bytes`, the current content of `path`.
pub fn remember(path: &Path, bytes: &[u8]) {
    match uses_crlf(bytes) {
        Some(true) => {
            crlf_files().insert(path.to_path_buf());
        }
        Some(false) => {
            crlf_files().remove(path);
        }
        None => {}
    }
}

fn file_uses_crlf(path: &Path) -> bool {
    if let Ok(bytes) = fs::read(path) {
        remember(path, &bytes);
    }
    crlf_files().contains(path)
}

/// Makes the new file `copy` use the same endings as `source`.
pub fn inherit(source: &Path, copy: &Path) {
    if file_uses_crlf(source) {
        crlf_files().insert(copy.to_path_buf());
    }
}

/// `content` as it should be written to `path`.
pub fn apply<'a>(path: &Path, content: &'a str) -> Cow<'a, str> {
    if file_uses_crlf(path) {
        Cow::Owned(content.replace("\r\n", "\n").replace('\n', "\r\n"))
    } else {
        Cow::Borrowed(content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs_workspace::{read_file, write_file};

    async fn save(path: &Path, content: &str) {
        write_file(
            path.to_string_lossy().into_owned(),
            content.to_string(),
            "*".to_string(),
        )
        .await
        .expect("save");
    }

    fn on_disk(path: &Path) -> String {
        fs::read_to_string(path).expect("read")
    }

    #[tokio::test]
    async fn saving_keeps_crlf() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("run.bat");
        fs::write(&path, "@echo off\r\necho hi\r\n").expect("write");
        save(&path, "@echo off\necho hello\n\n").await;
        assert_eq!(on_disk(&path), "@echo off\r\necho hello\r\n\r\n");
        // Text that already has CRLF is not doubled.
        save(&path, "a\r\nb\n").await;
        assert_eq!(on_disk(&path), "a\r\nb\r\n");
    }

    #[tokio::test]
    async fn lf_and_new_files_stay_lf() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("notes.md");
        save(&path, "a\nb\n").await;
        assert_eq!(on_disk(&path), "a\nb\n");
        save(&path, "a\nb\nc\n").await;
        assert_eq!(on_disk(&path), "a\nb\nc\n");
    }

    #[tokio::test]
    async fn mixed_files_follow_the_majority() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("mixed.ini");
        fs::write(&path, "a\r\nb\r\nc\n").expect("write");
        save(&path, "a\nb\nc\nd\n").await;
        assert_eq!(on_disk(&path), "a\r\nb\r\nc\r\nd\r\n");
    }

    #[tokio::test]
    async fn crlf_survives_emptying_and_deleting_the_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.ini");
        fs::write(&path, "a=1\r\nb=2\r\n").expect("write");
        // Select all, delete, autosave, then paste.
        save(&path, "").await;
        save(&path, "x=1\ny=2\n").await;
        assert_eq!(on_disk(&path), "x=1\r\ny=2\r\n");

        read_file(path.to_string_lossy().into_owned())
            .await
            .expect("read");
        fs::remove_file(&path).expect("remove");
        save(&path, "z=1\n").await;
        assert_eq!(on_disk(&path), "z=1\r\n");
    }

    #[tokio::test]
    async fn an_outside_switch_to_lf_is_respected() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("a.txt");
        fs::write(&path, "a\r\nb\r\n").expect("write");
        save(&path, "a\n").await;
        fs::write(&path, "a\nb\n").expect("write");
        save(&path, "a\nb\nc\n").await;
        assert_eq!(on_disk(&path), "a\nb\nc\n");
    }

    #[tokio::test]
    async fn a_copy_inherits_crlf() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("a.txt");
        let copy = dir.path().join("a (konflik).txt");
        fs::write(&source, "a\r\n").expect("write");
        fs::write(&copy, "").expect("write");
        inherit(&source, &copy);
        save(&copy, "mine\n").await;
        assert_eq!(on_disk(&copy), "mine\r\n");
    }
}
