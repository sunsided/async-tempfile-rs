//! The [`TempFile`] type and the core that deletes its file.

use std::borrow::{Borrow, BorrowMut};
use std::fmt::{Debug, Formatter};
use std::io::{self, IoSlice, SeekFrom};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::fs::{File, OpenOptions};
use tokio::io::{AsyncRead, AsyncSeek, AsyncWrite, ReadBuf};

use crate::temp_path::{self, FILE_PREFIX};
use crate::{Error, Ownership, PersistError, TempPath};
#[cfg(feature = "uuid")]
use uuid::Uuid;

/// A named temporary file that will be cleaned automatically
/// after the last reference to it is dropped.
pub struct TempFile {
    /// A local reference to the file. Used to write to or read from the file.
    ///
    /// Field order matters: `file` is declared before `path` so that this local
    /// handle is dropped (closed) before the shared guard is released and the
    /// file is deleted. Required for correct deletion on Windows, which refuses
    /// to delete a file while a handle to it is open.
    file: File,

    /// The shared guard of the path. It deletes the file when its last clone
    /// is dropped.
    path: TempPath,
}

impl TempFile {
    /// Creates a new temporary file in the default location.
    /// When the instance goes out of scope, the file will be deleted.
    ///
    /// ## Example
    ///
    /// ```
    /// # use async_tempfile::{TempFile, Error};
    /// # use tokio::fs;
    /// # let _ = tokio_test::block_on(async {
    /// let file = TempFile::new().await?;
    ///
    /// // The file exists.
    /// let file_path = file.file_path().clone();
    /// assert!(fs::metadata(file_path.clone()).await.is_ok());
    ///
    /// // Deletes the file.
    /// drop(file);
    ///
    /// // The file was removed.
    /// assert!(fs::metadata(file_path).await.is_err());
    /// # Ok::<(), Error>(())
    /// # });
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDirectory`] if the target directory does not exist or is not a
    /// directory.
    /// Returns [`Error::Io`] if the system cannot create the file.
    pub async fn new() -> Result<Self, Error> {
        Self::new_in(Self::default_dir()).await
    }

    /// Creates a new temporary file in the default location.
    /// When the instance goes out of scope, the file will be deleted.
    ///
    /// See [`new_with_name_in`](Self::new_with_name_in) for the rules on `name`.
    ///
    /// ## Arguments
    ///
    /// * `name` - The name of the file to create in the default temporary directory.
    ///
    /// ## Example
    ///
    /// ```
    /// # use async_tempfile::{TempFile, Error};
    /// # use tokio::fs;
    /// # let _ = tokio_test::block_on(async {
    /// let file = TempFile::new_with_name("new_with_name_example.file").await?;
    ///
    /// // The file exists.
    /// let file_path = file.file_path().clone();
    /// assert!(fs::metadata(file_path.clone()).await.is_ok());
    ///
    /// // Deletes the file.
    /// drop(file);
    ///
    /// // The file was removed.
    /// assert!(fs::metadata(file_path).await.is_err());
    /// # Ok::<(), Error>(())
    /// # });
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDirectory`] if the target directory does not exist or is not a
    /// directory.
    /// Returns [`Error::InvalidFile`] if `name` is not a single file name.
    /// Returns [`Error::Io`] with [`io::ErrorKind::AlreadyExists`] if the name is already in use, or
    /// with a different kind if the system cannot create the entry.
    pub async fn new_with_name<N: AsRef<str>>(name: N) -> Result<Self, Error> {
        Self::new_with_name_in(name, Self::default_dir()).await
    }

    /// Creates a new temporary file in the default location.
    /// When the instance goes out of scope, the file will be deleted.
    ///
    /// ## Arguments
    ///
    /// * `uuid` - A UUID to use as a suffix to the file name.
    ///
    /// ## Example
    ///
    /// ```
    /// # use async_tempfile::{TempFile, Error};
    /// # use tokio::fs;
    /// # let _ = tokio_test::block_on(async {
    /// let id = uuid::Uuid::new_v4();
    /// let file = TempFile::new_with_uuid(id).await?;
    ///
    /// // The file exists.
    /// let file_path = file.file_path().clone();
    /// assert!(fs::metadata(file_path.clone()).await.is_ok());
    ///
    /// // Deletes the file.
    /// drop(file);
    ///
    /// // The file was removed.
    /// assert!(fs::metadata(file_path).await.is_err());
    /// # Ok::<(), Error>(())
    /// # });
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDirectory`] if the target directory does not exist or is not a
    /// directory.
    /// Returns [`Error::Io`] with [`io::ErrorKind::AlreadyExists`] if the name is already in use, or
    /// with a different kind if the system cannot create the entry.
    #[cfg_attr(docsrs, doc(cfg(feature = "uuid")))]
    #[cfg(feature = "uuid")]
    pub async fn new_with_uuid(uuid: Uuid) -> Result<Self, Error> {
        Self::new_with_uuid_in(uuid, Self::default_dir()).await
    }

    /// Creates a new temporary file in the specified location.
    /// When the instance goes out of scope, the file will be deleted.
    ///
    /// The file is created with a collision-resistant, unpredictable name using
    /// an exclusive (`O_EXCL`) create, so it never clobbers an existing file.
    ///
    /// ## Crate Features
    ///
    /// * `uuid` - When the `uuid` crate feature is enabled, a random `UUIDv4` is used to
    ///   generate the temporary file name.
    ///
    /// ## Arguments
    ///
    /// * `dir` - The directory to create the file in.
    ///
    /// ## Example
    ///
    /// ```
    /// # use async_tempfile::{TempFile, Error};
    /// # use tokio::fs;
    /// # let _ = tokio_test::block_on(async {
    /// let path = std::env::temp_dir();
    /// let file = TempFile::new_in(path).await?;
    ///
    /// // The file exists.
    /// let file_path = file.file_path().clone();
    /// assert!(fs::metadata(file_path.clone()).await.is_ok());
    ///
    /// // Deletes the file.
    /// drop(file);
    ///
    /// // The file was removed.
    /// assert!(fs::metadata(file_path).await.is_err());
    /// # Ok::<(), Error>(())
    /// # });
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDirectory`] if the target directory does not exist or is not a
    /// directory.
    /// Returns [`Error::Io`] if the system cannot create the file.
    pub async fn new_in<P: Borrow<Path>>(dir: P) -> Result<Self, Error> {
        Self::create_with_affixes(dir.borrow(), FILE_PREFIX, "").await
    }

    /// Creates a new temporary file in the specified location.
    /// When the instance goes out of scope, the file will be deleted.
    ///
    /// The file is created with an exclusive (`O_EXCL`) create: if `name`
    /// already exists in `dir` (including as a symlink) an
    /// [`io::ErrorKind::AlreadyExists`] I/O error is returned rather than opening,
    /// and later deleting, somebody else's file. `name` must be a single file
    /// name; an empty name, `.`, `..`, an absolute path or anything containing
    /// a path separator is rejected with [`Error::InvalidFile`].
    ///
    /// ## Arguments
    ///
    /// * `dir` - The directory to create the file in.
    /// * `name` - The file name to use.
    ///
    /// ## Example
    ///
    /// ```
    /// # use async_tempfile::{TempFile, Error};
    /// # use tokio::fs;
    /// # let _ = tokio_test::block_on(async {
    /// let path = std::env::temp_dir();
    /// let file = TempFile::new_with_name_in("new_with_name_in_example.file", path).await?;
    ///
    /// // The file exists.
    /// let file_path = file.file_path().clone();
    /// assert!(fs::metadata(file_path.clone()).await.is_ok());
    ///
    /// // Deletes the file.
    /// drop(file);
    ///
    /// // The file was removed.
    /// assert!(fs::metadata(file_path).await.is_err());
    /// # Ok::<(), Error>(())
    /// # });
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDirectory`] if the target directory does not exist or is not a
    /// directory.
    /// Returns [`Error::InvalidFile`] if `name` is not a single file name.
    /// Returns [`Error::Io`] with [`io::ErrorKind::AlreadyExists`] if the name is already in use, or
    /// with a different kind if the system cannot create the entry.
    pub async fn new_with_name_in<N: AsRef<str>, P: Borrow<Path>>(
        name: N,
        dir: P,
    ) -> Result<Self, Error> {
        let (file, path) =
            temp_path::create_named(dir.borrow(), name.as_ref(), open_exclusive).await?;

        Ok(Self { file, path })
    }

    /// Creates a new temporary file in the specified location.
    /// When the instance goes out of scope, the file will be deleted.
    ///
    /// ## Arguments
    ///
    /// * `dir` - The directory to create the file in.
    /// * `uuid` - A UUID to use as a suffix to the file name.
    ///
    /// ## Example
    ///
    /// ```
    /// # use async_tempfile::{TempFile, Error};
    /// # use tokio::fs;
    /// # let _ = tokio_test::block_on(async {
    /// let path = std::env::temp_dir();
    /// let id = uuid::Uuid::new_v4();
    /// let file = TempFile::new_with_uuid_in(id, path).await?;
    ///
    /// // The file exists.
    /// let file_path = file.file_path().clone();
    /// assert!(fs::metadata(file_path.clone()).await.is_ok());
    ///
    /// // Deletes the file.
    /// drop(file);
    ///
    /// // The file was removed.
    /// assert!(fs::metadata(file_path).await.is_err());
    /// # Ok::<(), Error>(())
    /// # });
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDirectory`] if the target directory does not exist or is not a
    /// directory.
    /// Returns [`Error::Io`] with [`io::ErrorKind::AlreadyExists`] if the name is already in use, or
    /// with a different kind if the system cannot create the entry.
    #[cfg_attr(docsrs, doc(cfg(feature = "uuid")))]
    #[cfg(feature = "uuid")]
    pub async fn new_with_uuid_in<P: Borrow<Path>>(uuid: Uuid, dir: P) -> Result<Self, Error> {
        let file_name = format!("{FILE_PREFIX}{uuid}");
        Self::new_with_name_in(file_name, dir).await
    }

    /// Wraps a new instance of this type around an existing file.
    /// If `ownership` is set to [`Ownership::Borrowed`], this method does not take ownership of
    /// the file, i.e. the file will not be deleted when the instance is dropped.
    ///
    /// The file is opened for reading and writing, so wrapping a file the
    /// process may not write to fails with a permission error, even when
    /// `ownership` is [`Ownership::Borrowed`].
    ///
    /// ## Arguments
    ///
    /// * `path` - The path of the file to wrap.
    /// * `ownership` - The ownership of the file.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidFile`] if `path` is not an existing file.
    /// Returns [`Error::Io`] if the system cannot open the file to read and write.
    pub async fn from_existing<P: Borrow<Path>>(
        path: P,
        ownership: Ownership,
    ) -> Result<Self, Error> {
        let path = path.borrow();
        if !crate::fs::is_file(path).await {
            return Err(Error::InvalidFile);
        }

        // Open before the guard exists. A failed open must not delete the file.
        let file = OpenOptions::new().read(true).write(true).open(path).await?;

        Ok(Self {
            file,
            path: TempPath::guard(path.to_path_buf(), ownership),
        })
    }

    /// Creates a builder for configuring a new temporary file
    /// (prefix, suffix, directory) before creating it.
    ///
    /// ## Example
    ///
    /// ```
    /// # use async_tempfile::{TempFile, Error};
    /// # let _ = tokio_test::block_on(async {
    /// let file = TempFile::builder()
    ///     .prefix("log_")
    ///     .suffix(".txt")
    ///     .create()
    ///     .await?;
    ///
    /// let name = file.file_path().file_name().unwrap().to_string_lossy().into_owned();
    /// assert!(name.starts_with("log_"));
    /// assert!(name.ends_with(".txt"));
    /// # Ok::<(), Error>(())
    /// # });
    /// ```
    #[must_use]
    pub fn builder() -> crate::TempFileBuilder {
        crate::TempFileBuilder::new()
    }

    /// Returns the path of the underlying temporary file.
    pub fn file_path(&self) -> &PathBuf {
        self.path.path_buf()
    }

    /// Opens a new `TempFile` instance in read-write mode.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] if the system cannot open the file to read and write.
    pub async fn open_rw(&self) -> Result<TempFile, Error> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(self.path.path())
            .await?;
        Ok(TempFile {
            file,
            path: self.path.clone(),
        })
    }

    /// Opens a new `TempFile` instance in read-only mode.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] if the system cannot open the file to read.
    pub async fn open_ro(&self) -> Result<TempFile, Error> {
        let file = OpenOptions::new()
            .read(true)
            .write(false)
            .open(self.path.path())
            .await?;
        Ok(TempFile {
            file,
            path: self.path.clone(),
        })
    }

    /// Creates a new `TempFile` instance that shares the same underlying
    /// file handle as the existing `TempFile` instance.
    /// Reads, writes, and seeks will affect both `TempFile` instances simultaneously.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] if the system cannot duplicate the file handle.
    pub async fn try_clone(&self) -> Result<TempFile, Error> {
        Ok(TempFile {
            file: self.file.try_clone().await?,
            path: self.path.clone(),
        })
    }

    /// Determines the ownership of the temporary file.
    /// ### Example
    /// ```
    /// # use async_tempfile::{Ownership, TempFile};
    /// # let _ = tokio_test::block_on(async {
    /// let file = TempFile::new().await?;
    /// assert_eq!(file.ownership(), Ownership::Owned);
    /// # drop(file);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// # });
    /// ```
    pub fn ownership(&self) -> Ownership {
        self.path.ownership()
    }

    /// Disables automatic deletion and returns the path of the underlying file,
    /// turning the temporary file into a permanent one.
    ///
    /// This affects every clone that shares the same underlying file: none of
    /// them will delete it when dropped.
    ///
    /// ## Example
    ///
    /// ```
    /// # use async_tempfile::{TempFile, Error};
    /// # use tokio::fs;
    /// # let _ = tokio_test::block_on(async {
    /// let file = TempFile::new().await?;
    /// let path = file.keep();
    ///
    /// // The file still exists after the handle is dropped.
    /// assert!(fs::metadata(path.clone()).await.is_ok());
    /// # fs::remove_file(path).await.ok();
    /// # Ok::<(), Error>(())
    /// # });
    /// ```
    pub fn keep(self) -> PathBuf {
        let TempFile { file, path } = self;
        drop(file);

        path.keep()
    }

    /// Persists the temporary file by moving it to `target`, returning the new
    /// path. The file will no longer be deleted automatically.
    ///
    /// The move is performed with a rename and therefore must stay
    /// on the same filesystem (a cross-device move returns an error). Like any
    /// rename, it silently replaces a file that already exists at `target`.
    ///
    /// On failure the temporary file is **not** deleted: it is left at its
    /// original location and that path is returned in [`PersistError::path`], so
    /// no data is lost on a cross-device or permission error. The caller may
    /// re-wrap it with [`TempFile::from_existing`] to restore automatic cleanup,
    /// or delete it. The local handle is closed before the rename so the move
    /// also succeeds on Windows.
    ///
    /// ## Arguments
    ///
    /// * `target` - The destination path to move the file to.
    ///
    /// ## Example
    ///
    /// ```
    /// # use async_tempfile::{TempFile, Error};
    /// # use tokio::fs;
    /// # let _ = tokio_test::block_on(async {
    /// let file = TempFile::new().await?;
    /// let target = std::env::temp_dir().join("persisted_async_tempfile.txt");
    ///
    /// let path = file.persist(&target).await.map_err(|e| e.error)?;
    /// assert!(fs::metadata(path.clone()).await.is_ok());
    /// # fs::remove_file(path).await.ok();
    /// # Ok::<(), Error>(())
    /// # });
    /// ```
    ///
    /// # Errors
    ///
    /// Returns a [`PersistError`] if the rename fails. The temporary file then stays at
    /// [`PersistError::path`].
    pub async fn persist<P: AsRef<Path>>(self, target: P) -> Result<PathBuf, PersistError> {
        let TempFile { file, path } = self;
        // Close our handle before the rename: Windows refuses to move a file
        // while a handle to it is open.
        drop(file);

        path.persist(target).await
    }

    /// Asynchronously drops the `TempFile`, ensuring any resources are properly released.
    /// This is useful for explicitly managing the lifecycle of the `TempFile`
    /// in an asynchronous context.
    ///
    /// When this is the last reference to an owned file, the file is removed via
    /// `tokio::fs::remove_file` without blocking the runtime. The synchronous
    /// `Drop` remains armed as a backstop, so a cancelled or panicking
    /// `drop_async` still cleans up the file.
    ///
    /// ## Example
    ///
    /// ```rust
    /// # use async_tempfile::{TempFile, Error};
    /// # let _ = tokio_test::block_on(async {
    /// let file = TempFile::new().await?;
    /// let path = file.file_path().to_path_buf();
    /// assert!(path.is_file());
    ///
    /// file.drop_async().await; // Explicitly drop the TempFile
    ///
    /// assert!(!path.exists());
    /// # Ok::<(), Error>(())
    /// # });
    /// ```
    pub async fn drop_async(self) {
        let TempFile { file, path } = self;
        // Close the local read-write handle before attempting deletion.
        drop(file);

        path.drop_async().await;
    }

    /// Closes the file, deleting it when this is the last reference to an owned
    /// file, and **returns the removal result** so the caller can observe a
    /// deletion failure - unlike the implicit `Drop`, which has no way to report
    /// one. This is the synchronous sibling of [`drop_async`](Self::drop_async);
    /// prefer `drop_async` inside an async context to avoid blocking the runtime
    /// on the `unlink` syscall.
    ///
    /// If other clones still reference the file, cleanup is left to them and
    /// `Ok(())` is returned. On error the file is left in place and the error is
    /// returned; no further automatic deletion is attempted (a synchronous retry
    /// of the same failing syscall would be pointless), so the caller owns the
    /// file and may inspect, retry, or remove it. This differs from
    /// [`drop_async`](Self::drop_async), whose synchronous `Drop` backstop is a
    /// genuinely different deletion mechanism after a possibly-cancelled async
    /// removal.
    ///
    /// ## Example
    ///
    /// ```rust
    /// # use async_tempfile::{TempFile, Error};
    /// # let _ = tokio_test::block_on(async {
    /// let file = TempFile::new().await?;
    /// let path = file.file_path().to_path_buf();
    ///
    /// file.close()?; // Explicitly close, surfacing any deletion error.
    ///
    /// assert!(!path.exists());
    /// # Ok::<(), Error>(())
    /// # });
    /// ```
    ///
    /// # Errors
    ///
    /// Returns the I/O error of the removal if the system cannot delete the file. The file
    /// then stays in place.
    pub fn close(self) -> std::io::Result<()> {
        let TempFile { file, path } = self;
        // Close the local read-write handle before attempting deletion (matters
        // on platforms that lock open files, such as Windows).
        drop(file);

        path.close()
    }

    /// Creates a file named `{prefix}{random}{suffix}` with an unpredictable,
    /// collision-resistant random core, using an exclusive (`O_EXCL`) create and
    /// retrying on the (astronomically unlikely) collision. Shared by `new_in`
    /// and [`crate::TempFileBuilder`].
    pub(crate) async fn create_with_affixes(
        dir: &Path,
        prefix: &str,
        suffix: &str,
    ) -> Result<Self, Error> {
        let (file, path) = temp_path::create_unique(dir, prefix, suffix, open_exclusive).await?;

        Ok(Self { file, path })
    }

    /// Gets the default temporary file directory.
    fn default_dir() -> PathBuf {
        std::env::temp_dir()
    }
}

