//! The open file of a [`TempFileOn`](super::TempFileOn) and the choice of its backend.

use crate::backend::sealed::Choice;

use std::fs::Metadata;
#[cfg(all(feature = "tokio", feature = "async-fs"))]
use std::io::SeekFrom;
use std::io::{self, IoSlice};
use std::path::Path;
use std::pin::Pin;
use std::task::{Context, Poll};

/// The file type of the backend that opened the file.
///
/// The files are large values. The box keeps a `TempFileOn` small, so that a
/// move of it, or a `Result` that returns it as the error, stays cheap.
pub(super) enum Inner {
    /// A file of the tokio runtime.
    #[cfg(feature = "tokio")]
    Tokio(Box<tokio::fs::File>),

    /// A file of the `async-fs` crate. It works with every executor.
    #[cfg(feature = "async-fs")]
    AsyncFs(Box<async_fs::File>),
}

/// An open file, and the seek state that the trait adapters need.
pub(super) struct FileHandle {
    /// The file of the selected backend.
    pub(super) inner: Inner,

    /// The target of a seek that started and did not complete.
    ///
    /// The tokio traits split a seek into two calls and the `futures-io`
    /// traits do not. This field connects the two models when the trait
    /// family and the backend are different.
    #[cfg(all(feature = "tokio", feature = "async-fs"))]
    pub(super) seek: Option<SeekFrom>,

    /// The position that the last completed seek returned.
    #[cfg(all(feature = "tokio", feature = "async-fs"))]
    pub(super) position: u64,
}

/// Applies an async method of the same name to the file of each backend.
macro_rules! on_file {
    ($handle:expr, $file:ident => $call:expr) => {
        match &$handle.inner {
            #[cfg(feature = "tokio")]
            Inner::Tokio($file) => $call,
            #[cfg(feature = "async-fs")]
            Inner::AsyncFs($file) => $call,
        }
    };
}

/// Applies a poll method of `AsyncWrite` to the file of each backend. The two
/// trait families use the same signature for these methods.
macro_rules! poll_write_op {
    ($handle:expr, $tokio:ident, $futures:ident($($arg:expr),*)) => {
        match &mut $handle.inner {
            #[cfg(feature = "tokio")]
            Inner::Tokio(file) => tokio::io::AsyncWrite::$tokio(Pin::new(file), $($arg),*),
            #[cfg(feature = "async-fs")]
            Inner::AsyncFs(file) => futures_io::AsyncWrite::$futures(Pin::new(file), $($arg),*),
        }
    };
}

impl FileHandle {
    /// Wraps the file of a backend.
    fn new(inner: Inner) -> Self {
        Self {
            inner,
            #[cfg(all(feature = "tokio", feature = "async-fs"))]
            seek: None,
            #[cfg(all(feature = "tokio", feature = "async-fs"))]
            position: 0,
        }
    }

    /// Opens `path` to read, and also to write if `write` is `true`. With
    /// `create_new` the call creates the file and fails if the path exists.
    /// `choice` selects the backend.
    pub(super) async fn open(
        path: &Path,
        write: bool,
        create_new: bool,
        choice: Choice,
    ) -> io::Result<Self> {
        let inner = match choice {
            Choice::Dynamic => open_dynamic(path, write, create_new).await,
            #[cfg(feature = "tokio")]
            Choice::Tokio => open_tokio(path, write, create_new).await,
            #[cfg(feature = "async-fs")]
            Choice::AsyncFs => open_async_fs(path, write, create_new).await,
        };

        inner.map(Self::new)
    }

    /// Returns `true` if a file that `choice` opens can be this file.
    pub(super) fn fits(&self, choice: Choice) -> bool {
        match (choice, &self.inner) {
            (Choice::Dynamic, _) => true,
            #[cfg(feature = "tokio")]
            (Choice::Tokio, Inner::Tokio(_)) => true,
            #[cfg(feature = "async-fs")]
            (Choice::AsyncFs, Inner::AsyncFs(_)) => true,
            #[cfg(all(feature = "tokio", feature = "async-fs"))]
            _ => false,
        }
    }

