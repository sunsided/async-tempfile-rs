//! A [`TempFile`] for executors based on `futures-io`, such as smol.
//!
//! The file type comes from the [`async-fs`](https://crates.io/crates/async-fs)
//! crate. It runs the file operations on the thread pool of the `blocking`
//! crate and therefore works with every executor, also inside a tokio runtime.
//!
//! ## Flush before the drop
//!
//! `async-fs` can lose written data that is not flushed when the handle
//! closes. Flush the file after the last write. [`TempFile::persist`] flushes
//! for you. [`TempFile::keep`] is synchronous and cannot flush.

use crate::temp_path::{self, FILE_PREFIX};
use crate::{Error, Ownership, PersistError, TempPath};
use ::async_fs::{File, OpenOptions};
use ::futures_io::{AsyncRead, AsyncSeek, AsyncWrite};
use std::borrow::Borrow;
use std::fmt::{Debug, Formatter};
use std::future::poll_fn;
use std::io::{self, IoSlice, IoSliceMut, SeekFrom};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::task::{Context, Poll};
#[cfg(feature = "uuid")]
use uuid::Uuid;

/// A named temporary file that is deleted when the last reference to it is
/// dropped. It implements the `futures-io` traits.
///
/// ## Example
///
/// ```
/// use async_tempfile::async_fs::TempFile;
/// use futures_lite::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
///
/// # futures_lite::future::block_on(async {
/// let mut file = TempFile::new().await?;
///
/// file.write_all(b"hello").await?;
/// file.flush().await?;
/// file.seek(std::io::SeekFrom::Start(0)).await?;
///
/// let mut text = String::new();
/// file.read_to_string(&mut text).await?;
/// assert_eq!(text, "hello");
///
/// // Deletes the file without a block of the executor.
/// file.drop_async().await;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// # }).unwrap();
/// ```
pub struct TempFile {
    /// The open handle.
    ///
    /// The field order is important: `file` closes before `path` deletes the
    /// file. Windows does not delete a file that has an open handle.
    file: File,

    /// The shared guard of the path. It deletes the file when its last clone
    /// is dropped.
    path: TempPath,
}

impl TempFile {
    /// Creates a new temporary file in the system temporary directory.
    ///
    /// The file gets a name that is not predictable. An exclusive create makes
    /// sure that the call never opens an existing file.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDirectory`] if the system temporary directory does not exist.
    /// Returns [`Error::Io`] if the system cannot create the file.
    pub async fn new() -> Result<Self, Error> {
        Self::new_in(std::env::temp_dir()).await
    }

    /// Creates a new temporary file in `dir`. See [`TempFile::new`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDirectory`] if `dir` does not exist or is not a directory.
    /// Returns [`Error::Io`] if the system cannot create the file.
    pub async fn new_in<P: Borrow<Path>>(dir: P) -> Result<Self, Error> {
        Self::create_with_affixes(dir.borrow(), FILE_PREFIX, "").await
    }

    /// Creates the temporary file `name` in the system temporary directory.
    /// See [`TempFile::new_with_name_in`] for the rules on `name`.
    ///
    /// # Errors
    ///
    /// See [`TempFile::new_with_name_in`].
    pub async fn new_with_name<N: AsRef<str>>(name: N) -> Result<Self, Error> {
        Self::new_with_name_in(name, std::env::temp_dir()).await
    }

    /// Creates the temporary file `name` in `dir`.
    ///
    /// The create is exclusive: the call never opens an existing file, also
    /// not through a symbolic link. `name` must be a single file name.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDirectory`] if `dir` does not exist or is not a directory.
    /// Returns [`Error::InvalidFile`] if `name` is empty, `.`, `..`, absolute, or contains a
    /// path separator.
    /// Returns [`Error::Io`] with [`io::ErrorKind::AlreadyExists`] if the name is in use, or
    /// with a different kind if the system cannot create the file.
    pub async fn new_with_name_in<N: AsRef<str>, P: Borrow<Path>>(
        name: N,
        dir: P,
    ) -> Result<Self, Error> {
        let (file, path) =
            temp_path::create_named(dir.borrow(), name.as_ref(), open_exclusive).await?;

        Ok(Self { file, path })
    }

    /// Creates a temporary file in the system temporary directory. The name
    /// is the default prefix and `uuid`.
    ///
    /// # Errors
    ///
    /// See [`TempFile::new_with_name_in`].
    #[cfg_attr(docsrs, doc(cfg(feature = "uuid")))]
    #[cfg(feature = "uuid")]
    pub async fn new_with_uuid(uuid: Uuid) -> Result<Self, Error> {
        Self::new_with_uuid_in(uuid, std::env::temp_dir()).await
    }

    /// Creates a temporary file in `dir`. The name is the default prefix and `uuid`.
    ///
    /// # Errors
    ///
    /// See [`TempFile::new_with_name_in`].
    #[cfg_attr(docsrs, doc(cfg(feature = "uuid")))]
    #[cfg(feature = "uuid")]
    pub async fn new_with_uuid_in<P: Borrow<Path>>(uuid: Uuid, dir: P) -> Result<Self, Error> {
        Self::new_with_name_in(format!("{FILE_PREFIX}{uuid}"), dir).await
    }

    /// Wraps an existing file and opens it to read and write.
    ///
    /// With [`Ownership::Borrowed`] the file is not deleted when the value is dropped.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidFile`] if `path` is not an existing file.
    /// Returns [`Error::Io`] if the system cannot open the file to read and write. The file
    /// is then not deleted.
    pub async fn from_existing<P: Borrow<Path>>(
        path: P,
        ownership: Ownership,
    ) -> Result<Self, Error> {
        let path = path.borrow();
        if !crate::fs::is_file(path).await {
            return Err(Error::InvalidFile);
        }

        // Open before the guard exists. A failed open must not delete the file.
        let file = open(path, true).await?;

        Ok(Self {
            file,
            path: TempPath::guard(path.to_path_buf(), ownership),
        })
    }

