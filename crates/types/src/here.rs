//! The words for the computer Dive runs on. Texts are written once, for Windows, and a Mac gets them with its own words and keys.
use std::borrow::Cow;

pub const MAC: bool = cfg!(target_os = "macos");
/// As in "Kept on this PC".
pub const PC: &str = if MAC { "Mac" } else { "PC" };
/// Who guards, asks and forbids.
pub const SYSTEM: &str = if MAC { "macOS" } else { "Windows" };
/// Keys between the crates have the numbers of Windows, on a Mac as well: right option is right alt, the left command key 0x5B. These two it has besides.
pub const RIGHT_COMMAND: u16 = 0x5C;
pub const FN: u16 = 0xE8;

/// A text of Dive's own, never one of the user's: what they said, wrote or see stays as it is.
pub fn here(text: &str) -> Cow<'_, str> { if MAC { mac(text).into() } else { text.into() } }

/// The same text for a Mac.
pub fn mac(text: &str) -> String {
    const WORDS: [(&str, &str); 25] = [
        (r"\bWindows PCs?\b", "Mac"),
        (r"\bPCs\b", "Macs"),
        (r"\bPC\b", "Mac"),
        (r"\bFile Explorer\b|\bExplorer\b|\bthe file manager\b", "the Finder"),
        (r"\bWindows (?:Settings|settings)\b|\bthe Settings app\b", "System Settings"),
        (r"\bWindows Credential Manager\b", "Keychain"),
        (r"\bthe Start menu\b", "Spotlight"),
        (r"\bthe taskbar\b", "the Dock"),
        (r"\bTask Manager\b", "Activity Monitor"),
        (r"\bNotepad\b", "TextEdit"),
        (r"\b[Rr]ecycle [Bb]in\b", "Trash"),
        (r"\bWindows PowerShell\b|\bPowerShell\b", "zsh"),
        (r"\bWindows' own\b", "the Mac's own"),
        (r"\bWindows\b", "macOS"),
        // keys: what a Mac calls them, and where it has another one for the same. It has none for those with the Windows key: cmd+down is the end of a text and minimises nothing
        (r"(?i)\bctrl\+(tab|shift\+tab)\b", "control+$1"),
        (r"(?i)\bctrl\+end\b", "cmd+down"),
        (r"(?i)\bctrl\+home\b", "cmd+up"),
        (r"(?i)\bctrl\+(shift\+)?(left|right|backspace|delete)\b", "option+$1$2"),
        (r"(?i)\bctrl\+y\b", "cmd+shift+z"),
        (r"(?i)\balt\+left\b", "cmd+["),
        (r"(?i)\balt\+right\b", "cmd+]"),
        (r"(?i)\balt\+f4\b", "cmd+q"),
        (r"\bctrl\b", "cmd"),
        (r"\bCtrl\b", "Cmd"),
        (r"\balt\+", "option+"),
    ];
    static ALL: std::sync::LazyLock<Vec<(crate::Re, &str)>> = std::sync::LazyLock::new(|| WORDS.iter().map(|(p, to)| (crate::Re::new(p).expect("pattern"), *to)).collect());
    ALL.iter().fold(text.to_string(), |t, (p, to)| if p.is_match(&t).unwrap_or(false) { p.replace_all(&t, *to).into_owned() } else { t })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_mac_gets_its_own_words() {
        for (text, there) in [
            ("You operate a Windows PC for its owner.", "You operate a Mac for its owner."),
            ("Windows blocks the microphone", "macOS blocks the microphone"),
            ("Kept on this PC as numbers", "Kept on this Mac as numbers"),
            (r#"{"a":"key","k":"ctrl+l"} or "hold":"ctrl", then ctrl+shift+left"#, r#"{"a":"key","k":"cmd+l"} or "hold":"cmd", then option+shift+left"#),
            ("press ctrl+end, then enter. ctrl+tab goes on", "press cmd+down, then enter. control+tab goes on"),
            ("the windows that are open", "the windows that are open"),
            ("which uses the recycle bin", "which uses the Trash"),
            ("win+down", "win+down"),
        ] { assert_eq!(mac(text), there) }
    }
}
