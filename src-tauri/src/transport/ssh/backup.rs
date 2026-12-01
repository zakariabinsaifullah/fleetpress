//! Backups in SSH mode: archives in `~/.fleetpress/backups/<site id>/` on the server.
//!
//! A backup is identified by its file name only, and the name must parse as one that
//! FleetPress created. A path is never taken from outside.

use super::command::{RemotePath, Sh};
use super::errors;
use super::site::{READ_TIMEOUT, SshSite, WORK_TIMEOUT, fleetpress_dir};
use crate::clock;
use crate::db::backups::BackupKind;
use crate::error::{AppError, AppResult};
use crate::sites::validate::is_slug;
use crate::transport::types::{BackupRef, BackupTarget};

/// Separates the parts of a backup file name. It cannot appear in a slug or a version.
const SEPARATOR: char = '@';
const FOLDER_EXTENSION: &str = ".tgz";
const DATABASE_EXTENSION: &str = ".sql.gz";
const NONE: &str = "-";
/// Spare room required beyond the size of what is being backed up.
const SPACE_MARGIN_KB: u64 = 10 * 1024;

fn kind_word(kind: BackupKind) -> Option<&'static str> {
    match kind {
        BackupKind::Plugin => Some("plugin"),
        BackupKind::Theme => Some("theme"),
        BackupKind::Languages => Some("languages"),
        BackupKind::Db => Some("db"),
        BackupKind::File => None,
    }
}

/// Keeps only characters that are safe in a file name and are not the separator.
fn safe_part(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        NONE.to_owned()
    } else {
        cleaned
    }
}

/// `2026-11-30T10:15:00.123Z` → `20261130T101500123Z`.
fn stamp() -> String {
    clock::now()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

/// `plugin@contact-form-7@5.9.8@20261130T101500123Z.tgz`
pub(super) fn backup_file_name(
    target: &BackupTarget,
    version: Option<&str>,
    stamp: &str,
) -> String {
    let kind = kind_word(target.kind()).unwrap_or("file");
    let name = if target.name().is_empty() {
        NONE
    } else {
        target.name()
    };
    let version = version.map(safe_part).unwrap_or_else(|| NONE.to_owned());
    let extension = if target.kind() == BackupKind::Db {
        DATABASE_EXTENSION
    } else {
        FOLDER_EXTENSION
    };
    format!("{kind}{SEPARATOR}{name}{SEPARATOR}{version}{SEPARATOR}{stamp}{extension}")
}

/// Reads a backup file name back. `None` for anything FleetPress did not create.
pub(super) fn parse_backup_name(file_name: &str, size: Option<i64>) -> Option<BackupRef> {
    let (stem, is_database) = match file_name.strip_suffix(DATABASE_EXTENSION) {
        Some(stem) => (stem, true),
        None => (file_name.strip_suffix(FOLDER_EXTENSION)?, false),
    };
    let parts: Vec<&str> = stem.split(SEPARATOR).collect();
    let [kind, target, version, stamp] = parts.as_slice() else {
        return None;
    };
    let kind = match *kind {
        "plugin" => BackupKind::Plugin,
        "theme" => BackupKind::Theme,
        "languages" => BackupKind::Languages,
        "db" => BackupKind::Db,
        _ => return None,
    };
    let needs_slug = matches!(kind, BackupKind::Plugin | BackupKind::Theme);
    let target_ok = if needs_slug {
        is_slug(target)
    } else {
        *target == NONE
    };
    let version_ok = !version.is_empty() && safe_part(version) == *version;
    let stamp_ok = stamp.len() >= 16
        && stamp
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, 'T' | 'Z'));
    if !target_ok || !version_ok || !stamp_ok || is_database != (kind == BackupKind::Db) {
        return None;
    }
    Some(BackupRef {
        kind,
        target: if needs_slug {
            (*target).to_owned()
        } else {
            String::new()
        },
        version: (*version != NONE).then(|| (*version).to_owned()),
        location: file_name.to_owned(),
        size,
    })
}

