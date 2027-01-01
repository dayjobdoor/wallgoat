//! What the user reads is in Japanese when the system is, and in English otherwise. That includes
//! a problem that the log or the report repeats, and the first line of the report. The rest of
//! both, and the usage of the command line, stay in English.

use crate::platform;
use std::sync::LazyLock;

pub fn is_japanese() -> bool {
    static IS_JAPANESE: LazyLock<bool> = LazyLock::new(platform::prefers_japanese);
    *IS_JAPANESE
}

/// `format!` with the English and the Japanese text. Side by side, so nobody changes only one, and
/// the compiler checks the values in both.
macro_rules! text {
    ($english:literal, $japanese:literal $(, $value:expr)* $(,)?) => {
        if $crate::language::is_japanese() {
            format!($japanese $(, $value)*)
        } else {
            format!($english $(, $value)*)
        }
    };
}
pub(crate) use text;
