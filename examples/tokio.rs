//! A temporary file and directory on the tokio runtime.
//!
//! Run it with `cargo run --example tokio`.

use async_tempfile::{TempDir, TempFile, TokioTempFile};
use std::io::SeekFrom;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The directory and all files in it are deleted when `dir` is dropped.
    let dir = TempDir::new().await?;

    // Inside a tokio runtime, `TempFile` holds a `tokio::fs::File`.
    let mut file = TempFile::builder()
        .prefix("report_")
        .suffix(".txt")
        .dir(dir.dir_path())
        .create()
        .await?;
    println!("created {}", file.file_path().display());

    file.write_all(b"hello from tokio").await?;
    file.flush().await?;

    file.seek(SeekFrom::Start(0)).await?;
    let mut text = String::new();
    file.read_to_string(&mut text).await?;
    println!("read back: {text}");

    // A second handle shares the file. The file is deleted when the last
    // handle is dropped.
    let reader = file.open_ro().await?;
    drop(file);
    println!("still there: {}", reader.file_path().is_file());

    // `persist` moves the file to a permanent path and stops the deletion.
    let kept = reader.persist(dir.dir_path().join("report.txt")).await?;
    println!("persisted to {}", kept.display());

    // `TokioTempFile` always holds a tokio file and has `Deref` to it, for
    // the methods of `tokio::fs::File` that `TempFile` does not have.
    let mut branded = TokioTempFile::new_in(dir.dir_path().as_path()).await?;
    branded.set_max_buf_size(64 * 1024);

    // Deletes the file, and then the directory tree, without a block of the
    // runtime. A plain drop does the same work on the current thread.
    branded.drop_async().await;
    dir.drop_async().await;

    Ok(())
}
