# The signed Android release (for the owner)

This page is for the person who owns the repository. It says what to do by hand so that a release tag also makes a signed Android APK. Everything in the repository is ready. What is missing is the key, which only you make and keep, and a few settings on GitHub that only you can change. Issue #42 has the plan.

**Until you do this, nothing changes.** `android/signing-certificate.txt` says `not set yet`, so a release has no APK and says so in the log of its first job. The README says nothing about an APK until there is one.

Placeholders below are in angle brackets: `<folder>`, `<password>`. Pick your own and never write the real ones in the repository, an issue or a chat.

## What was built

- **A release build in `android/app`.** The id is `nl.itsrene.tune`. Debug builds keep `.debug`. `versionName` is the version in `Cargo.toml`. `versionCode` is `major * 1,000,000 + minor * 1,000 + patch` (0.5.1 gives 5001), so every version is higher than the one before and installs over it. `scripts/android-release.py` does that sum, and a test checks that it only ever goes up.
- **Code shrinking.** `android/app/proguard-rules.pro` keeps what the Rust library and the system look up by name: the `Bridge` class (Rust calls its methods and registers its native methods by name) and GameActivity (the screen reader bridge reads its `mSurfaceView` field). A test fails if Rust starts calling a method that `Bridge` does not have, or finds another class of ours by name.
- **Not debuggable, no backup.** The manifest has `allowBackup="false"` and the data extraction rules exclude everything, because the settings folder belongs to the phone's own network.
- **A signing step in `.github/workflows/release.yml`.** One job builds the APK with no secret in reach. A second job, in the GitHub environment `android-release`, signs it with `apksigner`. No third-party action is used.
- **Checks on the APK** (`scripts/android-release.py check`): the id, the version and code against `Cargo.toml`, not debuggable, every 64 bit library aligned to 16 KB pages (in the file and in the zip), one signer, and that signer is the certificate in `android/signing-certificate.txt`.
- **A test on an emulator** (the `release-apk` job in `android-e2e.yml`): two builds with rising versions, signed with one throwaway key made in the job, install over each other. A build with another key and an older build are refused. The shrunk release build starts, stays up and does not crash.

## What happens in a release

1. The `check` job reads `android/signing-certificate.txt`.
   - `not set yet`: it writes "No Android APK in this release" to the log, and the release is built and published as before.
   - A fingerprint: an APK is wanted. A line that is neither fails the release at once, so a typo cannot drop the APK without anyone seeing it.
2. The Mac, Windows and Linux builds and the unsigned APK are built in parallel. The APK build has no secret.
3. On a tag only, the `android-sign` job runs in the environment `android-release`. It writes the key to a file in the runner's temp folder, signs, deletes the key (also when signing fails), checks the signed APK against the fingerprint, and uploads only the APK.
4. The `publish` job runs only when every build succeeded and, when an APK is wanted, the signed APK is there. It checks the APK once more, makes `SHA256SUMS.txt` and the attestation over every file including `sonostune-android.apk`, and only then creates the release.

**Why nothing is half published.** The release is created in `publish` and nowhere earlier. If the APK build or the signing fails, `android-sign` and `publish` do not run, and there is no release at all. Fix the cause and use **Re-run failed jobs** (for a missing secret, a flaky download). If the code has to change, delete the tag, merge the fix and tag the new merge commit.

**What the key sees.** It lives in `android-sign` for the length of one step. It is read from an environment variable and never put in a command line, so it is not in a log (GitHub also masks secrets). The job has no cache and uploads one named file, so the key is in no cache and no artifact. A run by hand (no tag) builds the unsigned APK to prove the build, then stops before signing.

**One thing to know.** GitHub creates an environment on its own the first time a workflow names it. That is why the APK jobs are skipped while the fingerprint says `not set yet`: nothing refers to `android-release` until you are ready, and you make and lock the environment first (below).

## Step by step

### 1. Make the key (on your own computer, never on a runner)

You need a Java install for `keytool`.

