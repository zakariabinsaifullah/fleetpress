# Opening an unsigned FleetPress build

FleetPress builds are not signed with an Apple Developer ID or a Windows code-signing
certificate yet. That costs money every year, and it is not needed for personal use.
Your computer will warn you the first time you open the app. The steps below tell it that
you trust this download. You only need to do this once per install.

Only do this for a file you downloaded from the FleetPress releases page yourself.

## macOS

1. Open the `.dmg` and drag **FleetPress** into **Applications**.
2. Open FleetPress from Applications. macOS says it "cannot verify" the app. Click **Done**
   (not "Move to Bin").
3. Open **System Settings → Privacy & Security**. Scroll down to the message about
   FleetPress and click **Open Anyway**. Confirm with your password or Touch ID.
4. Open FleetPress again and click **Open**.

If you are comfortable with the Terminal, this does the same in one step:

```sh
xattr -dr com.apple.quarantine /Applications/FleetPress.app
```

**Keychain prompts.** FleetPress keeps SSH keys and connection keys in your login
keychain. macOS may ask "FleetPress wants to use your confidential information stored in
… in your keychain". Type your Mac password and click **Always Allow**. After updating
to a new unsigned build, macOS may ask once more, because it cannot tell that the new
build comes from the same developer. That is expected.

## Windows

1. Run the `.msi` (or the `-setup.exe`).
2. Microsoft Defender SmartScreen says "Windows protected your PC". Click **More info**,
   then **Run anyway**.
3. Follow the installer.

## Linux

- **AppImage:** make it executable, then run it:

  ```sh
  chmod +x FleetPress_*.AppImage
  ./FleetPress_*.AppImage
  ```

  FleetPress keeps secrets in the Secret Service (GNOME Keyring or KWallet). On a
  desktop without one, install `gnome-keyring`.

- **Debian/Ubuntu:** `sudo apt install ./FleetPress_*.deb`

Linux does not show a signing warning.

## For a public release: signing

To ship signed builds, add these secrets to the GitHub repository. `.github/workflows/release.yml`
picks them up when they are set, and builds unsigned when they are not.

| Secret | What it is |
|---|---|
| `APPLE_CERTIFICATE` | Developer ID Application certificate, exported as .p12 and base64-encoded |
| `APPLE_CERTIFICATE_PASSWORD` | The .p12 export password |
| `APPLE_SIGNING_IDENTITY` | For example `Developer ID Application: Your Name (TEAMID)` |
| `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` | For notarization; the password is an app-specific password |

Windows signing needs a code-signing certificate (or Azure Trusted Signing). Add its
thumbprint as `bundle.windows.certificateThumbprint` in `src-tauri/tauri.conf.json`, or
use a `signCommand`. See the Tauri guide on Windows code signing.
