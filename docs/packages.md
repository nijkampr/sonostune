# Homebrew and winget

**Status (24 December 2026): prepared, not published.** The templates and the script that fills them are in this repository and are tested. The Homebrew tap and the winget entry need repositories outside this one, so nothing is published and the README does not promise `brew install` or `winget install` yet. This page says what to do when that changes. It is for the person who owns the repository.

## What is in the repository

- `packaging/homebrew/Formula/sonostune.rb.in`: a formula for the command line, on a Mac (both kinds) and on Linux x86_64. It downloads the files of the release as they are and checks their sums.
- `packaging/homebrew/Casks/sonostune.rb.in`: a cask that puts `sonostune.app` in Applications.
- `packaging/winget/*.yaml.in`: the three winget files (version, English texts, installer) in schema 1.28.0. The installer is `sonostune-windows.zip`, with `sonostune.exe` as a portable program and the command `sonostune`.
- `scripts/packages.sh <version> <SHA256SUMS.txt> <out-dir>` fills them for one released version, with the real file names and the sums from that release's `SHA256SUMS.txt`. It reaches no network and publishes nothing. It refuses, and writes nothing, when the version is not `X.Y.Z`, when one of the three files has no sum (or two different ones, or a sum that is not 64 hex digits), or when the output folder is not empty.
- `scripts/check-packages.rb <out-dir> <SHA256SUMS.txt>` checks the result without Homebrew or winget: the Ruby compiles, every download has its sum, the YAML has the required keys of the schema, the folder matches the identifier and the version, and all files are for one version.
- `scripts/test-packages.sh` tests both. CI runs it in the `packages` job, which takes a few seconds and needs no build.

The release workflow does not publish anywhere. Nothing here changes how a release is made.

## The open question from the issue: an unsigned Mac app in Homebrew

The issue asked whether Homebrew accepts a Mac app that Apple has not signed as a cask. Read on 24 December 2026:

