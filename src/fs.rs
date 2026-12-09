//! Private file system shim.
//!
//! All path operations that do not need an open file handle go through this
//! module. The rest of the crate does not name a runtime for these operations,
//! so a different backend needs a change in this module only.

use std::io;
use std::path::Path;

/// Returns `true` if `path` is a directory.
///
/// The query uses async I/O, so the `stat` call does not block a runtime
/// worker thread. An I/O error gives `false`.
pub(crate) async fn is_dir(path: &Path) -> bool {
    tokio::fs::metadata(path).await.is_ok_and(|m| m.is_dir())
}

/// Returns `true` if `path` is a regular file. See [`is_dir`].
pub(crate) async fn is_file(path: &Path) -> bool {
    tokio::fs::metadata(path).await.is_ok_and(|m| m.is_file())
}

/// Creates the directory `path`. The call fails if `path` exists.
pub(crate) async fn create_dir(path: &Path) -> io::Result<()> {
    tokio::fs::create_dir(path).await
}

/// Moves `from` to `to`. Both paths must be on the same file system.
pub(crate) async fn rename(from: &Path, to: &Path) -> io::Result<()> {
    tokio::fs::rename(from, to).await
}

/// Deletes the file `path`.
pub(crate) async fn remove_file(path: &Path) -> io::Result<()> {
    tokio::fs::remove_file(path).await
}

/// Deletes the directory `path` and all of its contents.
pub(crate) async fn remove_dir_all(path: &Path) -> io::Result<()> {
    tokio::fs::remove_dir_all(path).await
}
