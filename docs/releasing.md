# Releasing

How a release is made. `AGENTS.md` keeps the changelog rule; read this when you cut a release or change the release workflow. `docs/developers.md` has the short description of what the workflow checks.

## What the tag does

Pushing a tag `vX.Y.Z` (matching `version` in `Cargo.toml`) makes `.github/workflows/release.yml` build a universal Mac app, a Windows zip and a Linux tarball and publish the release. The notes are the `## X.Y.Z` section of `CHANGELOG.md`; the workflow fails if the tag and `Cargo.toml` disagree or the section is empty. The Mac app is ad-hoc signed only; the README tells users how to open it.

## The Android APK

A release also makes a signed Android APK once `android/signing-certificate.txt` holds a certificate fingerprint. While it says `not set yet`, the release is the three downloads as before and the log says there is no APK. The key, the GitHub environment and the order of the jobs are in [android-release.md](android-release.md).

## Steps

To release:

1. Everything for the release is merged, and main is green, including the macOS run.
2. Open a release PR with the version bump in `Cargo.toml` and `Cargo.lock`, a new `CHANGELOG.md` section written for people who use sonostune (not a commit list), and `docs/roadmap.md` brought up to date. CI fails if the changelog has no section for the version. `scripts/changelog-section.sh <version>` prints that section; CI, the release check and the release notes all use it.
3. Get the review and green CI.
4. Merge the PR.
5. Tag `vX.Y.Z` on that merge commit and push the tag.
6. Watch the release workflow until it finishes.
7. Check the release has the Mac zip, the Windows zip, the Linux tarball and `SHA256SUMS.txt`, that the notes are the changelog section, and that `gh attestation verify <file> --repo nijkampr/sonostune` passes.
8. Post on the issues that shipped, and close them with a resolution comment.
