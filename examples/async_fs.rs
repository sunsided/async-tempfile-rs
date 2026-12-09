//! A temporary file and directory on an executor that is not tokio.
//!
//! The example uses `futures_lite::future::block_on`. The same code works
//! with smol and with each other executor that uses the `futures-io` traits.
//!
//! Run it with
//! `cargo run --example async_fs --no-default-features --features async-fs`.

use async_tempfile::{AsyncFsTempFile, TempDir, TempFile};
use futures_lite::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use std::io::SeekFrom;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    futures_lite::future::block_on(run())
}

/// Creates, writes, reads and persists a temporary file.
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    // The directory and all files in it are deleted when `dir` is dropped.
    let dir = TempDir::new().await?;

    // Outside a tokio runtime, `TempFile` holds a file of the `async-fs`
    // crate. That crate does the file I/O on its own thread pool.
    let mut file = TempFile::builder()
        .prefix("report_")
        .suffix(".txt")
        .dir(dir.dir_path())
        .create()
        .await?;
    println!("created {}", file.file_path().display());

    // Flush after the last write: data that is not flushed can be lost when
    // the handle closes.
    file.write_all(b"hello from async-fs").await?;
    file.flush().await?;

    file.seek(SeekFrom::Start(0)).await?;
    let mut text = String::new();
    file.read_to_string(&mut text).await?;
    println!("read back: {text}");

    // `persist` flushes, moves the file to a permanent path and stops the
    // deletion.
    let kept = file.persist(dir.dir_path().join("report.txt")).await?;
    println!("persisted to {}", kept.display());

    // `AsyncFsTempFile` always holds an `async-fs` file and has `Deref` to
    // it, for the methods of `async_fs::File` that `TempFile` does not have.
    let branded = AsyncFsTempFile::new_in(dir.dir_path().as_path()).await?;
    let permissions = branded.metadata().await?.permissions();
    println!("read-only: {}", permissions.readonly());

    // Deletes the file, and then the directory tree, on the thread pool.
    branded.drop_async().await;
    dir.drop_async().await;

    Ok(())
}
