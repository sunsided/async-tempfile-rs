//! The [`TempFileOn`] type and its aliases.

mod branded;
#[cfg(feature = "async-fs")]
mod futures_traits;
mod handle;
#[cfg(feature = "tokio")]
mod tokio_traits;

use self::handle::FileHandle;
use crate::backend::{Backend, Dynamic};
use std::borrow::Borrow;
use std::fmt::{Debug, Formatter};
use std::fs::Metadata;
use std::future::poll_fn;
use std::io;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use crate::temp_path::{self, FILE_PREFIX};
use crate::{Error, Ownership, PersistError, TempPath};
#[cfg(feature = "uuid")]
use uuid::Uuid;

/// A named temporary file that will be cleaned automatically
/// after the last reference to it is dropped.
///
/// The type parameter `B` selects the backend of the file. Use the aliases:
///
/// * [`TempFile`] selects the backend when it opens the file. It works with
///   every executor.
/// * `TokioTempFile` always holds a `tokio::fs::File` and has `Deref` to it.
/// * `AsyncFsTempFile` always holds a file of the `async-fs` crate and has
///   `Deref` to it.
///
/// All of them have the same functions. Call the constructors through an
/// alias, for example `TempFile::new()`.
///
/// ## Async runtimes
///
/// [`TempFile`] selects the backend when it opens the file:
///
/// * Inside a tokio runtime, and with the `tokio` feature, the file is a
///   `tokio::fs::File`.
/// * In all other cases, with the `async-fs` feature, the file is a file of
///   the `async-fs` crate, which has its own thread pool.
/// * With only the `tokio` feature, the type needs a tokio runtime.
///
/// With the `tokio` feature the type implements the tokio I/O traits. With
/// the `async-fs` feature it implements the `futures-io` traits. With the two
/// features it implements the two trait families, for each backend.
///
/// ## Flush before the drop
///
/// The backends write on a thread pool. Written data that is not flushed can
/// be lost when the handle closes. Flush the file after the last write.
/// [`TempFileOn::persist`] flushes for you. [`TempFileOn::keep`] is
/// synchronous and cannot flush.
pub struct TempFileOn<B: Backend = Dynamic> {
    /// A local reference to the file. Used to write to or read from the file.
    ///
    /// Field order matters: `file` is declared before `path` so that this local
    /// handle is dropped (closed) before the shared guard is released and the
    /// file is deleted. Required for correct deletion on Windows, which refuses
    /// to delete a file while a handle to it is open.
    file: FileHandle,

    /// The shared guard of the path. It deletes the file when its last clone
    /// is dropped.
    path: TempPath,

    /// The marker of the backend. It holds no data.
    backend: PhantomData<fn() -> B>,
}

/// A temporary file that works with every executor. It selects its backend
/// when it opens the file. See [`TempFileOn`] for all functions.
pub type TempFile = TempFileOn<Dynamic>;

/// A temporary file that always holds a `tokio::fs::File`, with `Deref` to
/// that file. It needs a tokio runtime. See [`TempFileOn`] for all functions.
///
/// ```
/// # use async_tempfile::{TokioTempFile, Error};
/// # let _ = tokio_test::block_on(async {
/// let file = TokioTempFile::new().await?;
///
/// // A method of `tokio::fs::File`, through `Deref`.
/// let permissions = file.metadata().await?.permissions();
/// file.set_permissions(permissions).await?;
/// # Ok::<(), Error>(())
/// # });
/// ```
#[cfg_attr(docsrs, doc(cfg(feature = "tokio")))]
#[cfg(feature = "tokio")]
pub type TokioTempFile = TempFileOn<crate::backend::Tokio>;

/// A temporary file that always holds a file of the `async-fs` crate, with
/// `Deref` to that file. It works with every executor. See [`TempFileOn`] for
/// all functions.
#[cfg_attr(docsrs, doc(cfg(feature = "async-fs")))]
#[cfg(feature = "async-fs")]
pub type AsyncFsTempFile = TempFileOn<crate::backend::AsyncFs>;

impl<B: Backend> TempFileOn<B> {
    /// Joins an open file and the guard of its path.
    fn from_parts(file: FileHandle, path: TempPath) -> Self {
        Self {
            file,
            path,
            backend: PhantomData,
        }
    }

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
            temp_path::create_named(dir.borrow(), name.as_ref(), open_exclusive::<B>).await?;

        Ok(Self::from_parts(file, path))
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
        let file = FileHandle::open(path, true, false, B::CHOICE).await?;

        Ok(Self::from_parts(
            file,
            TempPath::guard(path.to_path_buf(), ownership),
        ))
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
    #[must_use]
    pub fn file_path(&self) -> &PathBuf {
        self.path.path_buf()
    }

    /// Opens a new `TempFile` instance in read-write mode.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] if the system cannot open the file to read and write.
    pub async fn open_rw(&self) -> Result<Self, Error> {
        let file = FileHandle::open(self.path.path(), true, false, B::CHOICE).await?;

        Ok(Self::from_parts(file, self.path.clone()))
    }

    /// Opens a new `TempFile` instance in read-only mode.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] if the system cannot open the file to read.
    pub async fn open_ro(&self) -> Result<Self, Error> {
        let file = FileHandle::open(self.path.path(), false, false, B::CHOICE).await?;

        Ok(Self::from_parts(file, self.path.clone()))
    }

    /// Creates a new `TempFile` instance that shares the same underlying
    /// file handle as the existing `TempFile` instance.
    /// Reads, writes, and seeks will affect both `TempFile` instances simultaneously.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] if the system cannot duplicate the file handle.
    pub async fn try_clone(&self) -> Result<Self, Error> {
        let file = self.file.try_clone().await?;

        Ok(Self::from_parts(file, self.path.clone()))
    }

