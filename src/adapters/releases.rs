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

/// What to say for an answer that is not 200: no release yet (404), asked too often (403, 429), or anything else.
fn said_for(status: u16) -> String {
    match status {
        404 => msg!("version-no-release", url = RELEASES_PAGE),
        403 | 429 => msg!("version-github-wait"),
        _ => msg!("version-github-busy", code = status.to_string()),
    }
}

/// The agent: https only and no redirect, so the one address above is the only place it ever talks to.
fn agent() -> Agent {
    // ring, like the web link check (see adapters/web.rs)
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let tls = TlsConfig::builder().provider(TlsProvider::Rustls).unversioned_rustls_crypto_provider(Arc::new(provider)).build();
    let config = Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).https_only(true).max_redirects(0).http_status_as_error(false).user_agent("sonostune").tls_config(tls).build();
    Agent::new_with_config(config)
}

impl Releases for GithubReleases {
    fn latest(&self) -> R<Release> {
        crate::adapters::demo::refuse()?;
        crate::adapters::demo::refuse_off_computer("api.github.com")?;
        let mut answer = agent()
            .get(ADDRESS)
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(|e| Box::<dyn std::error::Error + Send + Sync>::from(if matches!(e, ureq::Error::Timeout(_)) { msg!("version-timeout") } else { msg!("version-offline") }))?;
        let status = answer.status().as_u16();
        if status != 200 {
            return Err(said_for(status).into());
        }
        let body = answer.body_mut().with_config().limit(MOST).read_to_vec().map_err(|_| Box::<dyn std::error::Error + Send + Sync>::from(msg!("version-github-odd", url = RELEASES_PAGE)))?;
        read(&body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_speaks_https_only_and_follows_no_redirect() {
        let agent = agent();
        assert!(agent.config().https_only());
        assert_eq!(agent.config().max_redirects(), 0);
        assert!(ADDRESS.starts_with("https://"));
        // a redirect is an answer that is not 200, and it is said so
        assert!(said_for(301).contains("301"));
    }

    #[test]
    fn the_tag_and_the_notes_are_all_that_is_kept() {
        let r = read(br#"{"tag_name":"v0.5.0","body":"New\n- x","html_url":"https://evil.example/","author":{"login":"x"},"assets":[]}"#).unwrap();
        assert_eq!(r, Release { tag: "v0.5.0".into(), notes: "New\n- x".into() });
    }

    #[test]
    fn each_kind_of_refusal_has_its_own_words() {
        assert!(said_for(404).contains("no release") && said_for(404).contains(RELEASES_PAGE));
        for s in [403, 429] {
            assert!(said_for(s).contains("wait a while"), "{}", said_for(s));
        }
        assert!(said_for(503).contains("503"));
        for s in [404, 403, 429, 503] {
            assert!(said_for(s).contains("try again") || said_for(s).contains("Try again") || said_for(s).contains("Open"), "{}", said_for(s));
        }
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
