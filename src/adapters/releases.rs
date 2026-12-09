//! Asking GitHub for the newest release (#211). One GET, only when a person asks: never at start, never in the
//! background. It reads two fields of the answer (the tag and the notes) and keeps nothing else.

use std::sync::Arc;
use std::time::Duration;

use ureq::tls::{TlsConfig, TlsProvider};
use ureq::Agent;

use crate::app::ports::{Release, Releases};
use crate::domain::release::RELEASES_PAGE;
use crate::i18n::msg;
use crate::R;

const ADDRESS: &str = "https://api.github.com/repos/nijkampr/sonostune/releases/latest";
/// The answer is a page of text; more than this is not one.
const MOST: u64 = 1_000_000;

pub struct GithubReleases;

/// The tag and the notes out of GitHub's answer. Anything else in it is ignored.
fn read(body: &[u8]) -> R<Release> {
    let odd = || -> Box<dyn std::error::Error + Send + Sync> { msg!("version-github-odd", url = RELEASES_PAGE).into() };
    let v: serde_json::Value = serde_json::from_slice(body).map_err(|_| odd())?;
    let tag = v.get("tag_name").and_then(|t| t.as_str()).filter(|t| !t.is_empty()).ok_or_else(odd)?;
    let notes = v.get("body").and_then(|b| b.as_str()).unwrap_or("");
    Ok(Release { tag: tag.to_string(), notes: notes.to_string() })
}

impl Releases for GithubReleases {
    fn latest(&self) -> R<Release> {
        crate::adapters::demo::refuse()?;
        // ring, like the web link check (see adapters/web.rs)
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let tls = TlsConfig::builder().provider(TlsProvider::Rustls).unversioned_rustls_crypto_provider(Arc::new(provider)).build();
        let config = Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).http_status_as_error(false).user_agent("sonostune").tls_config(tls).build();
        let mut answer = Agent::new_with_config(config)
            .get(ADDRESS)
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(|_| Box::<dyn std::error::Error + Send + Sync>::from(msg!("version-offline")))?;
        let status = answer.status().as_u16();
        if status != 200 {
            return Err(msg!("version-github-busy", code = status.to_string()).into());
        }
        let body = answer.body_mut().with_config().limit(MOST).read_to_vec().map_err(|_| Box::<dyn std::error::Error + Send + Sync>::from(msg!("version-github-odd", url = RELEASES_PAGE)))?;
        read(&body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tag_and_the_notes_are_all_that_is_kept() {
        let r = read(br#"{"tag_name":"v0.5.0","body":"New\n- x","html_url":"https://evil.example/","author":{"login":"x"},"assets":[]}"#).unwrap();
        assert_eq!(r, Release { tag: "v0.5.0".into(), notes: "New\n- x".into() });
    }

    #[test]
    fn a_release_without_notes_is_still_a_release() {
        assert_eq!(read(br#"{"tag_name":"v1.0.0","body":null}"#).unwrap().notes, "");
        assert_eq!(read(br#"{"tag_name":"v1.0.0"}"#).unwrap().notes, "");
    }

    #[test]
    fn an_answer_that_is_not_a_release_says_what_to_do() {
        for bad in [&b""[..], b"not json", b"{}", br#"{"tag_name":""}"#, br#"{"tag_name":5}"#, br#"{"message":"Not Found"}"#, b"[]"] {
            let e = read(bad).unwrap_err().to_string();
            assert!(e.contains("try again") || e.contains("Try again"), "{e}");
            assert!(e.contains(RELEASES_PAGE), "{e}");
        }
    }
}
