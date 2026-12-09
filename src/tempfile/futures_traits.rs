//! The `futures-io` traits for [`TempFile`].
//!
//! An `async-fs` file serves the traits directly. For a tokio file a small
//! adapter converts the buffer type and the seek model.

use super::TempFile;
use super::handle::Inner;
use futures_io::{AsyncRead, AsyncSeek, AsyncWrite};
use std::io::{self, IoSlice, SeekFrom};
use std::pin::Pin;
#[cfg(feature = "tokio")]
use std::task::ready;
use std::task::{Context, Poll};

impl AsyncRead for TempFile {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        match &mut self.get_mut().file.inner {
            Inner::AsyncFs(file) => Pin::new(file).poll_read(cx, buf),
            #[cfg(feature = "tokio")]
            Inner::Tokio(file) => {
                let mut target = tokio::io::ReadBuf::new(buf);
                ready!(tokio::io::AsyncRead::poll_read(
                    Pin::new(file),
                    cx,
                    &mut target
                ))?;

                Poll::Ready(Ok(target.filled().len()))
            }
        }
    }
}

impl AsyncWrite for TempFile {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.get_mut().file.poll_write(cx, buf)
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        self.get_mut().file.poll_write_vectored(cx, bufs)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.get_mut().file.poll_flush(cx)
    }

    fn poll_close(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.get_mut().file.poll_close(cx)
    }
}

impl AsyncSeek for TempFile {
    fn poll_seek(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        position: SeekFrom,
    ) -> Poll<io::Result<u64>> {
        let handle = &mut self.get_mut().file;

        match &mut handle.inner {
            Inner::AsyncFs(file) => Pin::new(file).poll_seek(cx, position),
            #[cfg(feature = "tokio")]
            Inner::Tokio(file) => {
                let mut file = Pin::new(file);

                if handle.seek != Some(position) {
                    // A seek that is in progress must complete before the next one starts.
                    ready!(tokio::io::AsyncSeek::poll_complete(file.as_mut(), cx))?;
                    tokio::io::AsyncSeek::start_seek(file.as_mut(), position)?;
                    handle.seek = Some(position);
                }

                let result = ready!(tokio::io::AsyncSeek::poll_complete(file, cx));
                handle.seek = None;

                Poll::Ready(result)
            }
        }
    }
}
