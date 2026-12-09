//! Builders that configure the name and location of a temporary file or directory.

#[cfg(any(feature = "tokio", feature = "async-fs"))]
use crate::TempFile;
use crate::temp_path::FILE_PREFIX;
use crate::tempdir::DIR_PREFIX;
use crate::{Error, TempDir, TempPath};
use std::path::PathBuf;

/// A builder for configuring and creating a [`TempPath`], or a `TempFile`
/// with the `tokio` feature or the `async-fs` feature.
///
/// Obtain one via [`TempPath::builder`] or `TempFile::builder`. The file name is composed as
/// `{prefix}{random}{suffix}`, where the random core is unpredictable and
/// collision-resistant, and the file is created with an exclusive
/// (`O_EXCL`) create so it never clobbers an existing file.
///
/// ## Example
///
/// ```
/// # use async_tempfile::{TempPath, Error};
/// # let _ = tokio_test::block_on(async {
/// let path = TempPath::builder()
///     .prefix("session_")
///     .suffix(".tmp")
///     .dir(std::env::temp_dir())
///     .create_path()
///     .await?;
///
/// let name = path.file_name().unwrap().to_string_lossy().into_owned();
/// assert!(name.starts_with("session_"));
/// assert!(name.ends_with(".tmp"));
/// # Ok::<(), Error>(())
/// # });
/// ```
#[derive(Debug, Clone)]
pub struct TempFileBuilder {
    /// Directory for the file. `None` selects the system temporary directory.
    dir: Option<PathBuf>,
    /// Text before the random core of the file name.
    prefix: String,
    /// Text after the random core of the file name.
    suffix: String,
}

impl TempFileBuilder {
    /// Creates a builder with the default prefix, no suffix and the system
    /// temporary directory.
    pub(crate) fn new() -> Self {
        Self {
            dir: None,
            prefix: FILE_PREFIX.to_string(),
            suffix: String::new(),
        }
    }

    /// Sets the file name prefix. Defaults to `atmp_`.
    #[must_use]
    pub fn prefix<S: Into<String>>(mut self, prefix: S) -> Self {
        self.prefix = prefix.into();
        self
    }

    /// Sets the file name suffix (for example a file extension). Defaults to empty.
    #[must_use]
    pub fn suffix<S: Into<String>>(mut self, suffix: S) -> Self {
        self.suffix = suffix.into();
        self
    }

    /// Sets the directory to create the file in. Defaults to the system
    /// temporary directory ([`std::env::temp_dir`]).
    #[must_use]
    pub fn dir<P: Into<PathBuf>>(mut self, dir: P) -> Self {
        self.dir = Some(dir.into());
        self
    }

    /// Creates the temporary file with the configured options.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDirectory`] if the target directory does not exist or is not a
    /// directory.
    /// Returns [`Error::InvalidAffix`] if the prefix or the suffix contains a path separator or
    /// a drive prefix.
    /// Returns [`Error::Io`] if the system cannot create the file.
    #[cfg_attr(docsrs, doc(cfg(any(feature = "tokio", feature = "async-fs"))))]
    #[cfg(any(feature = "tokio", feature = "async-fs"))]
    pub async fn create(self) -> Result<TempFile, Error> {
        self.create_on().await
    }

    /// Creates the temporary file with the configured options and with the
    /// backend `B`, for example as a `TokioTempFile`.
    ///
    /// ```
    /// # #[cfg(feature = "tokio")]
    /// # let _ = tokio_test::block_on(async {
    /// # use async_tempfile::{TempFile, TokioTempFile, Error};
    /// let file: TokioTempFile = TempFile::builder().prefix("log_").create_on().await?;
    /// # Ok::<(), Error>(())
    /// # });
    /// ```
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`TempFileBuilder::create`].
    #[cfg_attr(docsrs, doc(cfg(any(feature = "tokio", feature = "async-fs"))))]
    #[cfg(any(feature = "tokio", feature = "async-fs"))]
    pub async fn create_on<B: crate::backend::Backend>(
        self,
    ) -> Result<crate::TempFileOn<B>, Error> {
        let dir = self.dir.unwrap_or_else(std::env::temp_dir);
        crate::TempFileOn::create_with_affixes(&dir, &self.prefix, &self.suffix).await
    }

    /// Creates the empty temporary file with the configured options and
    /// returns the guard of its path. This needs no async runtime.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDirectory`] if the target directory does not exist or is not a
    /// directory.
    /// Returns [`Error::InvalidAffix`] if the prefix or the suffix contains a path separator or
    /// a drive prefix.
    /// Returns [`Error::Io`] if the system cannot create the file.
    pub async fn create_path(self) -> Result<TempPath, Error> {
        let dir = self.dir.unwrap_or_else(std::env::temp_dir);
        TempPath::create_with_affixes(&dir, &self.prefix, &self.suffix).await
    }
}

/// A builder for configuring and creating a [`TempDir`].
///
/// Obtain one via [`TempDir::builder`]. The directory name is composed as
/// `{prefix}{random}{suffix}` with an unpredictable, collision-resistant random
/// core, created with an exclusive create.
///
/// ## Example
///
/// ```
/// # use async_tempfile::{TempDir, Error};
/// # let _ = tokio_test::block_on(async {
/// let dir = TempDir::builder()
///     .prefix("workspace_")
///     .create()
///     .await?;
///
/// let name = dir.dir_path().file_name().unwrap().to_string_lossy().into_owned();
/// assert!(name.starts_with("workspace_"));
/// # Ok::<(), Error>(())
/// # });
/// ```
#[derive(Debug, Clone)]
pub struct TempDirBuilder {
    /// Root for the directory. `None` selects the system temporary directory.
    root: Option<PathBuf>,
    /// Text before the random core of the directory name.
    prefix: String,
    /// Text after the random core of the directory name.
    suffix: String,
}

impl TempDirBuilder {
    /// Creates a builder with the default prefix, no suffix and the system
    /// temporary directory.
    pub(crate) fn new() -> Self {
        Self {
            root: None,
            prefix: DIR_PREFIX.to_string(),
            suffix: String::new(),
        }
    }

    /// Sets the directory name prefix. Defaults to `atmpd_`.
    #[must_use]
    pub fn prefix<S: Into<String>>(mut self, prefix: S) -> Self {
        self.prefix = prefix.into();
        self
    }

    /// Sets the directory name suffix. Defaults to empty.
    #[must_use]
    pub fn suffix<S: Into<String>>(mut self, suffix: S) -> Self {
        self.suffix = suffix.into();
        self
    }

    /// Sets the root directory to create the directory in. Defaults to the
    /// system temporary directory ([`std::env::temp_dir`]).
    #[must_use]
    pub fn dir<P: Into<PathBuf>>(mut self, root: P) -> Self {
        self.root = Some(root.into());
        self
    }

    /// Creates the temporary directory with the configured options.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDirectory`] if the root directory does not exist or is not a
    /// directory.
    /// Returns [`Error::InvalidAffix`] if the prefix or the suffix contains a path separator or
    /// a drive prefix.
    /// Returns [`Error::Io`] if the system cannot create the directory.
    pub async fn create(self) -> Result<TempDir, Error> {
        let root = self.root.unwrap_or_else(std::env::temp_dir);
        TempDir::create_with_affixes(&root, &self.prefix, &self.suffix).await
    }
}