```bash
keytool -genkeypair -keystore <folder>/sonostune-release.p12 -storetype PKCS12 \
  -alias sonostune -keyalg RSA -keysize 4096 -validity 10000 \
  -dname "CN=sonostune release"
```

`keytool` asks for a password: use a long one from your password manager. The alias must be `sonostune`; the workflow signs with that name. 10,000 days is about 27 years. Android needs the certificate to outlive every release you sign with it.

The `-dname` is shown to people who look at the certificate of the APK, so do not put your name or address in it unless you want that.

### 2. Back it up before anything else

The key and its password are one thing: without the password the file is useless.

- Put `sonostune-release.p12` and its password in your password manager, as an attachment or a secure note.
- Put a second copy of the file somewhere else (an encrypted disk or a USB stick in a drawer). The copy has to survive the computer dying.
- Check the backup: copy the file back out and run `keytool -list -keystore <copy>` with the password.

Never put the file or the password in the repository, in an issue, in a chat, or on a command line that your shell keeps in its history.

### 3. Get the fingerprint

```bash
keytool -list -v -keystore <folder>/sonostune-release.p12 -alias sonostune | grep SHA256
```

The line `SHA256: AB:CD:...` is the fingerprint. It is public by design.

### 4. Register the package with Google (see the section on Google below)

Do this before the first release, with this fingerprint. A package id that someone else registers first, or a key you cannot prove you hold, is hard to fix later.

### 5. Make the GitHub environment and lock it

In the repository, **Settings, Environments, New environment**, name `android-release`. Before it holds any secret:

1. **Deployment branches and tags**: choose **Selected branches and tags**, then add a **tag** rule with the pattern `v*`. Remove any branch rule. A branch or a pull request can then never use the environment, and so never reach the key.
2. Turn off **Allow administrators to bypass configured protection rules**, so the rule holds for you as well. (The names of these settings are from the GitHub documentation as it was; if the page looks different, the aim is: only `v*` tags, no bypass.)
3. Add the secrets of the environment, not the repository:
   - `ANDROID_KEYSTORE_PASSWORD`: the password.
   - `ANDROID_KEYSTORE_BASE64`: the file as one line of text. On a Mac: `base64 < <folder>/sonostune-release.p12 | tr -d '\n' | pbcopy`, then paste it into the secret and clear the clipboard.

Then also protect who can create `v*` tags: **Settings, Rules, New tag ruleset**, target `v*`, restrict creation to you. The release job already refuses a tag that is not on `main`, but a tag ruleset keeps anyone else from starting a release run at all.

### 6. Put in the fingerprint

Open a pull request that replaces `not set yet` in `android/signing-certificate.txt` with the fingerprint from step 3 (colons are fine). Check it with `python3 -I scripts/android-release.py certificate`. Merge it only when steps 1 to 5 are done: from the merge on, a release wants an APK and fails without the secrets.

### 7. Make the first release

The usual steps in [releasing.md](releasing.md), with the tag on the merge commit. In the log:

- The `check` job says an APK is built and which certificate it must carry.
- `android` builds, `android-sign` signs and checks, `publish` lists `sonostune-android.apk` in `SHA256SUMS.txt`.

Afterwards, on your own computer, with the Android SDK build tools:

```bash
gh release download vX.Y.Z --repo nijkampr/sonostune --pattern 'sonostune-android.apk' --dir <folder>
gh attestation verify <folder>/sonostune-android.apk --repo nijkampr/sonostune
apksigner verify --print-certs <folder>/sonostune-android.apk
```

The certificate must be the fingerprint of step 3. Install it on a phone with `adb install`. For the issue's "done" test, release a second version and `adb install -r` it over the first: the phone must keep the app and its rooms. The emulator job runs the same update with a throwaway key on every push to main.

Only then change the README to point at the APK. Until then it must not promise one.

## If the key is lost

Facts:

- Android only updates an app when the new APK has the same certificate. Without the key nobody can ship an update: people have to uninstall (and lose their rooms and rules) and install a different build.
- Google says of the key: "If you lose your signing key you won't be able to register your packages" ([FAQ](https://developer.android.com/developer-verification/guides/faq), read 24 Dec 2026).
- A key can be changed with the old one (Android's key rotation). That needs the old key, so it does not help after a loss.

What we would do (a plan, not tested): make a new key, a new package id and a new Google registration, and say plainly in the release notes that people need to move. That is why the backup in step 2 comes first.

If the key is **leaked** rather than lost, treat it the same way: remove the secrets from the environment, set `android/signing-certificate.txt` back to `not set yet`, and start again with a new key.

## Google's rules for apps outside the Play store

Read on 24 Dec 2026 on Google's own pages. These rules changed during 2026, so read them again before you pay or register. Fact is what the page says. Guess is mine, and marked.

**Facts**

- Google calls this Android developer verification. Protections start on 30 September 2026 for people installing from participating stores in Brazil, Indonesia, Singapore and Thailand, on certified devices with Android 8 (API 26) or newer. Google says the rest of the world follows "in 2027" ([overview](https://developer.android.com/developer-verification)).
- A direct download is not covered yet. The FAQ says: "If you distribute your app through other stores, or if users sideload your app directly, these new verification requirements won't apply to your app yet", and it still recommends finishing before the global start in 2027 ([FAQ](https://developer.android.com/developer-verification/guides/faq), entry updated 15 July 2026).
- For apps outside Google Play you use the Android Developer Console. You verify who you are, then register the package id with the SHA-256 fingerprint of the signing key on the Packages page. For a package id that is already in use you must also sign an APK and upload it, with a snippet Google gives you in the APK's assets folder ([guide](https://developer.android.com/developer-verification/guides/android-developer-console)).
- Two account types ([full distribution](https://developer.android.com/developer-verification/guides/full-distribution), [limited distribution](https://developer.android.com/developer-verification/guides/limited-distribution), [FAQ](https://developer.android.com/developer-verification/guides/faq)):
  - **Full distribution:** a fee of $25. An individual submits a government photo ID and proof of address, and a private email address and phone number checked with a one-time code. No limit on apps or installs.
  - **Limited distribution:** free, no government ID. It needs a Google account with 2-step verification and a Google payments profile, where you give your legal name and address. The contact email is not shown publicly. It can register apps and share them with up to 50 devices that the users explicitly authorise. It is meant for students and hobbyists, and an account can move to full later but not back.
- Apps that are not registered can still be installed by a user who turns on the "advanced flow" (developer mode, a check that nobody is coaching them, a restart, a one-day wait, then confirming with the screen lock), or with `adb`. An unregistered app can only be updated while that flow is on ([FAQ](https://developer.android.com/developer-verification/guides/faq)).
- Open source apps distributed from a repository can register through a separate guide ([open source registry](https://developer.android.com/developer-verification/guides/open-source-app-registration)).
- A package id that several developers use goes to the key with most installs. Under 50 installs on every key, it is first come, first served ([guide](https://developer.android.com/developer-verification/guides/android-developer-console)). That is why `nl.itsrene.tune` should be registered before the first public APK.

**What I could not find**

- What a full account shows publicly about a private person (name, address). The pages I read say the information is used to verify identity and is handled under Google's privacy policy, and that only the limited account's contact email is not shown. They do not list what users see. The issue asks to check this before paying: look at the console's account page and Google's help center, and ask before paying if it is still unclear.

**Guesses**

- A free download on GitHub for anyone probably does not fit a limited account, which is meant for up to 50 devices. If you want it public, the full account is probably the one, or the open source route.
- GitHub is not named as a participating store today. Whether a download from GitHub counts in 2027 is not stated.
- Registering before the first release should avoid the ownership proof step, because the package has no installs yet. The pages describe that step for names already in use.

Because of the 2027 start, the safe order is: key, registration, then the first APK.
