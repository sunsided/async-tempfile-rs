//! The [`TempPath`] type: a temporary file without an open handle.
//!
//! The module also holds the creation steps that all file types share. A file
//! type supplies only the function that opens its handle.

use crate::random_name::random_core_name;
use crate::{AtomicOwnership, Error, MAX_NAME_ATTEMPTS, Ownership, PersistError};
use std::fmt::{Debug, Formatter};
use std::future::Future;
use std::io::{self, ErrorKind};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Default prefix of a generated file name.
pub(crate) const FILE_PREFIX: &str = "atmp_";

/// The path of a temporary file. The file is deleted when the last clone of
/// the value is dropped.
///
/// A `TempPath` holds no open file handle and needs no async runtime. Use it
/// with a runtime that has its own file type: create the path here, then open
/// the file with the API of that runtime.
///
/// A clone shares the file. The file stays until the last clone is dropped.
///
/// ## Example
///
/// ```
/// # use async_tempfile::{TempPath, Error};
/// # let _ = tokio_test::block_on(async {
/// let path = TempPath::new().await?;
///
/// // The empty file exists. Open it with the file API of your runtime.
/// std::fs::write(&path, b"hello")?;
/// assert_eq!(std::fs::read(&path)?, b"hello");
///
/// // Deletes the file.
/// let location = path.to_path_buf();
/// drop(path);
/// assert!(!location.exists());
/// # Ok::<(), Error>(())
/// # });
/// ```
#[derive(Clone)]
pub struct TempPath {
    /// The shared state. The `Arc` keeps the file until the last clone is dropped.
    core: Arc<PathCore>,
}

/// The state that all clones of a [`TempPath`] share. Its `Drop` deletes the file.
struct PathCore {
    /// The path of the file.
    path: PathBuf,

    /// `Owned` if `Drop` must delete the file. The value is atomic because
    /// `Drop` reads it and must never block on a lock.
    ownership: AtomicOwnership,
}

impl TempPath {
    /// Creates a new, empty temporary file in the system temporary directory.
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

    /// Creates a new, empty temporary file in `dir`. See [`TempPath::new`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDirectory`] if `dir` does not exist or is not a directory.
    /// Returns [`Error::Io`] if the system cannot create the file.
    pub async fn new_in<P: AsRef<Path>>(dir: P) -> Result<Self, Error> {
        Self::create_with_affixes(dir.as_ref(), FILE_PREFIX, "").await
    }

    /// Wraps an existing file.
    ///
    /// With [`Ownership::Borrowed`] the file is not deleted when the value is dropped.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidFile`] if `path` is not an existing file.
    pub async fn from_existing<P: Into<PathBuf>>(
        path: P,
        ownership: Ownership,
    ) -> Result<Self, Error> {
        let path = path.into();
        if !crate::fs::is_file(&path).await {
            return Err(Error::InvalidFile);
        }

        Ok(Self::guard(path, ownership))
    }

    /// Creates a builder that sets the prefix, the suffix and the directory.
    /// Finish it with [`TempFileBuilder::create_path`](crate::TempFileBuilder::create_path).
    #[must_use]
    pub fn builder() -> crate::TempFileBuilder {
        crate::TempFileBuilder::new()
    }

    /// Returns the path of the file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.core.path
    }

    /// Returns `Owned` if the file is deleted when the last clone is dropped.
    #[must_use]
    pub fn ownership(&self) -> Ownership {
        self.core.ownership.get()
    }

    /// Stops the automatic deletion and returns the path of the file.
    ///
    /// This applies to all clones: none of them deletes the file.
    #[must_use]
    pub fn keep(self) -> PathBuf {
        self.core.ownership.set_borrowed();

        self.core.path.clone()
    }

    /// Moves the file to `target` and stops the automatic deletion.
    ///
    /// The move is a rename. Thus `target` must be on the same file system, and
    /// an existing file at `target` is replaced.
    ///
    /// # Errors
    ///
    /// Returns a [`PersistError`] if the rename fails. The file then stays at
    /// [`PersistError::path`] and is not deleted.
    pub async fn persist<P: AsRef<Path>>(self, target: P) -> Result<PathBuf, PersistError> {
        let target = target.as_ref().to_path_buf();
        let result = crate::fs::rename(&self.core.path, &target).await;

        // Disarm in both cases. On failure the caller keeps the data at the
        // old path, and the error reports that path.
        self.core.ownership.set_borrowed();

        match result {
            Ok(()) => Ok(target),
            Err(e) => Err(PersistError {
                error: Error::Io(e),
                path: self.core.path.clone(),
            }),
        }
    }

    /// Drops the value and deletes the file with async I/O, if this is the
    /// last clone of an owned file.
    ///
    /// The synchronous `Drop` stays armed until the deletion succeeds. Thus the
    /// file is also deleted if this future is cancelled or panics.
    pub async fn drop_async(self) {
        // Only the last clone deletes. The `Drop` of the other clones does the
        // cleanup otherwise.
        let Some(core) = Arc::into_inner(self.core) else {
            return;
        };

        if core.ownership.is_owned() {
            // `core` is still armed at the await point. Disarm it only after
            // the removal is confirmed.
            match crate::fs::remove_file(&core.path).await {
                Ok(()) => core.ownership.set_borrowed(),
                Err(e) if e.kind() == ErrorKind::NotFound => core.ownership.set_borrowed(),
                // Stay armed: the synchronous `Drop` tries the removal again.
                Err(_) => {}
            }
        }
    }

    /// Drops the value and deletes the file on the calling thread, if this is
    /// the last clone of an owned file. Returns the result of the deletion.
    ///
    /// If other clones exist, the call returns `Ok(())` and leaves the cleanup
    /// to them.
    ///
    /// # Errors
    ///
    /// Returns the I/O error of the removal if the system cannot delete the file. The file
    /// then stays in place, and no second attempt occurs.
    pub fn close(self) -> io::Result<()> {
        let Some(core) = Arc::into_inner(self.core) else {
            return Ok(());
        };

        if !core.ownership.is_owned() {
            return Ok(());
        }

        // Disarm in all cases. A second attempt in `Drop` would repeat the
        // same system call for no benefit.
        core.ownership.set_borrowed();

        match std::fs::remove_file(&core.path) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Creates an empty file named `{prefix}{random}{suffix}` in `dir`.
    pub(crate) async fn create_with_affixes(
        dir: &Path,
        prefix: &str,
        suffix: &str,
    ) -> Result<Self, Error> {
        let ((), path) = create_unique(dir, prefix, suffix, create_empty).await?;

        Ok(path)
    }

    /// Returns the path as the `PathBuf` that the value stores.
    #[cfg(any(feature = "tokio", feature = "async-fs"))]
    pub(crate) fn path_buf(&self) -> &PathBuf {
        &self.core.path
    }

    /// Wraps `path` without a check of the file system.
    pub(crate) fn guard(path: PathBuf, ownership: Ownership) -> Self {
        let core = PathCore {
            path,
            ownership: AtomicOwnership::new(ownership),
        };

        Self {
            core: Arc::new(core),
        }
    }
}

