//! Deadlock watchdog (invariants 1 & 2).

use super::WATCHDOG;
use async_tempfile::{TempDir, TempFile};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sync_drop_on_multi_thread_runtime_does_not_deadlock() {
    let path = tokio::time::timeout(WATCHDOG, async {
        let file = TempFile::new().await.unwrap();
        let path = file.file_path().clone();
        drop(file); // synchronous Drop on a runtime worker thread
        path
    })
    .await
    .expect("synchronous drop must not deadlock on a multi-thread runtime");

    assert!(!path.exists());
}

#[tokio::test(flavor = "current_thread")]
async fn sync_drop_on_current_thread_runtime_does_not_deadlock() {
    let path = tokio::time::timeout(WATCHDOG, async {
        let dir = TempDir::new().await.unwrap();
        let path = dir.dir_path().clone();
        drop(dir);
        path
    })
    .await
    .expect("synchronous drop must not deadlock on a current-thread runtime");

    assert!(!path.exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn drop_async_does_not_deadlock() {
    let path = tokio::time::timeout(WATCHDOG, async {
        let file = TempFile::new().await.unwrap();
        let path = file.file_path().clone();
        file.drop_async().await;
        path
    })
    .await
    .expect("drop_async must not deadlock");

    assert!(!path.exists());
}
