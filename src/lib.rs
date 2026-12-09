//! # async-tempfile
//!
//! Temporary files and directories for async code. Each one is deleted
//! automatically when the last reference to it is dropped.
//!
//! * `TempFile` is an open file. It needs the `tokio` feature or the `async-fs` feature.
//! * [`TempDir`] is a directory.
//! * [`TempPath`] is a file without an open handle, for runtimes that have their own file type.
//!
//! ```
//! # #[cfg(feature = "tokio")]
//! # tokio_test::block_on(async {
//! use async_tempfile::TempFile;
//!
//! let parent = TempFile::new().await.unwrap();
//!
//! // The cloned reference will not delete the file when dropped.
//! {
//!     let nested = parent.open_rw().await.unwrap();
//!     assert_eq!(nested.file_path(), parent.file_path());
//!     assert!(nested.file_path().is_file());
//! }
//!
//! // The file still exists; it will be deleted when `parent` is dropped.
//! assert!(parent.file_path().is_file());
//! # });
//! ```
//!
//! ## Async runtimes
//!
//! `TempFile` is one type for every runtime. It selects its backend when it opens the file:
//! a `tokio::fs::File` inside a tokio runtime with the `tokio` feature, and a file of the
//! `async-fs` crate in all other cases with the `async-fs` feature. With only the `tokio`
//! feature it needs a tokio runtime. It implements the tokio I/O traits with the `tokio`
//! feature and the `futures-io` traits with the `async-fs` feature. The two features can be
//! on at the same time.
//!
//! `TokioTempFile` and `AsyncFsTempFile` are the same type with a fixed backend. They have
//! `Deref` to the file of that backend. See the `backend` module.
//!
//! [`TempDir`] and [`TempPath`] work with every executor. Their async functions select the
//! backend at the time of the call:
//!
//! 1. Inside a tokio runtime, and with the `tokio` feature, they use `tokio::fs`.
//! 2. Otherwise, with the `async-fs` feature, they use the `async-fs` crate, which does not
//!    block the executor.
//! 3. Otherwise they use `std::fs` on the calling thread. Each of these calls is one short
//!    system call, except [`TempDir::drop_async`], which deletes a directory tree.
//!
//! The cleanup in `Drop` and in `close` always uses `std::fs` and needs no runtime.
//!
//! `Drop` of a [`TempDir`] deletes the full directory tree on the thread that drops it. For a
//! directory with many entries this blocks the executor. Call [`TempDir::drop_async`] on such
//! a directory before it goes out of scope.
//!
//! ## Features
//!
//! * `tokio` - Enabled by default. Adds `TempFile` with the tokio I/O traits, and uses
//!   `tokio::fs` inside a tokio runtime.
//! * `async-fs` - Adds `TempFile` with the `futures-io` traits for smol and other executors,
//!   and uses the `async-fs` crate outside a tokio runtime.
//! * `uuid` - Enables UUID-based random file name generation via the [`uuid`](https://crates.io/crates/uuid) crate
//!   and the `new_with_uuid*` group of methods. Not enabled by default; `new`/`new_in` work without it.

// Document crate features on docs.rs.
#![cfg_attr(docsrs, feature(doc_cfg))]
// This crate deletes files purely from safe code; no `unsafe` is permitted.
#![forbid(unsafe_code)]

#[cfg_attr(docsrs, doc(cfg(any(feature = "tokio", feature = "async-fs"))))]
#[cfg(any(feature = "tokio", feature = "async-fs"))]
pub mod backend;
mod builder;
mod errors;
mod fs;
#[cfg(test)]
mod properties;
mod random_name;
mod temp_path;
mod tempdir;
#[cfg(any(feature = "tokio", feature = "async-fs"))]
mod tempfile;

/// Doctests for the code examples in `README.md`. This module is not part of the API.
#[cfg(all(doctest, feature = "tokio"))]
#[doc = include_str!("../README.md")]
mod readme_doctests {}

