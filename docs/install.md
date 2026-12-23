# Install and build

## Checking your download

**Why the downloads are safe to run.** Every file on a release page is built by GitHub from the released code, not on someone's computer. GitHub signs a proof of that for each file, and the release lists a fingerprint for each one. The two checks below let you confirm that what you downloaded is that file, whole and untouched. The Mac app is only signed ad hoc, which is why the first start asks you to confirm it.

From 0.2.0 on, every release has a `SHA256SUMS.txt` next to the files. It lists a fingerprint for each download, so you can check that yours arrived whole. Each file also comes with a signed proof that GitHub built it from the released code. This check needs the [GitHub command line](https://cli.github.com) (`gh`), installed and signed in (run `gh auth login` once). Use your own file's name in this command:

`gh attestation verify sonostune-linux-x86_64.tar.gz --repo nijkampr/sonostune`

To check the fingerprint yourself, run this in the folder with the download, and compare the result with that file's line in `SHA256SUMS.txt`. The two must be the same.

- **Mac and Linux:** `shasum -a 256 sonostune-linux-x86_64.tar.gz`
- **Windows** (PowerShell): `Get-FileHash sonostune-windows.zip`

What changed in each version is in [CHANGELOG.md](../CHANGELOG.md), and the release page shows the same notes for that version.

## Is there a newer version?

In the window, open the **More** tab and press **Check for a new version** under **New version**. On the command line, run `sonostune version --check`. Either one asks GitHub once, at that moment, and says whether a newer version is out. If there is one, you see what is new in it and the address of its download page, and the window has a button that opens the page. sonostune never asks by itself: not at start, not in the background. It also never downloads or installs anything. You download the file from the page and put it where the old one was. `sonostune version` alone only says which version you have.

If the computer is offline, or GitHub does not answer, the message says so and what to try. With `SONOSTUNE_NO_NETWORK=1`, and in the demo, the question is refused at once.

## Linux: an entry in your app menu

The download has `sonostune.desktop` and `sonostune.png` next to the program. To get sonostune in your app menu with its icon, run this in the unpacked folder:

`mkdir -p ~/.local/share/applications && sed "s|^Exec=.*|Exec=\"$PWD/sonostune\"|; s|^Icon=.*|Icon=$PWD/sonostune.png|" sonostune.desktop > ~/.local/share/applications/sonostune.desktop`

The path is in quotes so a folder name with a space in it works. Run it again if you move the folder.

## Building it yourself

If you'd rather build it, or your computer isn't covered above, you need a terminal and about ten minutes for the first build.

1. Install Rust from [rustup.rs](https://rustup.rs). It explains each step as it goes. On Windows it also asks for the Visual Studio C++ build tools; say yes. Close and reopen the terminal afterwards.
2. On this page, choose **Code > Download ZIP**, unzip it, and open a terminal in the unzipped folder.
3. Run this and wait until it finishes. Lots of scrolling text is normal.

```bash
cargo install --path .
```

That puts the `sonostune` command on your computer. Type `sonostune` and press Enter to open the window.

**On Linux** a few more system packages are needed first (these are the ones for building; the list for just running it is under [Install](../README.md#install)). On Debian and Ubuntu:

```bash
sudo apt install libasound2-dev pkg-config libxkbcommon-dev libgtk-3-dev
```