/// Checks that a backup reference names a file FleetPress created, and returns that name.
fn checked_name(backup: &BackupRef) -> AppResult<&str> {
    match parse_backup_name(&backup.location, None) {
        Some(parsed) if parsed.kind == backup.kind && parsed.target == backup.target => {
            Ok(&backup.location)
        }
        _ => Err(errors::invalid_backup()),
    }
}

/// The first number in some command output, such as the size printed by `du` or `wc`.
fn first_number(text: &str) -> Option<u64> {
    text.split_whitespace().next()?.parse().ok()
}

/// Free kilobytes from `df -Pk` output: the fourth column of the last line.
pub(super) fn parse_free_kb(df_output: &str) -> Option<u64> {
    df_output
        .lines()
        .last()?
        .split_whitespace()
        .nth(3)?
        .parse()
        .ok()
}

impl SshSite {
    /// The folder (`parent`/`name`) a folder-type target lives in.
    async fn folder_of(&self, kind: BackupKind, target: &str) -> AppResult<(RemotePath, String)> {
        let dirs = self.dirs().await?;
        match kind {
            BackupKind::Plugin | BackupKind::Theme => {
                if !is_slug(target) {
                    return Err(AppError::Internal(format!("invalid slug: {target:?}")));
                }
                let parent = if kind == BackupKind::Plugin {
                    &dirs.plugins
                } else {
                    &dirs.themes
                };
                Ok((parent.clone(), target.to_owned()))
            }
            BackupKind::Languages => match &dirs.languages {
                RemotePath::Absolute(path) => {
                    let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
                    Ok((
                        RemotePath::Absolute(if parent.is_empty() {
                            "/".into()
                        } else {
                            parent.to_owned()
                        }),
                        name.to_owned(),
                    ))
                }
                RemotePath::Home(_) => Err(AppError::Internal(
                    "the languages folder is not an absolute path".into(),
                )),
            },
            BackupKind::Db | BackupKind::File => {
                Err(AppError::Internal("not a folder backup".into()))
            }
        }
    }

    /// The installed version of a plugin or theme, if WordPress can tell.
    async fn installed_version(&self, target: &BackupTarget) -> Option<String> {
        let word = match target {
            BackupTarget::Plugin(_) => "plugin",
            BackupTarget::Theme(_) => "theme",
            BackupTarget::Languages | BackupTarget::Database => return None,
        };
        let command = self.wp_safe(|wp| {
            wp.flag(word)
                .flag("get")
                .arg(target.name())
                .flag("--field=version")
        });
        let output = self.run(&command, READ_TIMEOUT).await.ok()?;
        let version = output.stdout.trim();
        (output.succeeded() && !version.is_empty()).then(|| version.to_owned())
    }

    pub(super) async fn free_disk_kb(&self) -> Option<u64> {
        let command = Sh::new("df")
            .flag("-Pk")
            .path(&RemotePath::home(""))
            .build();
        let output = self.run(&command, READ_TIMEOUT).await.ok()?;
        parse_free_kb(&output.stdout)
    }

    /// Refuses to start a backup that clearly will not fit.
    async fn require_space_for(&self, folder: &RemotePath) -> AppResult<()> {
        let size = self
            .run(
                &Sh::new("du").flag("-sk").path(folder).build(),
                READ_TIMEOUT,
            )
            .await?;
        if let (Some(needed), Some(free)) = (first_number(&size.stdout), self.free_disk_kb().await)
            && needed + SPACE_MARGIN_KB > free
        {
            return Err(errors::command_failed(
                1,
                "",
                &format!("No space left on device (need {needed} KB, {free} KB free)"),
            ));
        }
        Ok(())
    }