    /// Makes a second handle that shares the cursor with this one.
    #[cfg_attr(
        not(feature = "tokio"),
        expect(
            clippy::unused_async,
            clippy::unused_async_trait_impl,
            reason = "the signature is the same for each backend"
        )
    )]
    pub(super) async fn try_clone(&self) -> io::Result<Self> {
        match &self.inner {
            #[cfg(feature = "tokio")]
            Inner::Tokio(file) => file
                .try_clone()
                .await
                .map(|file| Self::new(Inner::Tokio(Box::new(file)))),
            #[cfg(feature = "async-fs")]
            Inner::AsyncFs(file) => {
                duplicate(file).map(|file| Self::new(Inner::AsyncFs(Box::new(file))))
            }
        }
    }

    /// Syncs all data and metadata of the file to the disk.
    pub(super) async fn sync_all(&self) -> io::Result<()> {
        on_file!(self, file => file.sync_all().await)
    }

    /// Syncs the data of the file to the disk.
    pub(super) async fn sync_data(&self) -> io::Result<()> {
        on_file!(self, file => file.sync_data().await)
    }

    /// Sets the length of the file to `size` bytes.
    pub(super) async fn set_len(&self, size: u64) -> io::Result<()> {
        on_file!(self, file => file.set_len(size).await)
    }

    /// Returns the metadata of the file.
    pub(super) async fn metadata(&self) -> io::Result<Metadata> {
        on_file!(self, file => file.metadata().await)
    }

    /// Writes bytes from `buf` to the file.
    pub(super) fn poll_write(
        &mut self,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        poll_write_op!(self, poll_write, poll_write(cx, buf))
    }

    /// Writes bytes from `bufs` to the file.
    pub(super) fn poll_write_vectored(
        &mut self,
        cx: &mut Context<'_>,
        bufs: &[IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        poll_write_op!(self, poll_write_vectored, poll_write_vectored(cx, bufs))
    }

    /// Flushes the written bytes to the file.
    pub(super) fn poll_flush(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        poll_write_op!(self, poll_flush, poll_flush(cx))
    }

    /// Flushes and shuts down the write side of the file.
    pub(super) fn poll_close(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        poll_write_op!(self, poll_shutdown, poll_close(cx))
    }
}

/// Opens `path` with the backend that fits the caller.
///
/// Inside a tokio runtime, and with the `tokio` feature, the file is a tokio
/// file. In all other cases it is an `async-fs` file. With only the `tokio`
/// feature it is always a tokio file, which needs a tokio runtime.
async fn open_dynamic(path: &Path, write: bool, create_new: bool) -> io::Result<Inner> {
    #[cfg(all(feature = "tokio", feature = "async-fs"))]
    if !crate::fs::in_tokio() {
        return open_async_fs(path, write, create_new).await;
    }

    #[cfg(feature = "tokio")]
    let inner = open_tokio(path, write, create_new).await;
    #[cfg(not(feature = "tokio"))]
    let inner = open_async_fs(path, write, create_new).await;

    inner
}

/// Opens `path` as a tokio file.
#[cfg(feature = "tokio")]
async fn open_tokio(path: &Path, write: bool, create_new: bool) -> io::Result<Inner> {
    let mut options = tokio::fs::OpenOptions::new();
    options.read(true).write(write).create_new(create_new);

    options
        .open(path)
        .await
        .map(|file| Inner::Tokio(Box::new(file)))
}

/// Opens `path` as an `async-fs` file.
#[cfg(feature = "async-fs")]
async fn open_async_fs(path: &Path, write: bool, create_new: bool) -> io::Result<Inner> {
    let mut options = async_fs::OpenOptions::new();
    options.read(true).write(write).create_new(create_new);

    options
        .open(path)
        .await
        .map(|file| Inner::AsyncFs(Box::new(file)))
}

/// Duplicates the handle of an `async-fs` file. The crate has no function
/// for this, so the operating system duplicates the descriptor.
#[cfg(all(feature = "async-fs", unix))]
fn duplicate(file: &async_fs::File) -> io::Result<async_fs::File> {
    use std::os::fd::AsFd;

    file.as_fd().try_clone_to_owned().map(async_fs::File::from)
}

/// Duplicates the handle of an `async-fs` file. The crate has no function
/// for this, so the operating system duplicates the handle.
#[cfg(all(feature = "async-fs", windows))]
fn duplicate(file: &async_fs::File) -> io::Result<async_fs::File> {
    use std::os::windows::io::AsHandle;

    file.as_handle()
        .try_clone_to_owned()
        .map(async_fs::File::from)
}

/// Reports that this platform cannot duplicate the handle of an `async-fs` file.
#[cfg(all(feature = "async-fs", not(any(unix, windows))))]
fn duplicate(_file: &async_fs::File) -> io::Result<async_fs::File> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "this platform cannot duplicate the handle of an async-fs file",
    ))
}
