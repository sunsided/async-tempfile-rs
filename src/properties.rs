//! Property tests for the name validators.
//!
//! The validators decide which caller-supplied text can become part of a path
//! that the crate deletes later. Each property states that accepted text
//! always gives a direct child of the target directory.

use crate::{affixes_are_safe, name_is_safe};
use proptest::prelude::*;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Stand-in for the random core of a generated name.
const CORE: &str = "0a1f";

/// Returns the directory that the properties join names onto.
fn base() -> PathBuf {
    Path::new("base").join("dir")
}

/// Generates short strings that are dense in path syntax.
///
/// The alphabet contains both separators, the drive colon, the dot and a NUL,
/// so that traversal, absolute and drive-relative fragments occur often.
fn fragment() -> impl Strategy<Value = String> {
    let alphabet = vec!['a', 'C', '0', '.', '/', '\\', ':', ' ', '\0', 'é'];

    proptest::collection::vec(proptest::sample::select(alphabet), 0..6)
        .prop_map(|chars| chars.into_iter().collect())
}

/// Returns `true` if `base().join(name)` is a direct child of [`base`] and its
/// file name is exactly `name`.
fn stays_inside(name: &str) -> bool {
    let joined = base().join(name);

    joined.parent() == Some(base().as_path()) && joined.file_name() == Some(OsStr::new(name))
}

proptest! {
    /// An accepted name always gives a direct child of the target directory.
    #[test]
    fn accepted_name_stays_inside(name in fragment()) {
        prop_assume!(name_is_safe(&name));

        prop_assert!(stays_inside(&name), "accepted name escapes: {name:?}");
    }

    /// Accepted affixes always compose into a direct child of the target directory.
    #[test]
    fn accepted_affixes_stay_inside(prefix in fragment(), suffix in fragment()) {
        prop_assume!(affixes_are_safe(&prefix, &suffix));
        let name = format!("{prefix}{CORE}{suffix}");

        prop_assert!(stays_inside(&name), "accepted affixes escape: {name:?}");
    }

    /// A fragment with a path separator is never an accepted affix.
    #[test]
    fn separator_is_never_accepted(prefix in fragment(), suffix in fragment()) {
        let has_separator = prefix.chars().chain(suffix.chars()).any(std::path::is_separator);

        prop_assert!(!(has_separator && affixes_are_safe(&prefix, &suffix)));
    }
}
