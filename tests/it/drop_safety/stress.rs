//! Stress / leak detection (no leaks, no double-free, names unique).

use async_tempfile::{TempDir, TempFile};
use std::collections::HashSet;

// Modest concurrency: these run in parallel with every other test in this
// binary, so the peak open-file-descriptor count must stay well under a typical
// `ulimit -n` of 1024. Each live `TempFile` holds exactly one descriptor.
const TASKS: u32 = 8;
const ITERS: u32 = 25;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stress_concurrent_create_and_drop_leaves_nothing() {
    let dir = TempDir::new().await.unwrap();
    let dir_path = dir.dir_path().clone();

    let mut handles = Vec::new();
    for task in 0..TASKS {
        let d = dir_path.clone();
        handles.push(tokio::spawn(async move {
            for _ in 0..ITERS {
                let file = TempFile::new_in(d.as_path()).await.unwrap();
                // Exercise the shared-core clone path too.
                let clone = file.open_rw().await.unwrap();
                drop(clone);
                // Alternate between the sync and async drop paths.
                if task % 2 == 0 {
                    file.drop_async().await;
                } else {
                    drop(file);
                }
            }
        }));
    }
    for handle in handles {
        handle.await.unwrap();
    }

    // Every created file is owned and dropped → the directory must be empty.
    let mut entries = tokio::fs::read_dir(&dir_path).await.unwrap();
    let mut leftover = Vec::new();
    while let Some(entry) = entries.next_entry().await.unwrap() {
        leftover.push(entry.file_name());
    }
    assert!(leftover.is_empty(), "temporary files leaked: {leftover:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_auto_names_are_unique() {
    let dir = TempDir::new().await.unwrap();
    let dir_path = dir.dir_path().clone();

    let mut handles = Vec::new();
    for _ in 0..TASKS {
        let d = dir_path.clone();
        handles.push(tokio::spawn(async move {
            let mut paths = Vec::new();
            for _ in 0..ITERS {
                // The per-process counter (and UUIDv4 under the `uuid` feature)
                // makes every generated name unique for the lifetime of the
                // process, so the file can be dropped immediately - no need to
                // hold descriptors open to prove uniqueness.
                let file = TempFile::new_in(d.as_path()).await.unwrap();
                paths.push(file.file_path().clone());
            }
            paths
        }));
    }

    let mut all = HashSet::new();
    for handle in handles {
        for path in handle.await.unwrap() {
            assert!(all.insert(path.clone()), "duplicate temp name: {path:?}");
        }
    }
    assert_eq!(u32::try_from(all.len()), Ok(TASKS * ITERS));
}
