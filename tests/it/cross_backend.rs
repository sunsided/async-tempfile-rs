//! Tests for the tokio I/O traits on a `TempFile` that uses the `async-fs`
//! backend. This is the case of a crate graph with the two features, where
//! the caller uses the tokio traits on an executor that is not tokio.

use async_tempfile::TempFile;
use futures_lite::future::block_on;
use std::io::SeekFrom;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

#[test]
fn tokio_traits_work_on_the_async_fs_backend() {
    block_on(async {
        let mut file = TempFile::new().await.unwrap();
        let location = file.file_path().clone();
        assert!(file.as_async_fs_file().is_some());
        assert!(file.as_tokio_file().is_none());

        file.write_all(b"hello world").await.unwrap();
        file.flush().await.unwrap();

        assert_eq!(file.seek(SeekFrom::Start(6)).await.unwrap(), 6);
        let mut text = String::new();
        file.read_to_string(&mut text).await.unwrap();
        assert_eq!(text, "world");

        assert_eq!(file.stream_position().await.unwrap(), 11);
        assert_eq!(file.seek(SeekFrom::End(-5)).await.unwrap(), 6);
        file.rewind().await.unwrap();

        let mut first = [0_u8; 5];
        file.read_exact(&mut first).await.unwrap();
        assert_eq!(&first, b"hello");

        file.shutdown().await.unwrap();
        file.drop_async().await;
        assert!(!location.exists());
    });
}

#[test]
fn persist_flushes_on_the_async_fs_backend() {
    block_on(async {
        let target = std::env::temp_dir().join(format!(
            "cross_backend_persist_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));

        let mut file = TempFile::new().await.unwrap();
        // No flush here: `persist` must flush the data itself.
        file.write_all(b"persisted").await.unwrap();

        let moved = file.persist(&target).await.unwrap();
        assert_eq!(std::fs::read(&moved).unwrap(), b"persisted");
        std::fs::remove_file(moved).unwrap();
    });
}