    /// Returns the tokio file, or `None` if the file uses the `async-fs` backend.
    ///
    /// The file is a tokio file if a tokio runtime was current when the
    /// `TempFile` opened it.
    #[cfg_attr(docsrs, doc(cfg(feature = "tokio")))]
    #[cfg(feature = "tokio")]
    #[must_use]
    pub fn as_tokio_file(&self) -> Option<&tokio::fs::File> {
        match &self.file.inner {
            handle::Inner::Tokio(file) => Some(&**file),
            #[cfg(feature = "async-fs")]
            handle::Inner::AsyncFs(_) => None,
        }
    }

    /// Returns the tokio file as a mutable reference, or `None` if the file
    /// uses the `async-fs` backend. See [`as_tokio_file`](Self::as_tokio_file).
    #[cfg_attr(docsrs, doc(cfg(feature = "tokio")))]
    #[cfg(feature = "tokio")]
    #[must_use]
    pub fn as_tokio_file_mut(&mut self) -> Option<&mut tokio::fs::File> {
        match &mut self.file.inner {
            handle::Inner::Tokio(file) => Some(&mut **file),
            #[cfg(feature = "async-fs")]
            handle::Inner::AsyncFs(_) => None,
        }
    }

    /// Returns the `async-fs` file, or `None` if the file uses the tokio backend.
    ///
    /// The file is an `async-fs` file if no tokio runtime was current when the
    /// `TempFile` opened it, or if the `tokio` feature is off.
    #[cfg_attr(docsrs, doc(cfg(feature = "async-fs")))]
    #[cfg(feature = "async-fs")]
    #[must_use]
    pub fn as_async_fs_file(&self) -> Option<&async_fs::File> {
        match &self.file.inner {
            handle::Inner::AsyncFs(file) => Some(&**file),
            #[cfg(feature = "tokio")]
            handle::Inner::Tokio(_) => None,
        }
    }

    /// Returns the `async-fs` file as a mutable reference, or `None` if the
    /// file uses the tokio backend. See
    /// [`as_async_fs_file`](Self::as_async_fs_file).
    #[cfg_attr(docsrs, doc(cfg(feature = "async-fs")))]
    #[cfg(feature = "async-fs")]
    #[must_use]
    pub fn as_async_fs_file_mut(&mut self) -> Option<&mut async_fs::File> {
        match &mut self.file.inner {
            handle::Inner::AsyncFs(file) => Some(&mut **file),
            #[cfg(feature = "tokio")]
            handle::Inner::Tokio(_) => None,
        }
    }

    /// Syncs all data and metadata of the file to the disk.
    ///
    /// # Errors
    ///
    /// Returns the I/O error of the operating system if the sync fails.
    pub async fn sync_all(&self) -> io::Result<()> {
        self.file.sync_all().await
    }

    /// Syncs the data of the file to the disk. The metadata can stay unsynced.
    ///
    /// # Errors
    ///
    /// Returns the I/O error of the operating system if the sync fails.
    pub async fn sync_data(&self) -> io::Result<()> {
        self.file.sync_data().await
    }

    /// Sets the length of the file to `size` bytes. A longer file gets zero
    /// bytes at the end, and a shorter file loses the bytes after `size`.
    ///
    /// # Errors
    ///
    /// Returns the I/O error of the operating system if the file is not open to write, or
    /// if the change of the length fails.
    pub async fn set_len(&self, size: u64) -> io::Result<()> {
        self.file.set_len(size).await
    }

    /// Returns the metadata of the file.
    ///
    /// # Errors
    ///
    /// Returns the I/O error of the operating system if the query fails.
    pub async fn metadata(&self) -> io::Result<Metadata> {
        self.file.metadata().await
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
    #[must_use]
    pub fn ownership(&self) -> Ownership {
        self.path.ownership()
    }

    /// Disables automatic deletion and returns the path of the underlying file,
    /// turning the temporary file into a permanent one.
    ///
    /// This affects every clone that shares the same underlying file: none of
    /// them will delete it when dropped. The call does not flush: flush the
    /// file first, or written data can be lost.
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
    #[must_use]
    pub fn keep(self) -> PathBuf {
        let Self { file, path, .. } = self;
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
    /// re-wrap it with [`TempFileOn::from_existing`] to restore automatic cleanup,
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
    /// Returns a [`PersistError`] if the flush or the rename fails. The temporary file then
    /// stays at [`PersistError::path`].
    pub async fn persist<P: AsRef<Path>>(self, target: P) -> Result<PathBuf, PersistError> {
        let Self { mut file, path, .. } = self;

        // Data that is not flushed can be lost when the handle closes.
        let flushed = poll_fn(|cx| file.poll_flush(cx)).await;

        // Close our handle before the rename: Windows refuses to move a file
        // while a handle to it is open.
        drop(file);

        if let Err(e) = flushed {
            return Err(PersistError {
                error: Error::Io(e),
                path: path.keep(),
            });
        }

        path.persist(target).await
    }

    /// Asynchronously drops the `TempFile`, ensuring any resources are properly released.
    /// This is useful for explicitly managing the lifecycle of the `TempFile`
    /// in an asynchronous context.
    ///
    /// When this is the last reference to an owned file, the file is removed
    /// with async I/O where the backend has it. The synchronous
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
        let Self { file, path, .. } = self;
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
        let Self { file, path, .. } = self;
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
        let (file, path) =
            temp_path::create_unique(dir, prefix, suffix, open_exclusive::<B>).await?;

        Ok(Self::from_parts(file, path))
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
async fn open_exclusive<B: Backend>(path: PathBuf) -> io::Result<FileHandle> {
    FileHandle::open(&path, true, true, B::CHOICE).await
}

impl<B: Backend> Debug for TempFileOn<B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.path)
    }
}
