//! xljs: which Excel the host is, where the language changes what a formula gives. This file is
//! not GridCraft's.

use std::sync::atomic::{AtomicBool, Ordering};

static JAPANESE: AtomicBool = AtomicBool::new(false);

/// Makes the engine act as Japanese Excel (ja-JP) does from now on, in the whole process:
///
/// - Text read as a number reads dates and times as Japanese Excel does ([`crate::parse`]):
///   `2032年9月28日`, `令和14年9月28日`, `R14/9/28`, `32/9/28` (year first), `28/9` (day first when
///   the month can't be), `2032/9`, `Sep-28` (a day, not a year) and a trailing colon (`20:3:`).
///   Of the text en-US Excel reads, only `Sep-28`-like month-day text and all-number dates whose
///   first part can be a year (`3/4/26` is 2003-04-26) change.
/// - GROUPBY and PIVOTBY call their total lines 合計 and 総計 (Total and Grand Total).
pub fn set_japanese(on: bool) {
    JAPANESE.store(on, Ordering::Relaxed);
}

/// Whether [`set_japanese`] is on.
pub fn japanese() -> bool {
    JAPANESE.load(Ordering::Relaxed)
}
