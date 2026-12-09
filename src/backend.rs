//! The marker types that select the file backend of a [`TempFileOn`](crate::TempFileOn).
//!
//! | Marker | Type alias | Backend of the file |
//! |---|---|---|
//! | [`Dynamic`] | [`TempFile`](crate::TempFile) | Selected when the file opens |
//! | `Tokio` | `TokioTempFile` | Always `tokio::fs::File` |
//! | `AsyncFs` | `AsyncFsTempFile` | Always the file of the `async-fs` crate |

/// The sealed part of [`Backend`]. Code outside this crate cannot implement it.
pub(crate) mod sealed {
    /// The rule that selects the backend when a file opens.
    #[derive(Clone, Copy)]
    pub enum Choice {
        /// A tokio file inside a tokio runtime with the `tokio` feature, and an
        /// `async-fs` file in all other cases.
        Dynamic,

        /// Always a tokio file.
        #[cfg(feature = "tokio")]
        Tokio,

        /// Always an `async-fs` file.
        #[cfg(feature = "async-fs")]
        AsyncFs,
    }

    /// Gives the rule of a marker type.
    pub trait Sealed {
        /// The rule of this marker type.
        const CHOICE: Choice;
    }
}

/// A marker type that selects the file backend. This trait is sealed: the
/// types in this module are its only implementations.
pub trait Backend: sealed::Sealed {}

/// Selects the backend when the file opens: a `tokio::fs::File` inside a tokio
/// runtime with the `tokio` feature, and a file of the `async-fs` crate in all
/// other cases. With only the `tokio` feature the file needs a tokio runtime.
#[derive(Debug, Clone, Copy)]
pub struct Dynamic;

impl sealed::Sealed for Dynamic {
    const CHOICE: sealed::Choice = sealed::Choice::Dynamic;
}

impl Backend for Dynamic {}

/// Always uses a `tokio::fs::File`. The file needs a tokio runtime.
#[cfg_attr(docsrs, doc(cfg(feature = "tokio")))]
#[cfg(feature = "tokio")]
#[derive(Debug, Clone, Copy)]
pub struct Tokio;

#[cfg(feature = "tokio")]
impl sealed::Sealed for Tokio {
    const CHOICE: sealed::Choice = sealed::Choice::Tokio;
}

#[cfg(feature = "tokio")]
impl Backend for Tokio {}

/// Always uses a file of the `async-fs` crate. The file works with every
/// executor, also inside a tokio runtime.
#[cfg_attr(docsrs, doc(cfg(feature = "async-fs")))]
#[cfg(feature = "async-fs")]
#[derive(Debug, Clone, Copy)]
pub struct AsyncFs;

#[cfg(feature = "async-fs")]
impl sealed::Sealed for AsyncFs {
    const CHOICE: sealed::Choice = sealed::Choice::AsyncFs;
}

#[cfg(feature = "async-fs")]
impl Backend for AsyncFs {}
