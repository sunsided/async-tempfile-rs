//! Tests for a drop while an operation of the file is still in progress.
//!
//! The backends write on a thread pool. After a drop, the pool can hold the
//! handle of the operating system for a short time. The file must still be
//! deleted, at the latest when the pool releases the handle.

use std::path::Path;
use std::time::{Duration, Instant};

/// The size of the write. It is larger than the buffers of the two backends,
/// so that the write is still in progress after the first poll.
const LARGE: usize = 64 * 1024 * 1024;

/// Waits until `path` does not exist.
///
/// # Panics
///
/// Panics if the path still exists after 10 seconds.
fn assert_deleted(path: &Path) {
    let start = Instant::now();

    while path.exists() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "the file was not deleted after the drop: {}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(feature = "tokio")]
#[tokio::test]
async fn tokio_file_is_deleted_after_a_drop_during_a_write() {
    use tokio::io::AsyncWriteExt;

    let mut file = async_tempfile::TokioTempFile::new().await.unwrap();
    let location = file.file_path().clone();
    let data = vec![7_u8; LARGE];

    let completed = futures_lite::future::poll_once(file.write_all(&data)).await;
    assert!(completed.is_none(), "the write must still be in progress");

    drop(file);
    assert_deleted(&location);
}

#[cfg(feature = "async-fs")]
#[test]
fn async_fs_file_is_deleted_after_a_drop_during_a_write() {
    use futures_lite::io::AsyncWriteExt;

    futures_lite::future::block_on(async {
        let mut file = async_tempfile::AsyncFsTempFile::new().await.unwrap();
        let location = file.file_path().clone();
        let data = vec![7_u8; LARGE];

        let completed = futures_lite::future::poll_once(file.write_all(&data)).await;
        assert!(completed.is_none(), "the write must still be in progress");

        drop(file);
        assert_deleted(&location);
    });
}

/// A second handle is open and has a write in progress when the last
/// reference goes away.
#[cfg(feature = "tokio")]
#[tokio::test]
async fn file_is_deleted_when_the_last_of_two_handles_drops_during_a_write() {
    use tokio::io::AsyncWriteExt;

    let file = async_tempfile::TempFile::new().await.unwrap();
    let mut second = file.open_rw().await.unwrap();
    let location = file.file_path().clone();
    let data = vec![7_u8; LARGE];

    let completed = futures_lite::future::poll_once(second.write_all(&data)).await;
    assert!(completed.is_none(), "the write must still be in progress");

    drop(file);
    assert!(
        location.exists(),
        "the second handle still refers to the file"
    );

    drop(second);
    assert_deleted(&location);
}
