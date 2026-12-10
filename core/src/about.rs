// SPDX-License-Identifier: GPL-3.0-or-later
//! What the About box says; every face shows this text.

pub const NAME: &str = "Claude Usage Widget";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO_URL: &str = "https://github.com/cagaozer/claude-usage-widget-mini";
pub const RELEASES_URL: &str = "https://github.com/cagaozer/claude-usage-widget-mini/releases";
pub const LICENSE: &str = "GNU General Public License v3.0 or later";
pub const DISCLAIMER: &str = "Not affiliated with or endorsed by Anthropic.";

/// The About body: name and version, the project page, disclaimer and licence.
pub fn about_text() -> String {
    format!("{NAME} v{VERSION}\n{REPO_URL}\n\n{DISCLAIMER}\nLicensed under the {LICENSE}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_has_the_essentials() {
        let t = about_text();
        assert!(t.starts_with(&format!("Claude Usage Widget v{}", env!("CARGO_PKG_VERSION"))));
        assert!(t.contains(REPO_URL));
        assert!(t.contains("not affiliated") || t.contains("Not affiliated"));
        assert!(t.contains("GNU General Public License"));
        assert!(RELEASES_URL.starts_with(REPO_URL));
    }
}
