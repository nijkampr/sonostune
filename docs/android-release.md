# The signed Android release (for the owner)

This page is for the person who owns the repository. It says what to do by hand so that a release tag also makes a signed Android APK. Everything in the repository is ready. What is missing is the key, which only you make and keep, and a few settings on GitHub that only you can change. Issue #42 has the plan.

**Until you do this, nothing changes.** `android/signing-certificate.txt` says `not set yet`, so a release has no APK and says so in the log of its first job. The README says nothing about an APK until there is one.

Placeholders are in angle brackets: `<folder>`, `<password>`. Pick your own, and never write the real ones in the repository, an issue or a chat.

## Step by step

### 1. Make the key (on your own computer, never on a runner)

You need `keytool`, which comes with Java. If `keytool -help` says there is no Java, install a JDK first (on a Mac: `brew install --cask temurin`). Pick a `<folder>` outside this repository.

```bash
keytool -genkeypair -keystore <folder>/sonostune-release.p12 -storetype PKCS12 \
  -alias sonostune -keyalg RSA -keysize 4096 -validity 10000 \
  -dname "CN=sonostune release"
```

`keytool` asks for a password: use a long one from your password manager. The alias must be `sonostune`, because the workflow signs with that name. 10,000 days is about 27 years: the certificate has to outlive every release you sign with it.

The `-dname` is shown to anyone who looks at the certificate of the APK, so leave your name and address out unless you want them there.

### 2. Back it up before anything else

The key file and its password are one thing: without the password the file is useless.

- Put `sonostune-release.p12` and its password in your password manager, as an attachment or a secure note.
- Put a second copy of the file somewhere else (an encrypted disk, or a USB stick in a drawer), so that one dead computer does not lose it.
- Test the backup: copy the file back out and run `keytool -list -keystore <copy>` with the password.

Never put the file or the password in the repository, in an issue, in a chat, or on a command line that your shell keeps in its history.

### 3. Get the fingerprint

```bash
keytool -list -v -keystore <folder>/sonostune-release.p12 -alias sonostune | grep 'SHA256:'
```

`keytool` asks for the password. The line `SHA256: AB:CD:...` is the fingerprint. It is public by design.

### 4. Settle the Google side, then register the package

