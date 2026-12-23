//! Code presentation for docs-by-example applications.

use dioxus_code::{CodeTheme, Theme};

/// Theme for every on-page code snippet. Defined once so all snippets match and
/// the palette is trivial to swap. `system()` supplies the initial media-query
/// preference; the demo shell overrides its CSS variables for an explicit theme
/// choice. Pair with the compile-time `code!` macro, so the highlighted snippet
/// shown is exactly the code that runs.
pub fn snippet_theme() -> CodeTheme {
    CodeTheme::system(Theme::GITHUB_LIGHT, Theme::GITHUB_DARK)
}
