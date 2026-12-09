# Install and build

## Checking your download

**Why the downloads are safe to run.** Every file on a release page is built by GitHub from the released code, not on someone's computer. GitHub signs a proof of that for each file, and the release lists a fingerprint for each one. The two checks below let you confirm that what you downloaded is that file, whole and untouched. The Mac app is only signed ad hoc, which is why the first start asks you to confirm it.

From 0.2.0 on, every release has a `SHA256SUMS.txt` next to the files. It lists a fingerprint for each download, so you can check that yours arrived whole. Each file also comes with a signed proof that GitHub built it from the released code. This check needs the [GitHub command line](https://cli.github.com) (`gh`), installed and signed in (run `gh auth login` once). Use your own file's name in this command:

`gh attestation verify sonostune-linux-x86_64.tar.gz --repo nijkampr/sonostune`

To check the fingerprint yourself, run this in the folder with the download, and compare the result with that file's line in `SHA256SUMS.txt`. The two must be the same.

- **Mac and Linux:** `shasum -a 256 sonostune-linux-x86_64.tar.gz`
- **Windows** (PowerShell): `Get-FileHash sonostune-windows.zip`

What changed in each version is in [CHANGELOG.md](../CHANGELOG.md), and the release page shows the same notes for that version.

## Building it yourself

If you'd rather build it, or your computer isn't covered above, you need a terminal and about ten minutes for the first build.

1. Install Rust from [rustup.rs](https://rustup.rs). It explains each step as it goes. On Windows it also asks for the Visual Studio C++ build tools; say yes. Close and reopen the terminal afterwards.
2. On this page, choose **Code > Download ZIP**, unzip it, and open a terminal in the unzipped folder.
3. Run this and wait until it finishes. Lots of scrolling text is normal.

```bash
cargo install --path .
```

That puts the `sonostune` command on your computer. Type `sonostune` and press Enter to open the window.

**On Linux** a few more system packages are needed first (these are the ones for building; the list for just running it is under [Getting it](../README.md#install)). On Debian and Ubuntu:

```bash
sudo apt install libasound2-dev pkg-config libxkbcommon-dev libgtk-3-dev
```
