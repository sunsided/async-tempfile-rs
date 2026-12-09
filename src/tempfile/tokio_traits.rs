//! The tokio I/O traits for [`TempFileOn`].
//!
//! A tokio file serves the traits directly. For an `async-fs` file a small
//! adapter converts the buffer type and the seek model.

use super::TempFileOn;
use super::handle::Inner;
use crate::backend::Backend;
use std::io::{self, IoSlice, SeekFrom};
use std::pin::Pin;
#[cfg(feature = "async-fs")]
use std::task::ready;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncSeek, AsyncWrite, ReadBuf};

impl<B: Backend> AsyncRead for TempFileOn<B> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match &mut self.get_mut().file.inner {
            Inner::Tokio(file) => Pin::new(file).poll_read(cx, buf),
            #[cfg(feature = "async-fs")]
            Inner::AsyncFs(file) => {
                let target = buf.initialize_unfilled();
                let read = ready!(futures_io::AsyncRead::poll_read(Pin::new(file), cx, target))?;
                buf.advance(read);

                Poll::Ready(Ok(()))
            }
        }
    }
}

impl<B: Backend> AsyncWrite for TempFileOn<B> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.get_mut().file.poll_write(cx, buf)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.get_mut().file.poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.get_mut().file.poll_close(cx)
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        self.get_mut().file.poll_write_vectored(cx, bufs)
    }
}

impl<B: Backend> AsyncSeek for TempFileOn<B> {
    fn start_seek(self: Pin<&mut Self>, position: SeekFrom) -> io::Result<()> {
        let handle = &mut self.get_mut().file;

        match &mut handle.inner {
            Inner::Tokio(file) => Pin::new(file).start_seek(position),
            #[cfg(feature = "async-fs")]
            Inner::AsyncFs(_) => {
                // The seek runs in `poll_complete`, because only that call can wait.
                handle.seek = Some(position);
                Ok(())
            }
        }
    }

    fn poll_complete(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<u64>> {
        let handle = &mut self.get_mut().file;

        match &mut handle.inner {
            Inner::Tokio(file) => Pin::new(file).poll_complete(cx),
            #[cfg(feature = "async-fs")]
            Inner::AsyncFs(file) => {
                if let Some(target) = handle.seek {
                    let result =
                        ready!(futures_io::AsyncSeek::poll_seek(Pin::new(file), cx, target));
                    handle.seek = None;
                    handle.position = result?;
                }

                Poll::Ready(Ok(handle.position))
            }
        }
    }
}