/// Creates the empty file `path` and closes it. This is the open function of [`TempPath`].
async fn create_empty(path: PathBuf) -> io::Result<()> {
    crate::fs::create_new_file(&path).await
}

/// Creates a file with a generated name in `dir` and returns its handle and its guard.
///
/// `open` must create the file exclusively and return its handle. The
/// function calls `open` again with a new name if the name is in use, at most
/// [`MAX_NAME_ATTEMPTS`] times.
///
/// # Errors
///
/// Returns [`Error::InvalidDirectory`] if `dir` is not a directory, and
/// [`Error::InvalidAffix`] if the affixes do not compose into one file name.
/// Returns [`Error::Io`] with the error of `open` in all other cases.
pub(crate) async fn create_unique<T, F, Fut>(
    dir: &Path,
    prefix: &str,
    suffix: &str,
    open: F,
) -> Result<(T, TempPath), Error>
where
    F: Fn(PathBuf) -> Fut,
    Fut: Future<Output = io::Result<T>>,
{
    if !crate::fs::is_dir(dir).await {
        return Err(Error::InvalidDirectory);
    }

    // Affixes are parts of a file name, not paths. A separator or a drive
    // would let the composed name leave `dir`.
    if !crate::affixes_are_safe(prefix, suffix) {
        return Err(Error::InvalidAffix);
    }

    let mut last_err = None;
    for _ in 0..MAX_NAME_ATTEMPTS {
        let path = dir.join(format!("{prefix}{}{suffix}", random_core_name()));

        match open(path.clone()).await {
            Ok(handle) => return Ok((handle, TempPath::guard(path, Ownership::Owned))),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => last_err = Some(e),
            Err(e) => return Err(Error::Io(e)),
        }
    }

    Err(last_err.map_or(Error::InvalidFile, Error::Io))
}

/// Creates the file `name` in `dir` and returns its handle and its guard.
///
/// `open` must create the file exclusively and return its handle.
///
/// # Errors
///
/// Returns [`Error::InvalidDirectory`] if `dir` is not a directory, and
/// [`Error::InvalidFile`] if `name` is not a single file name.
/// Returns [`Error::Io`] with the error of `open` in all other cases.
#[cfg(any(feature = "tokio", feature = "async-fs"))]
pub(crate) async fn create_named<T, F, Fut>(
    dir: &Path,
    name: &str,
    open: F,
) -> Result<(T, TempPath), Error>
where
    F: FnOnce(PathBuf) -> Fut,
    Fut: Future<Output = io::Result<T>>,
{
    if !crate::fs::is_dir(dir).await {
        return Err(Error::InvalidDirectory);
    }

    if !crate::name_is_safe(name) {
        return Err(Error::InvalidFile);
    }

    let path = dir.join(name);
    let handle = open(path.clone()).await?;

    Ok((handle, TempPath::guard(path, Ownership::Owned)))
}

/// Deletes the file if the value is still `Owned`.
impl Drop for PathCore {
    fn drop(&mut self) {
        if !self.ownership.is_owned() {
            return;
        }

        // Synchronous on purpose: `Drop` can run on a runtime worker thread
        // and must not enter the runtime again. A file type closes its handle
        // before this point, which Windows needs for the deletion.
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Debug for TempPath {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.core.path)
    }
}

/// Lets a `TempPath` serve where a `Path` is expected.
impl Deref for TempPath {
    type Target = Path;

    fn deref(&self) -> &Self::Target {
        &self.core.path
    }
}

impl AsRef<Path> for TempPath {
    fn as_ref(&self) -> &Path {
        &self.core.path
    }
}