    pub(super) async fn make_backup(&self, target: &BackupTarget) -> AppResult<BackupRef> {
        let version = self.installed_version(target).await;
        let name = backup_file_name(target, version.as_deref(), &stamp());
        let dir = self.backups_dir()?;
        let file = dir.join(&name)?;
        // Written under a hidden name and renamed only once complete, so a backup cut short
        // (a timeout, a full disk) is never listed, restored or counted by retention.
        let partial = dir.join(&format!(".partial-{name}"))?;
        let partial_sql = dir.join(&format!(".partial-{}", name.trim_end_matches(".gz")))?;
        // Only the SSH user may read the backups.
        let prepare = Sh::new("mkdir")
            .flag("-p")
            .path(&dir)
            .and(Sh::new("chmod").flag("700").path(&fleetpress_dir()));
        let finish = Sh::new("mv")
            .flag("-f")
            .path(&partial)
            .path(&file)
            .and(Sh::new("wc").flag("-c").read_from(&file));

        let command = match target.kind() {
            BackupKind::Db => {
                let export = self.wp_safe(|wp| wp.flag("db").flag("export").path(&partial_sql));
                // gzip turns ".partial-x.sql" into ".partial-x.sql.gz", the partial name.
                format!(
                    "{} && {} && {}",
                    prepare.build(),
                    export,
                    Sh::new("gzip")
                        .flag("-f")
                        .path(&partial_sql)
                        .and(finish)
                        .build()
                )
            }
            kind => {
                let (parent, folder) = self.folder_of(kind, target.name()).await?;
                let source = parent.join(&folder)?;
                let exists = self
                    .run(
                        &Sh::new("test").flag("-d").path(&source).build(),
                        READ_TIMEOUT,
                    )
                    .await?;
                if !exists.succeeded() {
                    return Err(errors::backup_failed(format!(
                        "{source} does not exist on the server"
                    )));
                }
                self.require_space_for(&source).await?;
                let archive = Sh::new("tar")
                    .flag("-czf")
                    .path(&partial)
                    .flag("-C")
                    .path(&parent)
                    .arg(&folder);
                prepare.and(archive).and(finish).build()
            }
        };

        let clean_up = Sh::new("rm")
            .flag("-f")
            .path(&partial)
            .path(&partial_sql)
            .build();
        let output = match self.run(&command, WORK_TIMEOUT).await {
            Ok(output) => output,
            Err(error) => {
                // A timeout or dropped connection: do not leave a partial file behind.
                let _ = self.run(&clean_up, READ_TIMEOUT).await;
                return Err(error);
            }
        };
        if !output.succeeded() {
            let _ = self.run(&clean_up, READ_TIMEOUT).await;
            let error = errors::command_failed(output.exit, &output.stdout, &output.stderr);
            return Err(
                if error.code() == crate::error::code::REMOTE_COMMAND_FAILED {
                    errors::backup_failed(format!(
                        "exit code {}\n{}{}",
                        output.exit, output.stdout, output.stderr
                    ))
                } else {
                    error
                },
            );
        }
        let size = output
            .stdout
            .lines()
            .last()
            .and_then(first_number)
            .and_then(|bytes| i64::try_from(bytes).ok());
        Ok(BackupRef {
            kind: target.kind(),
            target: target.name().to_owned(),
            version,
            location: name,
            size,
        })
    }