/// Creates the file `path` and opens it to read and write.
///
/// The create is exclusive (`O_EXCL`). It fails if `path` exists, also if it
/// is a symbolic link. One handle creates and serves the file, so no second
/// file descriptor is necessary.
async fn open_exclusive(path: PathBuf) -> io::Result<File> {
    let mut options = OpenOptions::new();

    options
        .read(true)
        .write(true)
        .create_new(true)
        .open(path)
        .await
}

impl Debug for TempFile {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.path)
    }
}

/// Allows implicit treatment of `TempFile` as a File.
impl Deref for TempFile {
    type Target = File;

    fn deref(&self) -> &Self::Target {
        &self.file
    }
}

/// Allows implicit treatment of `TempFile` as a mutable File.
impl DerefMut for TempFile {
    fn deref_mut(&mut self) -> &mut File {
        &mut self.file
    }
}

impl Borrow<File> for TempFile {
    fn borrow(&self) -> &File {
        &self.file
    }
}

impl BorrowMut<File> for TempFile {
    fn borrow_mut(&mut self) -> &mut File {
        &mut self.file
    }
}

impl AsRef<File> for TempFile {
    fn as_ref(&self) -> &File {
        &self.file
    }
}

/// Forwarding `AsyncWrite` to the embedded File
impl AsyncWrite for TempFile {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<Result<usize, std::io::Error>> {
        Pin::new(&mut self.file).poll_write(cx, buf)
    }

    fn poll_flush(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        Pin::new(&mut self.file).poll_flush(cx)
    }

    fn poll_shutdown(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        Pin::new(&mut self.file).poll_shutdown(cx)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[IoSlice<'_>],
    ) -> Poll<Result<usize, std::io::Error>> {
        Pin::new(&mut self.file).poll_write_vectored(cx, bufs)
    }
}

/// Forwarding `AsyncRead` to the embedded File
impl AsyncRead for TempFile {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.file).poll_read(cx, buf)
    }
}

/// Forwarding `AsyncSeek` to the embedded File
impl AsyncSeek for TempFile {
    fn start_seek(mut self: Pin<&mut Self>, position: SeekFrom) -> std::io::Result<()> {
        Pin::new(&mut self.file).start_seek(position)
    }

    fn poll_complete(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<u64>> {
        Pin::new(&mut self.file).poll_complete(cx)
    }
}
