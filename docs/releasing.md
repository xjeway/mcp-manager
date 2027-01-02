# Release Automation

This project uses a repository-owned release orchestration layer on top of the mainstream Tauri release flow for GitHub-hosted open source desktop apps:

- GitHub Actions for CI and release orchestration
- `tauri-apps/tauri-action` for cross-platform desktop packaging
- GitHub Releases for artifact hosting
- Tauri updater signing keys for in-app update metadata
- a repository-owned GitHub release script for single-writer release metadata updates

## What Gets Built

When you push a tag like `v0.1.0`, GitHub Actions builds release artifacts on:

- macOS arm64: `.app`, `.dmg`, and updater artifacts
- macOS x64: `.app`, `.dmg`, and updater artifacts
- Windows x64: NSIS `setup.exe`, updater artifacts, and `.msi` on stable releases
- Windows arm64: NSIS `setup.exe` and updater artifacts
- Linux x64: `.AppImage`, `.deb`, `.rpm`, and updater artifacts
- Linux arm64: `.AppImage`, `.deb`, `.rpm`, and updater artifacts
- The `mcpmgr` CLI for the same six platforms: `mcpmgr-<target>.tar.gz` (`.zip` on Windows). Linux builds are static musl binaries.

The generated assets are uploaded to a GitHub Release automatically. Tauri also generates updater artifacts because `bundle.createUpdaterArtifacts` is enabled in `src-tauri/tauri.conf.json`.

## Workflows

- `.github/workflows/ci.yml`
  Runs frontend tests, frontend build, and `cargo check` on pull requests and pushes to `main`.
- `.github/workflows/release.yml`
  Runs on tags matching `v*` and publishes the desktop bundles to GitHub Releases.
  The workflow now has three stages:
  1. `prepare-release` creates or reuses the GitHub release exactly once per tag.
  2. `publish-tauri` keeps the current cross-platform build matrix and uploads only platform assets by `releaseId`.
  3. `publish-updater` uploads `latest.json` once after all matrix uploads complete.
  Alongside the desktop matrix, `build-cli` builds `mcpmgr` for every target in `scripts/cli-targets.mjs` and uploads the archives to the same release. Once everything above succeeds, `publish-npm` publishes the npm packages, `publish-homebrew` updates the tap, and `publish-winget` submits the Windows installers to winget.
  The matrix explicitly builds `app,dmg` on macOS, `nsis,msi` for stable Windows x64 tags, `nsis` for Windows prerelease x64 and Windows arm64 tags, and `appimage,deb,rpm` on Linux.
- `.github/workflows/homebrew.yml`
  Runs after a stable GitHub Release is published. It downloads the macOS `.app.tar.gz` assets, computes their SHA-256 checksums, renders `Casks/mcp-manager.rb`, and pushes the result to `xjeway/homebrew-mcp-manager`. When the release has CLI archives it also renders `Formula/mcpmgr.rb` from the macOS and Linux ones.

## Required Repository Secrets

These are required if you want Tauri updater metadata and signed update bundles:

- `TAURI_SIGNING_PRIVATE_KEY`
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`

This is required if you want the published-release workflow to update the Homebrew tap:

- `HOMEBREW_TAP_PAT`: a token with write access to `xjeway/homebrew-mcp-manager`

Generate the updater key pair locally with:

```bash
npm run tauri signer generate
```

Put the private key into `TAURI_SIGNING_PRIVATE_KEY` and keep the generated public key for `src-tauri/tauri.conf.json`.

## Recommended Optional Secrets

### macOS signing and notarization

Add these when you want a smoother installation experience on macOS:

- `APPLE_CERTIFICATE`
- `APPLE_CERTIFICATE_PASSWORD`
- `APPLE_SIGNING_IDENTITY`
- `APPLE_ID`
- `APPLE_PASSWORD`
- `APPLE_TEAM_ID`

Notes:

- `APPLE_CERTIFICATE` must be the base64-encoded contents of a `.p12` file exported from Keychain Access under `My Certificates`, including the private key.
- Use a single-line base64 string when creating the secret, for example: `openssl base64 -A -in certificate.p12 -out certificate-base64.txt`
- Without these, macOS artifacts can still be built, but users will see stronger security warnings.
- If only the signing secrets are set, the workflow signs macOS apps but skips notarization.
- If the signing secrets are not set, the workflow ad-hoc signs macOS builds (`APPLE_SIGNING_IDENTITY="-"`) instead of attempting `security import`. A bundle with no valid signature is reported as "damaged" on Apple Silicon; an ad-hoc signed one gets the milder "unverified developer" prompt.
- Until notarization is enabled, keep the README and release body aligned: users open the app once, then allow it under System Settings → Privacy & Security → Open Anyway. The fallback is `xattr -dr com.apple.quarantine "/Applications/MCP Manager.app"`.

### Windows code signing

Add these when you want to reduce SmartScreen friction:

- `WINDOWS_CERTIFICATE`
- `WINDOWS_CERTIFICATE_PASSWORD`

Notes:

- `WINDOWS_CERTIFICATE` is typically the base64-encoded `.pfx` certificate.
- Without code signing, Windows packages still build, but reputation warnings are more likely.
- If the Windows signing secrets are not set, the workflow falls back to unsigned Windows builds.

### Windows ARM runners

The workflow includes a native Windows ARM64 build on `windows-11-arm`, which is currently a GitHub-hosted arm64 runner in public preview.

The release job publishes an ARM64 NSIS installer by targeting `aarch64-pc-windows-msvc`. This matches Tauri's documented ARM64 Windows build path; the installed app is native ARM64, while the NSIS installer itself runs under emulation on ARM machines.

### Linux ARM runners

The workflow includes a native Linux ARM64 build on `ubuntu-24.04-arm` so the release can publish ARM64 `.AppImage`, `.deb`, and `.rpm` assets alongside x64 builds.

This matches Tauri's recommendation to build ARM AppImages on ARM hardware instead of relying on cross-compilation.

## Updater Configuration

`src-tauri/tauri.conf.json` already points the updater endpoint at:

```text
https://github.com/xjeway/mcp-manager/releases/latest/download/latest.json
```

Before shipping updater-enabled releases, set the updater public key:

1. Generate the signer key pair locally.
2. Copy the public key into `src-tauri/tauri.conf.json` under `plugins.updater.pubkey`.
3. Store the private key and password in GitHub repository secrets.

If the GitHub owner or repository name changes, update the endpoint URL accordingly.

The workflow intentionally uploads `latest.json` only after every platform build finishes. This avoids multiple matrix jobs deleting and re-uploading the same `latest.json` release asset at the same time.

## Homebrew Cask Publishing

Stable releases are available through the project tap:

```bash
brew tap xjeway/mcp-manager
brew install --cask mcp-manager
brew upgrade --cask mcp-manager
brew install mcpmgr
```

The Homebrew workflow is intentionally separate from the tag-driven release workflow because a cask should only reference a published release. It runs on `release.published`, skips prereleases, requires both macOS app tarballs, and fails without changing the release if either asset or checksum step is missing.

## winget Publishing

`publish-winget` uses [winget-releaser](https://github.com/vedantmgoyal9/winget-releaser) to open a pull request in [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) for every stable release. The new version is installable once Microsoft merges it and the winget catalog publishes the update.

One-time setup:

1. Get a first version of `xjeway.MCPManager` merged into `microsoft/winget-pkgs`; the action only updates existing packages.
2. Fork `microsoft/winget-pkgs` to the `xjeway` account.
3. Add a classic token with the `public_repo` and `workflow` scopes as the `WINGET_TOKEN` repository secret.

## npm Publishing

The CLI is published as `@mcpmgr/cli` plus one package per platform (`@mcpmgr/darwin-arm64`, `@mcpmgr/linux-x64`, …); installing `@mcpmgr/cli` gives the `mcpmgr` command. npm rejects an unscoped `mcpmgr` as too similar to the existing `mcp-mgr`, so everything lives under the `@mcpmgr` scope. npm installs only the platform package that matches the machine, and the `@mcpmgr/cli` launcher runs its binary. `scripts/npm-packages.mjs` builds the packages from the release binaries and publishes the platform packages before the launcher. Versions already on the registry are skipped, so rerunning a failed job is safe. Prerelease tags publish under the `next` dist-tag instead of `latest`.

Publishing uses [npm trusted publishing](https://docs.npmjs.com/trusted-publishers): the `publish-npm` job exchanges a GitHub OIDC token, so no npm token is stored in the repository.

One-time setup before the first release that ships the CLI:

1. Create the `mcpmgr` organization on npmjs.com (free for public packages).
2. Claim every package name with an empty placeholder. Publishing needs two-factor authentication enabled on the npm account.

   ```bash
   node scripts/npm-packages.mjs bootstrap --out /tmp/mcpmgr-placeholders
   ```

   It prints one `npm publish` command for each name not yet on npm; run each while logged in (`npm login`). Use an account that can read every `@mcpmgr` package, for bootstrap as well as the publishes: npm also answers 404 for a private package you cannot see, and membership in the `mcpmgr` organization alone does not grant that when team access is restricted. The organization owner, or a member of its default `developers` team, can.
3. For each of the seven packages, open **Settings → Trusted Publisher** on npmjs.com and add a GitHub Actions publisher: organization `xjeway`, repository `mcp-manager`, workflow `release.yml`, no environment. Tick **Allow `npm publish`**: `publish-npm` publishes directly, and without it the publisher may only stage releases. npm asks for two-factor authentication on each save.

## Release Process

Default automated path:

```bash
python3 plugins/release-publisher/scripts/publish_release.py
```

This repository now ships a repo-local Codex release plugin and a deterministic Python release command. The default command:

- requires a clean working tree on `main`
- reads the current project version and bumps the next patch version automatically
- runs `make release-prepare`
- commits and pushes the release bump
- runs `make release-publish`
- waits for the `Release` GitHub Actions workflow
- publishes the draft GitHub Release
- verifies `releases/latest/download/latest.json`

Use `--version x.y.z` when you do not want the next patch version, and use `--dry-run` when you only want to resolve the next version and repository context.

Manual fallback:

1. Prepare the release locally:

   ```bash
   make release-prepare VERSION=0.1.1
   ```

   This syncs the version across release files, verifies alignment, and runs the standard checks.
2. Commit the version bump and push it to `main`.
3. Publish the release tag:

   ```bash
   make release-publish VERSION=0.1.1
   ```

   This re-verifies the version, creates the annotated `v0.1.1` tag, and pushes it to GitHub.
4. GitHub Actions creates or reuses the release, uploads the platform installers in parallel, and publishes `latest.json` after all platform uploads succeed.
5. Verify artifacts, publish the draft release if it is still a draft, and test updater behavior from an installed app.

## Version Sync And Tagging

This repository includes a small release helper script so you do not need to edit multiple version files by hand.

The automated Python release command is the recommended default. The `make` and `npm` commands below remain available when you want tighter manual control over version sync, verification, or tagging.

Show current versions:

```bash
npm run release:current
```

Recommended `make` wrappers:

Prepare a release locally:

```bash
make release-prepare VERSION=0.1.1
```

After committing and pushing the release commit to `main`, publish the tag:

```bash
make release-publish VERSION=0.1.1
```

Granular commands are still available when you want tighter control.

Sync a new version across `package.json`, `package-lock.json`, `src-tauri/tauri.conf.json`, and the workspace `Cargo.toml`:

```bash
npm run release:sync -- 0.1.1
```

Or, if you only want the version sync step:

```bash
make release-sync VERSION=0.1.1
```

Verify alignment before tagging:

```bash
npm run release:verify -- 0.1.1
```

Create the annotated git tag after committing:

```bash
npm run release:tag -- 0.1.1
git push origin v0.1.1
```

Notes:

- `release-prepare` intentionally stops before `git commit` so the version bump remains reviewable.
- `release-publish` assumes the release commit is already pushed to `main`.
- `release:tag` requires a clean git working tree.
- The script validates semver and refuses to tag if versions are not aligned.
- Prerelease tags such as `v0.1.0-rc.1` are supported and will become GitHub prereleases in the workflow.
- Windows x64 prerelease tags publish NSIS installers only because MSI bundling requires numeric-only prerelease identifiers.
- The updater endpoint stays unavailable until the GitHub Release is published. While a release is still a draft, `releases/latest/download/latest.json` returns `404`.
- Rerunning the workflow after manually editing or publishing the release will reuse the existing release instead of trying to recreate it.

## First Production Rollout Checklist

- Set Tauri updater signing secrets
- Fill `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`
- Decide whether macOS notarization is required before public release
- Decide whether Windows code signing is required before public release
- Push a test tag like `v0.1.0-rc.1` first
