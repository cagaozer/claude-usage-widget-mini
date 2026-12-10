// SPDX-License-Identifier: GPL-3.0-or-later
//! "Match system": does the appearance a view is drawn in prefer a dark look?

use objc2_app_kit::{NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua};
use objc2_foundation::NSArray;

/// The decision, kept apart from AppKit so it is testable: `best` is the name AppKit
/// picked from [Aqua, DarkAqua], `dark_name` is DarkAqua's name. Anything else is light.
pub fn decide(best: Option<&str>, dark_name: &str) -> bool {
    best == Some(dark_name)
}

/// Whether `appearance` (a view's or the app's effective appearance) is the dark one.
pub fn system_dark(appearance: &NSAppearance) -> bool {
    let (aqua, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    let names = NSArray::from_slice(&[aqua, dark]);
    let best = appearance.bestMatchFromAppearancesWithNames(&names).map(|n| n.to_string());
    decide(best.as_deref(), &dark.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_dark_aqua_match_is_dark() {
        assert!(decide(Some("NSAppearanceNameDarkAqua"), "NSAppearanceNameDarkAqua"));
        assert!(!decide(Some("NSAppearanceNameAqua"), "NSAppearanceNameDarkAqua"));
        assert!(!decide(None, "NSAppearanceNameDarkAqua"));
    }
}
