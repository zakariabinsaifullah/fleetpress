//! One-off jobs on the server's SSH account: installing FleetPress's public key with a
//! password, and removing everything FleetPress put there.

use super::client::SshSession;
use super::command::{RemotePath, Sh};
use super::site::{READ_TIMEOUT, fleetpress_dir};
use crate::error::{AppError, AppResult};

fn authorized_keys() -> RemotePath {
    RemotePath::home(".ssh/authorized_keys")
}

/// A public key line is `<type> <base64> [comment]` on a single line.
fn check_public_key(public_key: &str) -> AppResult<&str> {
    let line = public_key.trim();
    let mut parts = line.split(' ');
    let looks_right = parts
        .next()
        .is_some_and(|kind| kind.starts_with("ssh-") || kind.starts_with("ecdsa-"))
        && parts.next().is_some_and(|data| {
            data.len() > 16
                && data
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
        })
        && !line.chars().any(char::is_control);
    if looks_right {
        Ok(line)
    } else {
        Err(AppError::Internal("not a public key line".into()))
    }
}

/// Adds the public key to `~/.ssh/authorized_keys` (once), with the permissions SSH
/// insists on: 700 for the folder and 600 for the file.
///
/// `session` is one that was opened with the user's password. The password itself is
/// never sent in a command.
pub async fn install_public_key(session: &SshSession, public_key: &str) -> AppResult<()> {
    let key = check_public_key(public_key)?;
    let ssh_dir = RemotePath::home(".ssh");
    let file = authorized_keys();
    let command = Sh::new("mkdir")
        .flag("-p")
        .path(&ssh_dir)
        .and(Sh::new("chmod").flag("700").path(&ssh_dir))
        .and(Sh::new("touch").path(&file))
        .and(Sh::new("chmod").flag("600").path(&file))
        // Add the line only if it is not already there.
        .and(
            Sh::new("grep")
                .flag("-qxF")
                .arg(key)
                .path(&file)
                .or(Sh::new("printf").arg("%s\n").arg(key).append_to(&file))
                .group(),
        )
        .build();
    session.exec(&command, READ_TIMEOUT).await?.into_success()?;
    Ok(())
}

/// Removes FleetPress from the server: the `~/.fleetpress` folder (WP-CLI and backups)
/// and FleetPress's line in `authorized_keys`. After this the key no longer logs in.
pub async fn remove_from_server(session: &SshSession, public_key: &str) -> AppResult<()> {
    let key = check_public_key(public_key)?;
    let file = authorized_keys();
    let rewritten = RemotePath::home(".ssh/authorized_keys.fleetpress-tmp");
    // Rewrite the file without our line, then swap it in. `grep -v` exits 1 when no lines
    // are left, which is fine, so only a real error (2 or more) stops the swap.
    let drop_key = Sh::new("test")
        .flag("!")
        .flag("-f")
        .path(&file)
        .or(Sh::new("grep")
            .flag("-vxF")
            .arg(key)
            .path(&file)
            .write_to(&rewritten)
            .then(Sh::new("test").flag("$? -le 1"))
            .and(Sh::new("chmod").flag("600").path(&rewritten))
            .and(Sh::new("mv").flag("-f").path(&rewritten).path(&file))
            .group())
        .group();
    let command = Sh::new("rm")
        .flag("-rf")
        .path(&fleetpress_dir())
        .and(drop_key)
        .build();
    session.exec(&command, READ_TIMEOUT).await?.into_success()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_real_public_key_lines_only() {
        let key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPcR2P0e6bWbYDK2sbGw1Vn0n9h1T8mJb0xQn1q2Example fleetpress";
        assert_eq!(check_public_key(&format!("  {key}\n")).expect("valid"), key);
        assert!(
            check_public_key("ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTY= me").is_ok()
        );
        for bad in [
            "",
            "hello world",
            "ssh-ed25519",
            "ssh-ed25519 short",
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAA$(id) x",
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPcR2P0e6bWb x\nssh-rsa AAAA attacker",
            "-----BEGIN OPENSSH PRIVATE KEY-----",
        ] {
            assert!(check_public_key(bad).is_err(), "{bad:?}");
        }
    }
}
