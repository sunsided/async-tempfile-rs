# async-tempfile

[![Crates.io](https://img.shields.io/crates/v/async-tempfile)](https://crates.io/crates/async-tempfile)
[![Crates.io](https://img.shields.io/crates/l/async-tempfile)](https://crates.io/crates/async-tempfile)
[![CI](https://github.com/sunsided/async-tempfile-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/sunsided/async-tempfile-rs/actions/workflows/ci.yml)
[![docs.rs](https://img.shields.io/docsrs/async-tempfile)](https://docs.rs/async-tempfile/)
[![codecov](https://codecov.io/gh/sunsided/async-tempfile-rs/graph/badge.svg?token=LSY85I6M8Y)](https://codecov.io/gh/sunsided/async-tempfile-rs)
[![MSRV](https://img.shields.io/crates/msrv/async-tempfile)](https://crates.io/crates/async-tempfile)
[![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-success.svg)](https://github.com/rust-secure-code/safety-dance/)

Temporary files and directories for async code. Each one is deleted automatically when
the last reference to it is dropped.

| Type | What it is | Executor | Feature |
|---|---|---|---|
| `TempFile` | An open file that wraps `tokio::fs::File` | tokio | `tokio` (default) |
| `async_fs::TempFile` | An open file that implements the `futures-io` traits | smol and every other | `async-fs` |
| `TempPath` | A temporary file without an open handle | every | none |
| `TempDir` | A temporary directory | every | none |

The two file types are different types with the same name in different modules. The
examples below use the tokio type.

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

### tokio

`TempFile` at the crate root is the tokio type. It needs the `tokio` feature, which is on by
default. It does not work on a different executor.

### smol and other `futures-io` executors

The `async-fs` feature adds a second type, `async_fs::TempFile`. It is built on the
[`async-fs`](https://crates.io/crates/async-fs) crate and implements the `futures-io`
traits, so it works with smol and with every other executor. It does not change the tokio
type, and both features can be on at the same time.

```toml
async-tempfile = { version = "0.9", default-features = false, features = ["async-fs"] }
```

```rust,ignore
use async_tempfile::async_fs::TempFile;
use futures_lite::io::AsyncWriteExt;

let mut file = TempFile::new().await?;
file.write_all(b"hello").await?;
file.flush().await?; // async-fs can lose data that is not flushed

file.drop_async().await;
```

### Every other runtime

`TempDir` and `TempPath` work with every executor and need no feature. `TempPath` is a
temporary file without an open handle: create the path with this crate, then open the file
with the file type of your runtime.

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

## Features

| Feature | Default | Effect |
|---|---|---|
| `tokio` | yes | Adds the tokio `TempFile`, and uses `tokio::fs` inside a tokio runtime. |
| `async-fs` | no | Adds `async_fs::TempFile` for executors based on `futures-io`, such as smol. |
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
