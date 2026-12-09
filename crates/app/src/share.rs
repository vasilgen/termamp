//! Links that take stations to your phone: `https://termamp.com/session#…`, which opens a
//! small player (the page is `web/session/index.html` in this repository).
//!
//! The part after `#` holds the app's theme, so the page wears the same colours, and the
//! stations' radio-browser IDs. Browsers never send that part to the server, so the
//! server only hands out the same page to everyone: nothing is stored anywhere, and
//! there's no server of ours to run. The page looks the stations up on radio-browser
//! itself.

/// Where the page is.
pub const SESSION_PAGE: &str = "https://termamp.com/session";
/// The theme termamp starts with, and the one the page wears when a link names none.
pub const DEFAULT_THEME: &str = "classic";

/// A link to the page with these stations, in this order, in `theme`'s colours (a
/// built-in theme's name, lowercase). After the `#`: the theme's name and a dot, left
/// out for [`DEFAULT_THEME`]; then each station's ID (a UUID, 16 bytes), one after the
/// other, written in base64url (22 characters a station). IDs that aren't UUIDs are left
/// out.
pub fn session_link<'a>(theme: &str, ids: impl IntoIterator<Item = &'a str>) -> String {
    let mut bytes = Vec::new();
    for id in ids {
        let hex: String = id.chars().filter(|&ch| ch != '-').collect();
        if hex.len() != 32 || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
            continue;
        }
        bytes.extend((0..32).step_by(2).map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap_or(0)));
    }
    let theme = if theme == DEFAULT_THEME { String::new() } else { format!("{theme}.") };
    format!("{SESSION_PAGE}#{theme}{}", base64url(&bytes))
}

/// Base64 with `-` and `_` instead of `+` and `/`, and no `=` at the end: safe in a link.
fn base64url(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        // Three bytes make four letters of six bits each; fewer bytes, fewer letters.
        let bits = chunk.iter().enumerate().fold(0u32, |bits, (i, &byte)| bits | u32::from(byte) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            text.push(char::from(LETTERS[(bits >> (18 - 6 * i) & 63) as usize]));
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_stations_in_the_link() {
        let vinyl = "d1a54d2e-623e-4970-ab11-35f7b56c5ec3";
        let christmas = "595687e1-9fa0-49d7-8cb7-d6ed63f6d8b3";
        // The same as Python's base64.urlsafe_b64encode, without the padding.
        assert_eq!(session_link("classic", [vinyl]), "https://termamp.com/session#0aVNLmI-SXCrETX3tWxeww");
        assert_eq!(session_link("phosphor", [vinyl]), "https://termamp.com/session#phosphor.0aVNLmI-SXCrETX3tWxeww");
        assert_eq!(session_link("amber", [vinyl]), "https://termamp.com/session#amber.0aVNLmI-SXCrETX3tWxeww");
        assert_eq!(
            session_link("classic", [vinyl, "not an id", christmas]),
            "https://termamp.com/session#0aVNLmI-SXCrETX3tWxew1lWh-GfoEnXjLfW7WP22LM",
            "in order, leaving out what isn't an ID"
        );
        assert_eq!(base64url(b"ab"), "YWI");
        assert_eq!(base64url(b"abcd"), "YWJjZA");
    }
}
