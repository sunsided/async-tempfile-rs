//! The conversions between the backend markers of a [`TempFileOn`], and the
//! access to the file of a branded value.

use super::TempFileOn;
#[cfg(feature = "async-fs")]
use super::handle::Inner;
#[cfg(feature = "tokio")]
use super::handle::Inner as TokioInner;
use crate::backend::{Backend, Dynamic};
use std::marker::PhantomData;

impl<B: Backend> TempFileOn<B> {
    /// Changes the marker type to `T` if the file fits that backend.
    ///
    /// This is the only function that changes a marker. A branded value
    /// can therefore not hold the file of a different backend.
    fn try_rebrand<T: Backend>(self) -> Result<TempFileOn<T>, Self> {
        if !self.file.fits(T::CHOICE) {
            return Err(self);
        }

        Ok(TempFileOn {
            file: self.file,
            path: self.path,
            backend: PhantomData,
        })
    }

    /// Removes the backend from the type. The file keeps its backend.
    ///
    /// Use this to give a branded file to code that accepts a
    /// [`TempFile`](crate::TempFile).
    #[must_use]
    pub fn into_dynamic(self) -> TempFileOn<Dynamic> {
        match self.try_rebrand() {
            Ok(file) => file,
            Err(_) => unreachable!("each file fits the dynamic marker"),
        }
    }
}

impl TempFileOn<Dynamic> {
    /// Brands the value as a tokio file, which gives `Deref` to
    /// `tokio::fs::File`.
    ///
    /// # Errors
    ///
    /// Returns the unchanged value if the file uses the `async-fs` backend.
    #[cfg_attr(docsrs, doc(cfg(feature = "tokio")))]
    #[cfg(feature = "tokio")]
    pub fn into_tokio(self) -> Result<crate::TokioTempFile, Self> {
        self.try_rebrand()
    }

    /// Brands the value as an `async-fs` file, which gives `Deref` to the
    /// file of the `async-fs` crate.
    ///
    /// # Errors
    ///
    /// Returns the unchanged value if the file uses the tokio backend.
    #[cfg_attr(docsrs, doc(cfg(feature = "async-fs")))]
    #[cfg(feature = "async-fs")]
    pub fn into_async_fs(self) -> Result<crate::AsyncFsTempFile, Self> {
        self.try_rebrand()
    }
}

/// Implements the access to the file for a branded type.
///
/// A branded value always holds the file of its backend. Its constructors
/// open the file with the rule of the marker, and `try_rebrand`, the only
/// function that changes a marker, checks the file. The fallback arm of the
/// two functions below is thus not reachable.
macro_rules! file_access {
    ($feature:literal, $marker:ty, $file:ty, $variant:path) => {
        #[cfg(feature = $feature)]
        impl TempFileOn<$marker> {
            /// Returns the file of the backend.
            fn backend_file(&self) -> &$file {
                match &self.file.inner {
                    $variant(file) => file,
                    #[cfg(all(feature = "tokio", feature = "async-fs"))]
                    _ => unreachable!("a branded file always holds the file of its backend"),
                }
            }

            /// Returns the file of the backend as a mutable reference.
            fn backend_file_mut(&mut self) -> &mut $file {
                match &mut self.file.inner {
                    $variant(file) => file,
                    #[cfg(all(feature = "tokio", feature = "async-fs"))]
                    _ => unreachable!("a branded file always holds the file of its backend"),
                }
            }
        }

        /// Lets a branded temporary file serve where the file of its backend is expected.
        #[cfg(feature = $feature)]
        impl std::ops::Deref for TempFileOn<$marker> {
            type Target = $file;

            fn deref(&self) -> &Self::Target {
                self.backend_file()
            }
        }

        #[cfg(feature = $feature)]
        impl std::ops::DerefMut for TempFileOn<$marker> {
            fn deref_mut(&mut self) -> &mut Self::Target {
                self.backend_file_mut()
            }
        }

        #[cfg(feature = $feature)]
        impl AsRef<$file> for TempFileOn<$marker> {
            fn as_ref(&self) -> &$file {
                self.backend_file()
            }
        }

        #[cfg(feature = $feature)]
        impl std::borrow::Borrow<$file> for TempFileOn<$marker> {
            fn borrow(&self) -> &$file {
                self.backend_file()
            }
        }

        #[cfg(feature = $feature)]
        impl std::borrow::BorrowMut<$file> for TempFileOn<$marker> {
            fn borrow_mut(&mut self) -> &mut $file {
                self.backend_file_mut()
            }
        }
    };
}

file_access!(
    "tokio",
    crate::backend::Tokio,
    tokio::fs::File,
    TokioInner::Tokio
);
file_access!(
    "async-fs",
    crate::backend::AsyncFs,
    async_fs::File,
    Inner::AsyncFs
);