pub use builder::{TempDirBuilder, TempFileBuilder};
pub use errors::{Error, PersistError};
pub use temp_path::TempPath;
pub use tempdir::TempDir;
#[cfg_attr(docsrs, doc(cfg(feature = "async-fs")))]
#[cfg(feature = "async-fs")]
pub use tempfile::AsyncFsTempFile;
#[cfg_attr(docsrs, doc(cfg(feature = "tokio")))]
#[cfg(feature = "tokio")]
pub use tempfile::TokioTempFile;
#[cfg_attr(docsrs, doc(cfg(any(feature = "tokio", feature = "async-fs"))))]
#[cfg(any(feature = "tokio", feature = "async-fs"))]
pub use tempfile::{TempFile, TempFileOn};

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Returns `true` if `affix` is safe to splice into a file name.
///
/// `prefix`/`suffix` are composed into a single path component
/// (`{prefix}{random}{suffix}`). A path separator in either would let the
/// composed name escape the target directory once joined onto it: `Path::join`
/// replaces the base entirely when the fragment is absolute, and a fragment
/// containing `..` resolves to a parent directory when the OS interprets the
/// resulting path. We therefore reject any affix containing a separator
/// ([`std::path::is_separator`], which is platform-aware: `/` everywhere, plus
/// `\` on Windows) rather than letting it reach the filesystem.
pub(crate) fn affix_is_safe(affix: &str) -> bool {
    !affix.chars().any(std::path::is_separator)
}

/// Returns `true` if `prefix` and `suffix` compose into a single, ordinary path
/// component around any random core.
///
/// The separator check of [`affix_is_safe`] is not sufficient on Windows. A
/// prefix with a drive (`C:`) contains no separator, but `Path::join` replaces
/// the target directory when the joined fragment starts with a drive. The
/// function therefore composes a probe name and applies [`name_is_safe`] to it.
pub(crate) fn affixes_are_safe(prefix: &str, suffix: &str) -> bool {
    affix_is_safe(prefix) && affix_is_safe(suffix) && name_is_safe(&format!("{prefix}x{suffix}"))
}

/// Returns `true` if `name` is a single, ordinary path component.
///
/// Caller-supplied names are joined onto the target directory and the result
/// is deleted on drop. An empty name or `.` resolves to the directory itself,
/// `..` or an embedded separator escapes it, and an absolute name replaces it
/// (`Path::join`), so anything but exactly one normal component is rejected
/// before it reaches the filesystem.
pub(crate) fn name_is_safe(name: &str) -> bool {
    use std::path::Component;
    let mut components = Path::new(name).components();
    matches!(components.next(), Some(Component::Normal(c)) if c == name)
        && components.next().is_none()
}

/// Maximum number of attempts to find a free name when creating a file or
/// directory with a randomly generated, collision-resistant name.
pub(crate) const MAX_NAME_ATTEMPTS: usize = 16;

/// Determines the ownership of a temporary file or directory.
#[derive(Debug, Eq, PartialEq, Copy, Clone)]
pub enum Ownership {
    /// The value owns the file or directory. The last reference deletes it
    /// when it is dropped.
    Owned,
    /// The value borrows the file or directory. A drop of the last reference
    /// leaves it in place.
    Borrowed,
}

/// Lock-free, interior-mutable storage of an [`Ownership`] value, shared across
/// all clones via the `Arc`-wrapped core.
///
/// Lock-free is a hard requirement, not an optimization: the value is read from
/// `Drop`, which may run on a runtime worker thread and therefore must never
/// block on a lock. `keep`, `persist`, `drop_async`, and `close` flip it to
/// `Borrowed` to disable automatic deletion.
pub(crate) struct AtomicOwnership(AtomicBool);

impl AtomicOwnership {
    /// Creates a new value from the given ownership (`Owned` == `true`).
    pub(crate) fn new(ownership: Ownership) -> Self {
        Self(AtomicBool::new(matches!(ownership, Ownership::Owned)))
    }

    /// Returns the current ownership.
    pub(crate) fn get(&self) -> Ownership {
        if self.is_owned() {
            Ownership::Owned
        } else {
            Ownership::Borrowed
        }
    }

    /// Returns `true` if the value is currently `Owned`.
    pub(crate) fn is_owned(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    /// Flips the value to `Borrowed`, disabling automatic deletion. Idempotent.
    pub(crate) fn set_borrowed(&self) {
        self.0.store(false, Ordering::Release);
    }
}