    pub(super) async fn restore_backup(&self, backup: &BackupRef) -> AppResult<()> {
        let file = self.backups_dir()?.join(checked_name(backup)?)?;
        let failed = |output: super::client::ExecOutput| {
            errors::restore_failed(format!(
                "exit code {}\n{}{}",
                output.exit, output.stdout, output.stderr
            ))
        };

        if backup.kind == BackupKind::Db {
            let import = self.wp_safe(|wp| wp.flag("db").flag("import").flag("-"));
            // Test the whole archive first: in a pipe, only the last command's exit code
            // counts (and `pipefail` is not in every server's shell), so a damaged file
            // would otherwise import part of a database and still report success.
            let command = format!(
                "{} && {} | {{ {}; }}",
                Sh::new("gunzip").flag("-t").path(&file).build(),
                Sh::new("gunzip").flag("-c").path(&file).build(),
                import
            );
            let output = self.run(&command, WORK_TIMEOUT).await?;
            return if output.succeeded() {
                Ok(())
            } else {
                Err(failed(output))
            };
        }

        let (parent, folder) = self.folder_of(backup.kind, &backup.target).await?;
        let (live, staging, old) = (
            parent.join(&folder)?,
            parent.join(".fleetpress-restore")?,
            parent.join(".fleetpress-old")?,
        );
        let staged = staging.join(&folder)?;

        // 1. Unpack next to the live folder. Nothing live is touched yet, so a bad archive
        //    cannot leave the site without the plugin.
        let unpack = Sh::new("rm")
            .flag("-rf")
            .path(&staging)
            .path(&old)
            .and(Sh::new("mkdir").path(&staging))
            .and(
                Sh::new("tar")
                    .flag("-xzf")
                    .path(&file)
                    .flag("-C")
                    .path(&staging),
            )
            .and(Sh::new("test").flag("-d").path(&staged))
            .build();
        let output = self.run(&unpack, WORK_TIMEOUT).await?;
        if !output.succeeded() {
            let _ = self
                .run(
                    &Sh::new("rm").flag("-rf").path(&staging).build(),
                    READ_TIMEOUT,
                )
                .await;
            return Err(failed(output));
        }

        // 2. Swap: move the live folder aside, move the restored one in. If the second
        //    move fails, put the live folder back.
        let set_aside = Sh::new("test")
            .flag("!")
            .flag("-e")
            .path(&live)
            .or(Sh::new("mv").path(&live).path(&old))
            .group();
        let move_in = Sh::new("mv").path(&staged).path(&live);
        let undo = Sh::new("test")
            .flag("-e")
            .path(&old)
            .and(Sh::new("mv").path(&old).path(&live))
            .then(Sh::new("false"))
            .group();
        let swap = set_aside
            .and(move_in.or(undo))
            .and(Sh::new("rm").flag("-rf").path(&staging).path(&old))
            .build();
        let output = self.run(&swap, WORK_TIMEOUT).await?;
        if output.succeeded() {
            Ok(())
        } else {
            Err(failed(output))
        }
    }

    pub(super) async fn list_backup_files(&self) -> AppResult<Vec<BackupRef>> {
        let dir = self.backups_dir()?;
        // Prints "<bytes> <path>" per file. No folder yet simply means no backups.
        let command = Sh::new("find")
            .path(&dir)
            .flag("-maxdepth 1 -type f -exec wc -c {} +")
            .quiet_errors()
            .or(Sh::new("true"))
            .build();
        let output = self.run(&command, READ_TIMEOUT).await?;
        let mut backups: Vec<BackupRef> = output
            .stdout
            .lines()
            .filter_map(|line| {
                let (size, path) = line.trim().split_once(char::is_whitespace)?;
                let name = path.trim().rsplit('/').next()?;
                parse_backup_name(name, size.parse().ok())
            })
            .collect();
        // Newest first: the timestamp is the last part of the name.
        backups.sort_by(|a, b| stamp_of(&b.location).cmp(stamp_of(&a.location)));
        Ok(backups)
    }

    pub(super) async fn delete_backup_file(&self, backup: &BackupRef) -> AppResult<()> {
        let file = self.backups_dir()?.join(checked_name(backup)?)?;
        self.run_ok(&Sh::new("rm").flag("-f").path(&file).build(), READ_TIMEOUT)
            .await?;
        Ok(())
    }
}

