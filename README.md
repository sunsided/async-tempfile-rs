# async-tempfile

[![Crates.io](https://img.shields.io/crates/v/async-tempfile)](https://crates.io/crates/async-tempfile)
[![Crates.io](https://img.shields.io/crates/l/async-tempfile)](https://crates.io/crates/async-tempfile)
[![CI](https://github.com/sunsided/async-tempfile-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/sunsided/async-tempfile-rs/actions/workflows/ci.yml)
[![docs.rs](https://img.shields.io/docsrs/async-tempfile)](https://docs.rs/async-tempfile/)
[![codecov](https://codecov.io/gh/sunsided/async-tempfile-rs/graph/badge.svg?token=LSY85I6M8Y)](https://codecov.io/gh/sunsided/async-tempfile-rs)
[![MSRV](https://img.shields.io/crates/msrv/async-tempfile)](https://crates.io/crates/async-tempfile)
[![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-success.svg)](https://github.com/rust-secure-code/safety-dance/)

Temporary files and directories for async code. Each one is deleted automatically when
the last reference to it is dropped. The types work with tokio, with smol and with every
other executor.

| Type | What it is | Feature |
|---|---|---|
| `TempFile` | An open temporary file | `tokio` (default) or `async-fs` |
| `TempPath` | A temporary file without an open handle | none |
| `TempDir` | A temporary directory | none |

```rust
use async_tempfile::TempFile;

#[tokio::main]
async fn main() {
    let parent = TempFile::new().await.unwrap();

    // The cloned reference will not delete the file when dropped.
    {
        let nested = parent.open_rw().await.unwrap();
        assert_eq!(nested.file_path(), parent.file_path());
        assert!(nested.file_path().is_file());
    }

    // The file still exists; it will be deleted when `parent` is dropped.
    assert!(parent.file_path().is_file());
}
```

## Builder, keep and persist

```rust
use async_tempfile::TempFile;

#[tokio::main]
async fn main() {
    // Configure a name via prefix/suffix; the file is created with an
    // exclusive (`O_EXCL`), unpredictable, collision-resistant name.
    let file = TempFile::builder()
        .prefix("session_")
        .suffix(".log")
        .create()
        .await
        .unwrap();

    // Turn the temporary file into a permanent one, or move it elsewhere:
    // let path = file.keep();                       // disables auto-deletion
    // let path = file.persist("/data/out.log").await.unwrap(); // moves it

    // Drop it explicitly on an async runtime without blocking the executor.
    file.drop_async().await;

    // `drop_async` consumes `file`, so the following is an *alternative* to the
    // line above (not an addition): close synchronously and observe any error.
    //   file.close().unwrap();
}
```

## Async runtimes

`TempFile` is one type for every runtime. You do not select a backend in the code: the
type selects it when it opens the file.

| Enabled features | Where the call runs | Backend of the file |
|---|---|---|
| `tokio` (default) | inside a tokio runtime | `tokio::fs::File` |
| `async-fs` | every executor | file of the [`async-fs`](https://crates.io/crates/async-fs) crate |
| `tokio` and `async-fs` | inside a tokio runtime | `tokio::fs::File` |
| `tokio` and `async-fs` | every other executor | file of the `async-fs` crate |

With only the `tokio` feature, `TempFile` needs a tokio runtime.

The feature also selects the I/O traits. `tokio` adds the tokio traits (`tokio::io::AsyncRead`,
`AsyncWrite`, `AsyncSeek`). `async-fs` adds the `futures-io` traits. With the two features,
`TempFile` implements the two trait families, and each family works with each backend.

For smol and other `futures-io` executors:

```toml
async-tempfile = { version = "0.9", default-features = false, features = ["async-fs"] }
```

```rust,ignore
use async_tempfile::TempFile;
use futures_lite::io::AsyncWriteExt;

let mut file = TempFile::new().await?;
file.write_all(b"hello").await?;
file.flush().await?;

file.drop_async().await;
```

Flush the file after the last write. The backends write on a thread pool, and data that is
not flushed can be lost when the handle closes. `persist()` flushes for you.

### A fixed backend, with `Deref` to the file

`TempFile` has the methods `sync_all`, `sync_data`, `set_len`, `metadata` and `try_clone`.
For all other methods of the file, use a branded alias. It is the same type with a fixed
backend, and it has `Deref` to the file of that backend:

| Alias | Backend | `Deref` target |
|---|---|---|
| `TempFile` | selected when the file opens | none |
| `TokioTempFile` | always tokio | `tokio::fs::File` |
| `AsyncFsTempFile` | always `async-fs` | `async_fs::File` |

```rust
use async_tempfile::TokioTempFile;

#[tokio::main]
async fn main() {
    let mut file = TokioTempFile::new().await.unwrap();

    // A method of `tokio::fs::File`, through `Deref`.
    file.set_max_buf_size(64 * 1024);
}
```

Code that used `Deref` with version 0.8 needs one change:
`use async_tempfile::TokioTempFile as TempFile;`.

`into_tokio()` and `into_async_fs()` brand an existing `TempFile`, and `into_dynamic()`
removes the brand. Without a brand, `as_tokio_file()` and `as_async_fs_file()` return the
file of the backend, or `None` if the file uses the other backend.

### Runtimes with their own file type

`TempDir` and `TempPath` need no feature. `TempPath` is a temporary file without an open
handle: create the path with this crate, then open the file with the file type of your
runtime.

```toml
async-tempfile = { version = "0.9", default-features = false }
```

```rust
use async_tempfile::TempPath;

#[tokio::main]
async fn main() {
    let path = TempPath::new().await.unwrap();

    // Any file API can open the path. The file is deleted when `path` is dropped.
    std::fs::write(&path, b"hello").unwrap();
}
```

### Where the file system calls run

The async functions of `TempDir` and `TempPath` select the backend at the time of the call:

1. Inside a tokio runtime, and with the `tokio` feature, they use `tokio::fs`.
2. Otherwise, with the `async-fs` feature, they use the `async-fs` crate.
3. Otherwise they use `std::fs` on the calling thread.

The cleanup in `Drop` and in `close()` always uses `std::fs` and needs no runtime.

`Drop` of a `TempDir` deletes the full directory tree on the thread that drops it. For a
directory with many entries this blocks the executor. Call `drop_async().await` on such a
directory before it goes out of scope.

## Examples

The [`examples`](https://github.com/sunsided/async-tempfile-rs/tree/main/examples) directory
has one program for each runtime family:

```sh
cargo run --example tokio
cargo run --example async_fs --no-default-features --features async-fs
```

## Features

| Feature | Default | Effect |
|---|---|---|
| `tokio` | yes | Adds `TempFile` with the tokio I/O traits, and uses `tokio::fs` inside a tokio runtime. |
| `async-fs` | no | Adds `TempFile` with the `futures-io` traits for smol and other executors, and uses the `async-fs` crate outside a tokio runtime. |
| `uuid` | no | Uses UUIDv4 names from the [`uuid`](https://crates.io/crates/uuid) crate and adds the `new_with_uuid*` constructors. |

## MSRV

The minimum supported Rust version is 1.85. A minor release can raise it.

## License

Licensed under the [MIT license](https://github.com/sunsided/async-tempfile-rs/blob/main/LICENSE).

Unless you explicitly state otherwise, any contribution intentionally submitted for
inclusion in this work by you shall be licensed as above, without any additional terms or
conditions.

## Contributing

See [CONTRIBUTING.md](https://github.com/sunsided/async-tempfile-rs/blob/main/CONTRIBUTING.md).
