//! Comparing the version of this program with the newest published one (#211), and tidying the release notes
//! for the screen. Pure: nothing here asks anyone anything.

use super::now::clean_text;

/// The page a person downloads from. Fixed: no address from the network is ever opened or shown.
pub const RELEASES_PAGE: &str = "https://github.com/nijkampr/sonostune/releases/latest";

/// How the version we run compares with the newest published one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// A newer version is out.
    Newer,
    /// This is the newest.
    Same,
    /// This one is newer than the newest published (a test build).
    Ahead,
}

impl Standing {
    /// The word for scripts (`--json`): fixed, English.
    pub fn word(self) -> &'static str {
        match self {
            Standing::Newer => "newer",
            Standing::Same => "same",
            Standing::Ahead => "ahead",
        }
    }
}

/// "1.2.3", "v1.2.3" or "1.2" as numbers. A name after the numbers ("1.2.3-rc1", "1.2.3+build") is left off.
/// None for anything else, so a strange answer is never guessed at.
pub fn parse(text: &str) -> Option<[u64; 3]> {
    let text = text.trim();
    let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
    let core = text.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let mut out = [0u64; 3];
    for (i, slot) in out.iter_mut().enumerate() {
        match parts.next() {
            Some(p) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && p.len() <= 9 => *slot = p.parse().ok()?,
            None if i > 0 => {}
            _ => return None,
        }
    }
    parts.next().is_none().then_some(out)
}

/// The version we run against the newest published one. None when either can't be read.
/// A pre-release has a name after a hyphen ("0.4.0-rc1"). It sorts before the release of the same numbers.
fn is_pre(text: &str) -> bool {
    text.trim().split('+').next().is_some_and(|t| t.contains('-'))
}

pub fn compare(current: &str, latest: &str) -> Option<Standing> {
    let (pre_now, pre_latest) = (is_pre(current), is_pre(latest));
    let (current, latest) = (parse(current)?, parse(latest)?);
    Some(match latest.cmp(&current).then_with(|| pre_now.cmp(&pre_latest)) {
        std::cmp::Ordering::Greater => Standing::Newer,
        std::cmp::Ordering::Equal => Standing::Same,
        std::cmp::Ordering::Less => Standing::Ahead,
    })
}

/// The tag in the form we publish it ("v0.5.0"), made from the numbers, so nothing else from the answer is used.
pub fn tag_page(version: [u64; 3]) -> String {
    format!("https://github.com/nijkampr/sonostune/releases/tag/v{}.{}.{}", version[0], version[1], version[2])
}

const MOST_LINES: usize = 40;
const MOST_CHARS: usize = 3000;

/// The release notes for the screen: each line cleaned like any text from the network (no control or look-alike
/// characters), runs of empty lines made one, and cut at a size that fits a window. A cut ends with "...".
pub fn tidy_notes(body: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in body.lines() {
        let line = clean_text(line);
        if line.is_empty() && out.last().is_none_or(|l| l.is_empty()) {
            continue;
        }
        out.push(line);
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    let cut = out.len() > MOST_LINES || out.iter().map(|l| l.chars().count() + 1).sum::<usize>() > MOST_CHARS;
    let (mut text, mut in_line) = (String::new(), false);
    for line in out.iter().take(MOST_LINES) {
        if text.chars().count() + line.chars().count() + 1 > MOST_CHARS {
            // a first line that is too long on its own is cut in the line, not dropped
            if text.is_empty() {
                text = line.chars().take(MOST_CHARS).collect();
                in_line = true;
            }
            break;
        }
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(line);
    }
    if cut {
        text.push_str(if in_line { "..." } else { "\n..." });
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read_with_or_without_the_v() {
        assert_eq!(parse("0.4.0"), Some([0, 4, 0]));
        assert_eq!(parse("v0.4.0"), Some([0, 4, 0]));
        assert_eq!(parse(" V1.12.3 "), Some([1, 12, 3]));
        assert_eq!(parse("1.2"), Some([1, 2, 0]));
        assert_eq!(parse("2"), Some([2, 0, 0]));
        assert_eq!(parse("1.2.3-rc1"), Some([1, 2, 3]));
        assert_eq!(parse("1.2.3+build5"), Some([1, 2, 3]));
    }

    #[test]
    fn what_is_not_a_version_is_not_guessed_at() {
        for bad in ["", "v", "latest", "1.2.3.4", "1..3", "a.b.c", "1.2.x", "-1.2.3", "1.-2.3", "99999999999.0.0", "<script>", "1.2.3 beta"] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn numbers_are_compared_as_numbers_not_as_text() {
        assert_eq!(compare("0.4.0", "0.10.0"), Some(Standing::Newer));
        assert_eq!(compare("0.9.0", "0.10.0"), Some(Standing::Newer));
        assert_eq!(compare("1.0.0", "0.99.99"), Some(Standing::Ahead));
        assert_eq!(compare("0.4.0", "v0.4.0"), Some(Standing::Same));
        assert_eq!(compare("0.4", "0.4.0"), Some(Standing::Same));
        assert_eq!(compare("0.4.1", "0.4.2"), Some(Standing::Newer));
        // a pre-release sorts before its release
        assert_eq!(compare("0.4.0-rc1", "0.4.0"), Some(Standing::Newer));
        assert_eq!(compare("0.4.0", "0.4.0-rc1"), Some(Standing::Ahead));
        assert_eq!(compare("0.4.0-rc1", "0.4.0-rc2"), Some(Standing::Same));
        assert_eq!(compare("0.4.0-rc1", "0.3.9"), Some(Standing::Ahead));
        assert_eq!(compare("0.4.0+build5", "0.4.0"), Some(Standing::Same));
    }

    #[test]
    fn a_version_that_cannot_be_read_gives_no_answer() {
        assert_eq!(compare("0.4.0", "nightly"), None);
        assert_eq!(compare("dev", "0.4.0"), None);
    }

    #[test]
    fn the_page_of_a_tag_is_built_from_the_numbers() {
        assert_eq!(tag_page([0, 5, 1]), "https://github.com/nijkampr/sonostune/releases/tag/v0.5.1");
    }

    #[test]
    fn notes_lose_control_characters_and_extra_blank_lines() {
        let body = "\n\n### New\r\n\n\n\n- **One** thing\u{1b}[31m\n\u{202e}- two\n\n\n";
        assert_eq!(tidy_notes(body), "### New\n\n- **One** thing[31m\n- two");
        assert_eq!(tidy_notes(""), "");
        assert_eq!(tidy_notes("  \n \n"), "");
    }

    #[test]
    fn long_notes_are_cut_with_dots() {
        let many = (1..=100).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
        let t = tidy_notes(&many);
        assert!(t.ends_with("line 40\n..."), "{t}");
        let wide = "x".repeat(2000);
        let t = tidy_notes(&format!("{wide}\n{wide}"));
        assert!(t.ends_with("\n..."), "cut");
        assert!(t.chars().count() <= MOST_CHARS + 4);
        assert_eq!(tidy_notes("short"), "short");
        let huge = "y".repeat(5000);
        let t = tidy_notes(&format!("{huge}\nnext"));
        assert_eq!(t, format!("{}...", "y".repeat(MOST_CHARS)));
        assert_eq!(tidy_notes(&huge), format!("{}...", "y".repeat(MOST_CHARS)));
    }
}