- **The rule is for the official cask repository.** The [Cask Cookbook](https://docs.brew.sh/Cask-Cookbook) says "Official macOS casks must also meet the Gatekeeper requirement", and the [Acceptable Casks](https://docs.brew.sh/Acceptable-Casks) page says apps Gatekeeper can assess "must pass Homebrew's Gatekeeper checks". The Homebrew 5.0.0 notes (12 November 2025) say casks without code signing are deprecated and that "all Homebrew/homebrew-cask casks that fail Gatekeeper checks" are disabled in September 2026. So sonostune cannot go into the official `homebrew-cask`. Nothing on those pages stops a cask in a tap of our own.
- **Homebrew does not get around Gatekeeper.** The [Security and Supply Chain](https://docs.brew.sh/Homebrew-Security-and-Supply-Chain) page says Homebrew "applies macOS quarantine attributes to Cask downloads" so that Gatekeeper does its checks. The 5.0.0 notes say `--no-quarantine` and `--quarantine` are deprecated, and the current [manpage](https://docs.brew.sh/Manpage) lists neither. So a cask in our tap installs the app, and the first start gives the same warning as the zip. The person still has to click **Open Anyway**. The cask says so in its `caveats`. We do not add a step that strips the quarantine mark: Homebrew's direction is that it must not be done for a person.
- **The formula has no such problem.** The security page talks about quarantine for casks only. A formula downloads and installs a file for the command line, and the Mac app inside the zip is only unpacked with `ditto` and linked to from `bin`. The first run of a command in the terminal needs no click in System Settings. This is what the pages imply. We could not try it, because nothing was installed on this Mac.
- **Our tap is not trusted by default.** The same page says "Non-official taps require explicit trust by default", and the [tap page](https://docs.brew.sh/How-to-Create-and-Maintain-a-Tap) says `brew install user/repository/formula` adds the tap and trusts that one formula. `brew trust --cask` exists too. The README text, when it comes, should show the long form `brew install nijkampr/sonostune/sonostune`.

**So:** a formula for the command line is the clean path. The cask works but does not remove the warning, and it can only live in our own tap.

## Linux arm64

The release has `sonostune-linux-x86_64.tar.gz` only. In the formula the Linux block has `depends_on arch: :x86_64`, so Homebrew on an arm64 Linux machine stops with "requires an x86_64 architecture" before it downloads anything. A Mac of either kind gets the one universal file. Adding arm64 Linux means a new build job in the release workflow and a second `on_arm` block in the template. The window needs `libasound2`, `libgtk-3-0` and `libxkbcommon0` on Linux; the formula says so in its `caveats`.

## winget

- Schema 1.28.0 is the newest at the time of writing ([manifest page](https://learn.microsoft.com/en-us/windows/package-manager/package/manifest), updated 18 December 2026). It needs three files at least: version, default locale and installer.
- A zip with a program inside needs `InstallerType: zip`, `NestedInstallerType: portable` and `NestedInstallerFiles` ([installer schema 1.28.0](https://github.com/microsoft/winget-pkgs/blob/master/doc/manifest/schema/1.28.0/installer.md)). `PortableCommandAlias` puts the command on the PATH. Zip needs winget 1.5 or newer.
- The pull request to `microsoft/winget-pkgs` goes through validation ([submit page](https://learn.microsoft.com/en-us/windows/package-manager/package/repository), updated 14 July 2026): the manifest must follow the schema, the URL must be HTTPS and come directly from the publisher's release location, the hash must match, the installer is scanned by several virus scanners and run unattended, then a person reviews it. Nothing there asks for a signed program. A scanner can still flag an unsigned `.exe` by mistake; the page says how to report that to Microsoft.
- Windows SmartScreen can still warn on first start, as it does for the zip.
- The identifier is `ItsRene.Sonostune` and the publisher name is `ItsRene`, after itsrene.nl (the Android app has `nl.itsrene.tune`). Both sit in `packaging/winget/`. Change them before the first submission or not at all: after it, a new name is a new package.
- The files are checked here against Microsoft's JSON schemas once, by hand. CI only runs the structural check, because a JSON schema validator would have to be installed.

## What the owner does once

Nothing below has been done. Each item creates something outside this repository.

1. **The tap.** Create a public repository `nijkampr/homebrew-sonostune` (the name must start with `homebrew-`). It has a `Formula` folder and, if the cask is wanted, a `Casks` folder.
2. **A way for a release to write to the tap**, only if releases should update it by themselves (see below). Otherwise nothing: the owner copies two files per release.
3. **winget.** Fork `microsoft/winget-pkgs`. The first submission is a pull request from the fork with the three files in `manifests/i/ItsRene/Sonostune/<version>/`. Test it first with `winget validate <folder>` and `Tools\SandboxTest.ps1` from the winget-pkgs repository, on Windows.
4. **A way for a release to submit to winget**, again only if wanted. `wingetcreate update ItsRene.Sonostune --version X.Y.Z --urls <url of the zip> --submit --token <token>` makes the pull request ([wingetcreate update](https://github.com/microsoft/winget-create/blob/main/doc/update.md)).

## What each release then needs

By hand, five minutes, with nothing stored anywhere:

1. After the release workflow is done: `gh release download vX.Y.Z --repo nijkampr/sonostune --pattern SHA256SUMS.txt`.
2. `scripts/packages.sh X.Y.Z SHA256SUMS.txt out`, then `scripts/check-packages.rb out SHA256SUMS.txt`.
3. Copy `out/Formula` and `out/Casks` into the tap, commit and push.
4. Copy `out/manifests` into the winget-pkgs fork, run `winget validate`, open the pull request.
5. By hand on each system, as the issue says: `brew install`, `sonostune --version`, `winget install`, `sonostune --version`, and the first start of the cask.

To automate later, a step after `publish` in `release.yml` would run the script and push to the tap, and `wingetcreate` would submit to winget. That step needs the tokens below, so it is a decision for the owner and not part of this change.

## The tokens, and what each one risks

| Token | Rights it needs | What someone with it can do |
| --- | --- | --- |
| **Tap** | Either a fine-grained token with **Contents: read and write** on the tap repository only, or a deploy key with write access on that one repository. Set an expiry. | Change the formula. A formula is Ruby that runs on the machine of everyone who installs or updates, so this is code on their computers. The tap has no review step, so a stolen token is the worse of the two. A deploy key cannot touch any other repository. |
| **winget** | A **classic** token with `public_repo`. Fine-grained tokens are not supported by wingetcreate ([token doc](https://github.com/microsoft/winget-create/blob/main/doc/token.md)). `delete_repo` is optional and should stay off. | Write to every public repository of the account that owns the token, which includes `nijkampr/sonostune`. A winget pull request is also reviewed by Microsoft, so a bad manifest is caught more often. |

The safest way for the winget token is a second GitHub account that owns only the fork of `winget-pkgs` and has no rights on `sonostune`. Then the token cannot reach this repository. Keep both tokens as secrets of an environment that needs the owner's approval for each run, and never in a step that runs for a pull request.

## Sources

All read on 24 December 2026:

- Homebrew: [Cask Cookbook](https://docs.brew.sh/Cask-Cookbook), [Acceptable Casks](https://docs.brew.sh/Acceptable-Casks), [Security and Supply Chain](https://docs.brew.sh/Homebrew-Security-and-Supply-Chain), [How to create and maintain a tap](https://docs.brew.sh/How-to-Create-and-Maintain-a-Tap), [Manpage](https://docs.brew.sh/Manpage), [Homebrew 5.0.0](https://brew.sh/2025/11/12/homebrew-5.0.0/).
- winget: [Create your package manifest](https://learn.microsoft.com/en-us/windows/package-manager/package/manifest), [Submit your manifest](https://learn.microsoft.com/en-us/windows/package-manager/package/repository), [installer schema 1.28.0](https://github.com/microsoft/winget-pkgs/blob/master/doc/manifest/schema/1.28.0/installer.md), [wingetcreate](https://github.com/microsoft/winget-create).

## Not tested here

Nothing was installed. The formula and cask were checked for Ruby syntax and for their sums only; `brew audit`, `brew install` and `winget install` have not been run. Things to look at on the first real run: that `using: :nounzip` leaves the download in the build folder under its own name, that `depends_on arch: :x86_64` inside `on_linux` is accepted, that `ditto` and the link from `bin` start, and that `brew install --cask` accepts an ad-hoc signed app from a third-party tap.
