//! "Is there a newer version?" (#211). It asks the releases page once, when the person asks, and says what it found.
//! Nothing is downloaded or installed: the person opens the page and does that themselves.

use super::ports::Releases;
use crate::domain::release::{compare, parse, tag_page, tidy_notes, Standing, RELEASES_PAGE};
use crate::i18n::msg;
use crate::R;

/// What the question found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The version we run.
    pub current: String,
    /// The newest published version, as "0.5.0" (no "v").
    pub latest: String,
    pub standing: Standing,
    /// The notes of the newest release, tidied for the screen. Empty when there are none.
    pub notes: String,
    /// Where to download it: the page of that release, built here from the version numbers.
    pub page: String,
}

/// Ask where the newest release is and compare it with `current`. An answer that can't be read as a version is an
/// error that says where to look instead.
pub fn check(releases: &dyn Releases, current: &str) -> R<Found> {
    let release = releases.latest()?;
    let (Some(latest), Some(standing)) = (parse(&release.tag), compare(current, &release.tag)) else {
        let tag = crate::domain::now::clean_text(&release.tag).chars().take(40).collect::<String>();
        return Err(msg!("version-unreadable", tag = tag, url = RELEASES_PAGE).into());
    };
    Ok(Found {
        current: current.to_string(),
        latest: format!("{}.{}.{}", latest[0], latest[1], latest[2]),
        standing,
        notes: tidy_notes(&release.notes),
        page: if standing == Standing::Newer { tag_page(latest) } else { RELEASES_PAGE.to_string() },
    })
}

impl Found {
    pub fn is_newer(&self) -> bool {
        self.standing == Standing::Newer
    }

    /// The one sentence that answers the question.
    pub fn headline(&self) -> String {
        match self.standing {
            Standing::Newer => msg!("version-newer", current = self.current.as_str(), latest = self.latest.as_str()),
            Standing::Same => msg!("version-same", current = self.current.as_str()),
            Standing::Ahead => msg!("version-ahead", current = self.current.as_str(), latest = self.latest.as_str()),
        }
    }

    /// The title above the notes, when there is news.
    pub fn notes_title(&self) -> String {
        msg!("version-notes-title", latest = self.latest.as_str())
    }

    /// Where to download, and that sonostune does not do it.
    pub fn download_text(&self) -> String {
        format!("{} {}", msg!("version-page", url = self.page.as_str()), msg!("version-do-it-yourself"))
    }

    /// All of it for the command line: the answer, and when a newer version is out, what is new and where to get it.
    pub fn text(&self) -> String {
        let mut out = self.headline();
        if self.is_newer() {
            if !self.notes.is_empty() {
                out.push_str(&format!("\n\n{}\n{}", self.notes_title(), self.notes));
            }
            out.push_str(&format!("\n\n{}", self.download_text()));
        }
        out
    }
}

/// What `sonostune version` says without asking anyone.
pub fn current_text(current: &str) -> String {
    format!("{}\n{}", msg!("version-line", version = current), msg!("version-check-hint", command = "sonostune version --check"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeReleases;

    #[test]
    fn a_newer_release_gives_the_news_and_its_own_page() {
        let r = FakeReleases::answering("v0.5.0", "### New\n\n- Something");
        let f = check(&r, "0.4.0").unwrap();
        assert_eq!((f.standing, f.latest.as_str(), f.page.as_str()), (Standing::Newer, "0.5.0", "https://github.com/nijkampr/sonostune/releases/tag/v0.5.0"));
        assert!(f.is_newer());
        let text = f.text();
        assert!(text.contains("0.5.0") && text.contains("0.4.0") && text.contains("- Something") && text.contains(&f.page), "{text}");
        assert!(text.contains("does not download or install"), "{text}");
        assert_eq!(r.asked(), 1);
    }

    #[test]
    fn the_newest_version_is_said_so_with_no_notes_and_no_download() {
        let f = check(&FakeReleases::answering("v0.4.0", "notes"), "0.4.0").unwrap();
        assert_eq!(f.standing, Standing::Same);
        assert!(!f.is_newer());
        assert_eq!(f.page, RELEASES_PAGE);
        assert_eq!(f.text(), f.headline());
        assert!(!f.text().contains("notes"));
    }

    #[test]
    fn a_test_build_ahead_of_the_release_is_not_told_to_update() {
        let f = check(&FakeReleases::answering("v0.4.0", ""), "0.5.0-dev").unwrap();
        assert_eq!(f.standing, Standing::Ahead);
        assert_eq!(f.text(), f.headline());
    }

    #[test]
    fn a_newer_release_without_notes_still_says_where_to_get_it() {
        let f = check(&FakeReleases::answering("v0.4.1", "  \n"), "0.4.0").unwrap();
        assert!(f.notes.is_empty());
        assert!(!f.text().contains(&f.notes_title()));
        assert!(f.text().contains(&f.page));
    }

    #[test]
    fn a_tag_that_is_not_a_version_is_an_error_that_says_where_to_look() {
        let e = check(&FakeReleases::answering("nightly\u{1b}[2J", ""), "0.4.0").unwrap_err().to_string();
        assert!(e.contains("nightly") && e.contains(RELEASES_PAGE) && !e.contains('\u{1b}'), "{e}");
    }

    #[test]
    fn a_failed_question_gives_its_error_untouched() {
        let e = check(&FakeReleases::failing("Could not reach GitHub. Try again."), "0.4.0").unwrap_err().to_string();
        assert_eq!(e, "Could not reach GitHub. Try again.");
    }

    #[test]
    fn asking_nothing_says_the_version_and_how_to_ask() {
        let t = current_text("0.4.0");
        assert!(t.contains("0.4.0") && t.contains("sonostune version --check"), "{t}");
    }
}
