# Releasing FleetPress

## One-time setup

1. Put the repository on GitHub. `ci.yml` checks every push; `release.yml` builds installers on tags.
2. Create the updater key pair (see "Updater key" below) and add the private key as repository secrets.
3. Optional: add the code-signing secrets listed in `docs/UNSIGNED-BUILDS.md`.

## Each release

1. Make sure `main` is green in CI and `pnpm check` passes locally.
2. Set the version everywhere, and note the changes:

   ```sh
   node scripts/set-version.mjs 1.0.0
   cargo check            # updates Cargo.lock
   # add a section to CHANGELOG.md
   git commit -am "chore(release): 1.0.0"
   ```

3. Tag and push:

   ```sh
   git tag v1.0.0
   git push origin main v1.0.0
   ```

4. The **Release** workflow checks that the tag matches the version, builds:
   - macOS: universal `.dmg` and `.app.tar.gz` (Apple silicon and Intel)
   - Windows: `.msi` and NSIS `-setup.exe`
   - Linux: `.AppImage` and `.deb`

   It attaches them, `latest.json` (for the updater) and `fleetpress-connector.zip` to a release. When every platform has built, a last job **publishes** it (marked as the latest release). If any build fails, it stays a draft and nothing is published.
5. Afterwards, download one installer per platform from the published release, open it (see `docs/UNSIGNED-BUILDS.md`), and check that it starts. If something is wrong, fix it and release the next patch version.
6. Nothing to do by hand: the release is public as soon as the workflow is green. Installed apps see the update from then on.

## Updater key

The updater only installs releases signed with this key. Make it once and keep it safe:
losing it means existing installs can no longer update themselves.

```sh
pnpm tauri signer generate -w ~/.tauri/fleetpress.key
```

- Add the **public** key (the contents of `~/.tauri/fleetpress.key.pub`) as the repository
  **variable** `TAURI_UPDATER_PUBKEY`. CI builds it into the app with the release address;
  local builds have neither and say "This build cannot update itself".
- Add the **private** key file's contents as the **secret** `TAURI_SIGNING_PRIVATE_KEY`, and
  its password as `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Never commit the private key.
- Installed apps check `https://github.com/<owner>/<repo>/releases/latest/download/latest.json`.
  The first release with the key cannot update older installs that were built without it;
  those users download it once by hand.

## Connector plugin

The plugin's version lives in `connector-plugin/fleetpress-connector/fleetpress-connector.php`
(header and `FLEETPRESS_CONNECTOR_VERSION`) and `readme.txt` (`Stable tag`). Bump all three
when the plugin changes. The app offers the bundled version to connected sites that run an
older one (Site → Overview).