fn stamp_of(file_name: &str) -> &str {
    file_name.rsplit(SEPARATOR).next().unwrap_or(file_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAMP: &str = "20261130T101500123Z";

    #[test]
    fn file_names_round_trip_for_every_kind() {
        let cases = [
            (
                BackupTarget::Plugin("contact-form-7".into()),
                Some("5.9.8"),
                "plugin@contact-form-7@5.9.8@20261130T101500123Z.tgz",
            ),
            (
                BackupTarget::Theme("twentytwentyfive".into()),
                None,
                "theme@twentytwentyfive@-@20261130T101500123Z.tgz",
            ),
            (
                BackupTarget::Languages,
                None,
                "languages@-@-@20261130T101500123Z.tgz",
            ),
            (
                BackupTarget::Database,
                None,
                "db@-@-@20261130T101500123Z.sql.gz",
            ),
        ];
        for (target, version, expected) in cases {
            let name = backup_file_name(&target, version, STAMP);
            assert_eq!(name, expected);
            let parsed = parse_backup_name(&name, Some(2048)).expect("parses back");
            assert_eq!(parsed.kind, target.kind());
            assert_eq!(parsed.target, target.name());
            assert_eq!(parsed.version.as_deref(), version);
            assert_eq!(
                (parsed.location.as_str(), parsed.size),
                (expected, Some(2048))
            );
        }
    }

    #[test]
    fn odd_version_text_cannot_break_the_file_name() {
        let name = backup_file_name(
            &BackupTarget::Plugin("my_plugin".into()),
            Some("1.0@beta/../x y"),
            STAMP,
        );
        assert_eq!(
            name,
            "plugin@my_plugin@1.0_beta_.._x_y@20261130T101500123Z.tgz"
        );
        assert_eq!(
            parse_backup_name(&name, None).expect("parses").target,
            "my_plugin"
        );
    }

    #[test]
    fn rejects_names_fleetpress_did_not_create() {
        for name in [
            "",
            "notes.txt",
            "plugin@akismet@5.5.tgz",
            "plugin@../../etc@1@20261130T101500123Z.tgz",
            "plugin@Akismet@1@20261130T101500123Z.tgz",
            "plugin@akismet@1@20261130T101500123Z.sql.gz",
            "db@-@-@20261130T101500123Z.tgz",
            "db@akismet@-@20261130T101500123Z.sql.gz",
            "virus@akismet@1@20261130T101500123Z.tgz",
            "plugin@akismet@1@;rm -rf.tgz",
            "plugin@akismet@1 2@20261130T101500123Z.tgz",
            "../plugin@akismet@1@20261130T101500123Z.tgz",
        ] {
            assert_eq!(parse_backup_name(name, None), None, "{name:?}");
        }
    }

    #[test]
    fn a_backup_reference_must_agree_with_its_file_name() {
        let good =
            parse_backup_name("plugin@akismet@5.5@20261130T101500123Z.tgz", None).expect("parse");
        assert_eq!(
            checked_name(&good).expect("ok"),
            "plugin@akismet@5.5@20261130T101500123Z.tgz"
        );

        let wrong_target = BackupRef {
            target: "other".into(),
            ..good.clone()
        };
        let wrong_kind = BackupRef {
            kind: BackupKind::Theme,
            ..good.clone()
        };
        let outside = BackupRef {
            location: "../../../etc/passwd".into(),
            ..good
        };
        for bad in [wrong_target, wrong_kind, outside] {
            assert_eq!(
                checked_name(&bad).expect_err("rejected").code(),
                "invalid_backup"
            );
        }
    }

    #[test]
    fn reads_free_space_and_sizes() {
        let df = "Filesystem     1024-blocks     Used Available Capacity Mounted on\n/dev/vda1         61255492 20123456  38000000      35% /\n";
        assert_eq!(parse_free_kb(df), Some(38_000_000));
        assert_eq!(parse_free_kb(""), None);
        assert_eq!(
            first_number("1532\t/var/www/html/wp-content/plugins/akismet"),
            Some(1532)
        );
        assert_eq!(first_number("   20480\n"), Some(20480));
        assert_eq!(first_number("du: cannot access"), None);
    }
}
