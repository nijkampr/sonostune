//! With `SONOSTUNE_NO_NETWORK=1` (and in the demo) no picture is fetched: not from the speaker and not from the internet.
//! Its own file, so the variable is set before anything runs and no other test sees it.

use std::net::{SocketAddr, TcpListener};
use std::time::Duration;

use sonostune::adapters::art::{fetch_first, WebPicture};
use sonostune::domain::now::ArtAddress;

struct MustNotBeAsked;
impl WebPicture for MustNotBeAsked {
    fn get(&self, _: &str, _: Duration, _: u64) -> sonostune::R<Vec<u8>> {
        panic!("the internet was asked");
    }
}

#[test]
fn no_picture_is_fetched_when_the_network_is_off() {
    std::env::set_var("SONOSTUNE_NO_NETWORK", "1");
    let speaker = TcpListener::bind("127.0.0.1:0").unwrap();
    speaker.set_nonblocking(true).unwrap();
    let at: SocketAddr = speaker.local_addr().unwrap();
    let addresses = [ArtAddress::Speaker(format!("http://{at}/getaa?s=1")), ArtAddress::Web("https://i.scdn.co/image/abc".into())];
    let said = fetch_first(&addresses, Some(at), &MustNotBeAsked, Duration::from_secs(5), 2 * 1024 * 1024).unwrap_err().to_string();
    assert!(said.contains("SONOSTUNE_NO_NETWORK"), "{said}");
    assert!(speaker.accept().is_err(), "nobody knocked on the speaker");
    // the real getter refuses too, on its own
    let said = sonostune::adapters::art::SpotifyServer.get("https://i.scdn.co/image/abc", Duration::from_secs(5), 1000).unwrap_err().to_string();
    assert!(said.contains("SONOSTUNE_NO_NETWORK"), "{said}");
}