Read [the section on Google](#googles-rules-for-apps-outside-the-play-store) first. Before you pay for anything, settle what a full account shows publicly about a private person: the pages I read do not say, and the issue asks for this check. If it is not clear after looking at the console and the help center, ask Google before paying.

Then register `nl.itsrene.tune` with the fingerprint from step 3, before the first release. A package id that someone else registers first, or a key you cannot prove you hold, is hard to fix later.

### 5. Make the GitHub environment and lock it

**Whoever can push a `v*` tag decides which workflow file runs**, because a run for a tag uses the workflow file of the tagged commit. The release job checks that the tag is on `main`, but that check is part of the same file, so a tag on a commit with a changed file would skip it and could sign anything. So the tag, not only the environment, has to be locked. Do all four parts below.

1. **Tag ruleset.** **Settings, Rules, Rulesets, New ruleset, New tag ruleset.** Target the pattern `v*`. Turn on **Restrict creations**, **Restrict updates** and **Restrict deletions**. Put only yourself on the bypass list. This is required, not an extra: without it anyone with write access can start a signing run.
2. **The environment.** **Settings, Environments, New environment**, named `android-release`. Under **Deployment branches and tags** choose **Selected branches and tags** and add a **tag** rule `v*`. Remove any branch rule. A branch or a pull request can then never use the environment.
3. **A required reviewer.** On the same environment turn on **Required reviewers** and add yourself. Every signing run then waits until you press approve, and you see which tag and commit it is for before the key is released. Leave **Prevent self-review** off: you start the run and you approve it, so with it on nobody could. This is a second lock for the case where someone does get a tag in. Turn off **Allow administrators to bypass configured protection rules** too. (The names are from GitHub's pages as I know them; if they look different, the aim is: only `v*` tags, a person approves, no bypass.)
4. **The secrets**, on the environment and not on the repository:
   - `ANDROID_KEYSTORE_PASSWORD`: the password.
   - `ANDROID_KEYSTORE_BASE64`: the file as one line of text. On a Mac: `base64 < <folder>/sonostune-release.p12 | tr -d '\n' | pbcopy`, paste it into the secret, then clear the clipboard.

GitHub makes an environment by itself the first time a workflow names it. That is why the signing job is skipped while the certificate file says `not set yet`: nothing names `android-release` until you are ready.

### 6. Rehearse the build

Before the first tag, run the release workflow by hand: **Actions, release, Run workflow**, tick **Build and check the unsigned Android APK**. It builds the APK, aligns it and checks id, version, not debuggable and 16 KB pages, even though the certificate file still says `not set yet`. It never signs and never publishes, also not on a tag. A failure shows up here and not on release day.

### 7. Put in the fingerprint

Open a pull request that replaces `not set yet` in `android/signing-certificate.txt` with the fingerprint from step 3 (colons are fine). Check the file with `python3 -I scripts/android-release.py certificate`. Merge it only when steps 1 to 5 are done: from the merge on, a release wants an APK and fails without the secrets.

### 8. Make the first release

The usual steps in [releasing.md](releasing.md), with the tag on the merge commit. Watch the log:

- The `check` job says an APK is built and which certificate it must carry.
- `android` builds. `android-sign` waits for your approval, then signs and checks. `publish` lists `sonostune-android.apk` in `SHA256SUMS.txt`.

Afterwards, on your own computer, with the Android SDK build tools:

```bash
gh release download vX.Y.Z --repo nijkampr/sonostune --pattern 'sonostune-android.apk' --dir <folder>
gh attestation verify <folder>/sonostune-android.apk --repo nijkampr/sonostune
apksigner verify --print-certs <folder>/sonostune-android.apk
```

The certificate must be the fingerprint from step 3. I use `apksigner` and not `keytool -printcert -jarfile`: that reads the old (v1) signature files in the APK, and an APK for Android 8 and newer may be signed without them, so I could not confirm it works here. Install the file on a phone with `adb install`.

For the issue's "done" test, release a second version and `adb install -r` it over the first: the phone must keep the app and its rooms. The emulator job runs the same update with a throwaway key on every push to main.

Only then change the README to point at the APK. Until then it must not promise one.

## The emergency exit

If something is wrong with the key, the secrets, the environment or a tag you did not make:

1. Open a pull request that sets `android/signing-certificate.txt` back to `not set yet`, and merge it. From then on a release builds no APK and signs nothing.
2. Delete the tag (the ruleset lets you, through the bypass list) and, if a release was made from it, delete that release too.
3. Fix the cause. If the key leaked, also delete the secrets from the environment and make a new key from step 1.
4. Tag again on the merge commit.

## If the key is lost

Facts:

- Android only updates an app when the new APK has the same certificate. Without the key nobody can ship an update: people have to uninstall (and lose their rooms and rules) and install a different build.
- Google says of the key: "If you lose your signing key you won't be able to register your packages" ([FAQ](https://developer.android.com/developer-verification/guides/faq), read 24 Dec 2026).
- A key can be changed with the old one (Android's key rotation). That needs the old key, so it does not help after a loss.

What we would do (a plan, not tested): make a new key, a new package id and a new Google registration, and say plainly in the release notes that people have to move. That is why the backup in step 2 comes first.

## What was built

- **A release build in `android/app`.** The id is `nl.itsrene.tune`. Debug builds keep `.debug`. `versionName` is the version in `Cargo.toml`. `versionCode` is `major * 1,000,000 + minor * 1,000 + patch` (0.5.1 gives 5001), so every version is higher than the one before and installs over it. `scripts/android-release.py` does that sum and a test checks that it only goes up. A release build needs a plain `X.Y.Z` version; a debug build with another version (such as `0.6.0-rc.1`) or on a computer without `python3` takes a fixed low one instead of failing.
- **Code shrinking.** `android/app/proguard-rules.pro` keeps what the Rust library and the system look up by name: the `Bridge` class (Rust calls its methods and finds its native methods by name) and GameActivity (the screen reader bridge reads its `mSurfaceView` field). A test fails if Rust starts calling a method that `Bridge` does not have, or finds another class of ours by name.
- **Not debuggable, no backup.** The manifest has `allowBackup="false"` and the data extraction rules exclude everything, because the settings folder belongs to the phone's own network.
- **Two phone types in the APK.** It holds `arm64-v8a` (nearly every phone) and `x86_64` (emulators and some Chromebooks). A 32 bit phone cannot install it.
- **A signing step in `.github/workflows/release.yml`.** One job builds the unsigned APK with no secret in reach. A second job, in the environment `android-release`, signs it with `apksigner`. No third-party action is used.
- **Checks on the APK** (`scripts/android-release.py check`): the id, the version and its code against `Cargo.toml`, not debuggable, every 64 bit library aligned to 16 KB pages (in the file and in the zip), one signer, and that signer is the certificate in `android/signing-certificate.txt`. A check of a signed APK without a certificate to compare with is refused.
- **Tests.** `scripts/android-release-test.py` runs in CI and tests those checks with fake `aapt2` and `apksigner` programs, and tests the release workflow's key controls and the condition of the publish job in every situation (nothing set, set and good, APK build failed, signing failed, another build failed, cancelled, run by hand). The `release-apk` job in `android-e2e.yml` builds two versions, signs them with one throwaway key made in the job, installs one over the other on an emulator, checks that another key and an older version are refused, and starts the shrunk build.

## What happens in a release

1. The `check` job reads `android/signing-certificate.txt`.
   - `not set yet`: it writes "No Android APK in this release" to the log, and the release is built and published as before.
   - A fingerprint: an APK is wanted. A line that is neither fails the release at once, so a typo cannot drop the APK without anyone seeing it.
2. The Mac, Windows and Linux builds and the unsigned APK are built in parallel. The APK build has no secret.
3. On a pushed tag only, the `android-sign` job runs in the environment `android-release`, after your approval. It writes the key to a file in the runner's temp folder, signs, deletes the key (also when signing fails), checks the signed APK against the fingerprint, and uploads only the APK.
4. The `publish` job runs only when every build succeeded and, when an APK is wanted, the signed APK is there. It checks the APK once more, makes `SHA256SUMS.txt` and the attestation over every file including `sonostune-android.apk`, and only then creates the release.

**Why nothing is half published.** The release is created in `publish` and nowhere earlier. If the APK build or the signing fails, `publish` does not run, and there is no release at all. Fix the cause and use **Re-run failed jobs** (for a missing secret, or a flaky download). If the code has to change, follow the emergency exit: delete the tag, merge the fix, tag the new merge commit.

**What the key sees.** The key lives in `android-sign` for the length of one step. It is read from an environment variable and never put in a command line, so it is not in a log (GitHub masks secrets as well). The job has no cache and uploads one named file, so the key is in no cache and no artifact.

**What signing trusts.** The signing job signs whatever the build job made. It checks the result (id, version, not debuggable, 16 KB pages, and afterwards the certificate), but it cannot know whether the code in the APK is what you meant. The protection is who may push a tag and which workflow file runs (step 5), and your approval of each run. Look at the commit the run is for before you approve.

## Google's rules for apps outside the Play store

Read on 24 Dec 2026 on Google's own pages. These rules changed during 2026, so read them again before you pay or register. Fact is what the page says. Guess is mine, and marked.

**Facts**

- Google calls this Android developer verification. Protections start on 30 September 2026 for people installing from participating stores in Brazil, Indonesia, Singapore and Thailand, on certified devices with Android 8 (API 26) or newer. Google says the rest of the world follows "in 2027" ([overview](https://developer.android.com/developer-verification)).
- A direct download is not covered yet. The FAQ says: "If you distribute your app through other stores, or if users sideload your app directly, these new verification requirements won't apply to your app yet", and it still recommends finishing before the global start in 2027 ([FAQ](https://developer.android.com/developer-verification/guides/faq), entry updated 15 July 2026).
- For apps outside Google Play you use the Android Developer Console. You verify who you are, then register the package id with the SHA-256 fingerprint of the signing key on the Packages page. For a package id that is already in use you must also sign an APK and upload it, with a snippet Google gives you in the APK's assets folder ([guide](https://developer.android.com/developer-verification/guides/android-developer-console)).
- Two account types ([full distribution](https://developer.android.com/developer-verification/guides/full-distribution), [limited distribution](https://developer.android.com/developer-verification/guides/limited-distribution), [FAQ](https://developer.android.com/developer-verification/guides/faq)):
  - **Full distribution:** a fee of $25. An individual submits a government photo ID and proof of address, and a private email address and phone number checked with a one-time code. No limit on apps or installs.
  - **Limited distribution:** free, no government ID. It needs a Google account with 2-step verification and a Google payments profile, where you give your legal name and address. The contact email is not shown publicly. It can register apps and share them with up to 50 devices that the users explicitly authorise. It is meant for students and hobbyists.
  - Moving between them: the FAQ (entry of 8 June 2026) says: "We would support migrating limited distribution accounts to full accounts but not the other way around."
- Apps that are not registered can still be installed by a user who turns on the "advanced flow" (developer mode, a check that nobody is coaching them, a restart, a one-day wait, then confirming with the screen lock), or with `adb`. An unregistered app can only be updated while that flow is on ([FAQ](https://developer.android.com/developer-verification/guides/faq)).
- Open source apps distributed from a repository can register through a separate guide ([open source registry](https://developer.android.com/developer-verification/guides/open-source-app-registration)).
- A package id that several developers use goes to the key with most installs. Under 50 installs on every key, it is first come, first served ([guide](https://developer.android.com/developer-verification/guides/android-developer-console)). That is why `nl.itsrene.tune` should be registered before the first public APK.

**What I could not find**

- What a full account shows publicly about a private person (name, address). The pages I read say the information is used to verify identity and is handled under Google's privacy policy, and that only the limited account's contact email is not shown. They do not list what users see.

**Guesses**

- A free download on GitHub for anyone probably does not fit a limited account, which is meant for up to 50 devices. If you want it public, the full account is probably the one, or the open source route.
- GitHub is not named as a participating store today. Whether a download from GitHub counts in 2027 is not stated.
- Registering before the first release should avoid the ownership proof step, because the package has no installs yet. The pages describe that step for names already in use.

Because of the 2027 start, the safe order is: key, registration, then the first APK.