    /// Creates a builder that sets the prefix, the suffix and the directory.
    /// Finish it with
    /// [`TempFileBuilder::create_async_fs`](crate::TempFileBuilder::create_async_fs).
    #[must_use]
    pub fn builder() -> crate::TempFileBuilder {
        crate::TempFileBuilder::new()
    }

    /// Returns the path of the file.
    #[must_use]
    pub fn file_path(&self) -> &Path {
        self.path.path()
    }

    /// Opens a second handle to the file to read and write. The new value
    /// shares the file, but has its own cursor.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] if the system cannot open the file.
    pub async fn open_rw(&self) -> Result<TempFile, Error> {
        Ok(TempFile {
            file: open(self.path.path(), true).await?,
            path: self.path.clone(),
        })
    }

    /// Opens a second handle to the file to read only. The new value shares
    /// the file, but has its own cursor.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] if the system cannot open the file.
    pub async fn open_ro(&self) -> Result<TempFile, Error> {
        Ok(TempFile {
            file: open(self.path.path(), false).await?,
            path: self.path.clone(),
        })
    }

    /// Returns `Owned` if the file is deleted when the last reference is dropped.
    #[must_use]
    pub fn ownership(&self) -> Ownership {
        self.path.ownership()
    }

    /// Stops the automatic deletion and returns the path of the file.
    ///
    /// This applies to all references that share the file. The call does not
    /// flush: flush the file first, or written data can be lost.
    #[must_use]
    pub fn keep(self) -> PathBuf {
        let TempFile { file, path } = self;
        drop(file);

        path.keep()
    }

    /// Flushes the file, moves it to `target` and stops the automatic deletion.
    ///
    /// The move is a rename. Thus `target` must be on the same file system, and
    /// an existing file at `target` is replaced.
    ///
    /// # Errors
    ///
    /// Returns a [`PersistError`] if the flush or the rename fails. The file then stays at
    /// [`PersistError::path`] and is not deleted.
    pub async fn persist<P: AsRef<Path>>(self, target: P) -> Result<PathBuf, PersistError> {
        let TempFile { mut file, path } = self;

        // Data that is not flushed can be lost when the handle closes.
        let flushed = poll_fn(|cx| Pin::new(&mut file).poll_flush(cx)).await;

        // Close the handle before the rename. Windows does not move an open file.
        drop(file);

        if let Err(e) = flushed {
            return Err(PersistError {
                error: Error::Io(e),
                path: path.keep(),
            });
        }

        path.persist(target).await
    }

    /// Drops the value and deletes the file with async I/O, if this is the
    /// last reference to an owned file.
    ///
    /// The synchronous `Drop` stays armed until the deletion succeeds. Thus the
    /// file is also deleted if this future is cancelled or panics.
    pub async fn drop_async(self) {
        let TempFile { file, path } = self;
        drop(file);

        path.drop_async().await;
    }

    /// Drops the value and deletes the file on the calling thread, if this is
    /// the last reference to an owned file. Returns the result of the deletion.
    ///
    /// # Errors
    ///
    /// Returns the I/O error of the removal if the system cannot delete the file. The file
    /// then stays in place.
    pub fn close(self) -> io::Result<()> {
        let TempFile { file, path } = self;
        drop(file);

        path.close()
    }

    /// Creates a file named `{prefix}{random}{suffix}` in `dir`.
    pub(crate) async fn create_with_affixes(
        dir: &Path,
        prefix: &str,
        suffix: &str,
    ) -> Result<Self, Error> {
        let (file, path) = temp_path::create_unique(dir, prefix, suffix, open_exclusive).await?;

        Ok(Self { file, path })
    }
}

/// Creates the file `path` and opens it to read and write.
///
/// The create is exclusive (`O_EXCL`). It fails if `path` exists, also if it
/// is a symbolic link.
async fn open_exclusive(path: PathBuf) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);

    options.open(path).await
}

/// Opens the existing file `path` to read, and also to write if `write` is `true`.
async fn open(path: &Path, write: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(write);

    options.open(path).await
}

impl Debug for TempFile {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.path)
    }
}

/// Lets a `TempFile` serve where an `async_fs::File` is expected.
impl Deref for TempFile {
    type Target = File;

    fn deref(&self) -> &Self::Target {
        &self.file
    }
}

impl DerefMut for TempFile {
    fn deref_mut(&mut self) -> &mut File {
        &mut self.file
    }
}

impl AsRef<File> for TempFile {
    fn as_ref(&self) -> &File {
        &self.file
    }
}

/// Forwards `AsyncRead` to the file.
impl AsyncRead for TempFile {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.file).poll_read(cx, buf)
    }

    fn poll_read_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &mut [IoSliceMut<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.file).poll_read_vectored(cx, bufs)
    }
}

/// Forwards `AsyncWrite` to the file.
impl AsyncWrite for TempFile {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.file).poll_write(cx, buf)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.file).poll_write_vectored(cx, bufs)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.file).poll_flush(cx)
    }

    fn poll_close(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.file).poll_close(cx)
    }
}

/// Forwards `AsyncSeek` to the file.
impl AsyncSeek for TempFile {
    fn poll_seek(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        pos: SeekFrom,
    ) -> Poll<io::Result<u64>> {
        Pin::new(&mut self.file).poll_seek(cx, pos)
    }
}
