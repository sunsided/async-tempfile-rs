//! Private file system shim.
//!
//! All path operations that do not need an open file handle go through this
//! module. Each function selects its backend at the time of the call:
//!
//! 1. With the `tokio` feature, and if the caller runs inside a tokio runtime,
//!    the operation uses `tokio::fs`. It then runs on the blocking pool of that
//!    runtime.
//! 2. In all other cases the operation uses `std::fs` on the calling thread.
//!
//! The check at the time of the call keeps the `tokio` feature additive. A
//! dependency graph can enable the feature for a crate that uses a different
//! executor, and `tokio::fs` would panic there.

use std::fs::Metadata;
use std::io;
use std::path::Path;

/// Returns `true` if the caller runs inside a tokio runtime.
#[cfg(feature = "tokio")]
fn in_tokio() -> bool {
    tokio::runtime::Handle::try_current().is_ok()
}

/// Calls the function of the same name and arguments in `tokio::fs` or in
/// `std::fs`, as the module documentation states.
macro_rules! dispatch {
    ($op:ident($($arg:expr),+)) => {{
        #[cfg(feature = "tokio")]
        if in_tokio() {
            return tokio::fs::$op($($arg),+).await;
        }

        std::fs::$op($($arg),+)
    }};
}

/// Returns the metadata of `path`.
#[cfg_attr(
    not(feature = "tokio"),
    expect(
        clippy::unused_async,
        reason = "the signature is the same for each backend"
    )
)]
async fn metadata(path: &Path) -> io::Result<Metadata> {
    dispatch!(metadata(path))
}

/// Returns `true` if `path` is a directory. An I/O error gives `false`.
pub(crate) async fn is_dir(path: &Path) -> bool {
    metadata(path).await.is_ok_and(|m| m.is_dir())
}

/// Returns `true` if `path` is a regular file. An I/O error gives `false`.
pub(crate) async fn is_file(path: &Path) -> bool {
    metadata(path).await.is_ok_and(|m| m.is_file())
}

/// Creates the directory `path`. The call fails if `path` exists.
#[cfg_attr(
    not(feature = "tokio"),
    expect(
        clippy::unused_async,
        reason = "the signature is the same for each backend"
    )
)]
pub(crate) async fn create_dir(path: &Path) -> io::Result<()> {
    dispatch!(create_dir(path))
}

/// Creates the empty file `path` and closes it. The call fails if `path`
/// exists, also if it is a symbolic link.
#[cfg_attr(
    not(feature = "tokio"),
    expect(
        clippy::unused_async,
        reason = "the signature is the same for each backend"
    )
)]
pub(crate) async fn create_new_file(path: &Path) -> io::Result<()> {
    #[cfg(feature = "tokio")]
    if in_tokio() {
        let mut options = tokio::fs::OpenOptions::new();

        return options
            .write(true)
            .create_new(true)
            .open(path)
            .await
            .map(drop);
    }

    let mut options = std::fs::OpenOptions::new();

    options.write(true).create_new(true).open(path).map(drop)
}

/// Moves `from` to `to`. Both paths must be on the same file system.
#[cfg_attr(
    not(feature = "tokio"),
    expect(
        clippy::unused_async,
        reason = "the signature is the same for each backend"
    )
)]
pub(crate) async fn rename(from: &Path, to: &Path) -> io::Result<()> {
    dispatch!(rename(from, to))
}

/// Deletes the file `path`.
#[cfg_attr(
    not(feature = "tokio"),
    expect(
        clippy::unused_async,
        reason = "the signature is the same for each backend"
    )
)]
pub(crate) async fn remove_file(path: &Path) -> io::Result<()> {
    dispatch!(remove_file(path))
}

/// Deletes the directory `path` and all of its contents.
#[cfg_attr(
    not(feature = "tokio"),
    expect(
        clippy::unused_async,
        reason = "the signature is the same for each backend"
    )
)]
pub(crate) async fn remove_dir_all(path: &Path) -> io::Result<()> {
    dispatch!(remove_dir_all(path))
}
