//! Files and SEO fields over SSH, for the AI features (Phase 8.6).
//!
//! Every path has already passed `ai::paths::check`. Here the server resolves symlinks and
//! the result must still be inside the real WordPress folder. Content travels on stdin,
//! never in the command line.

use super::command::{RemotePath, Sh};
use super::errors;
use super::site::{READ_TIMEOUT, SshSite, fleetpress_dir, parse_json};
use crate::ai::gates::SeoField;
use crate::ai::paths::{SitePath, inside_root};
use crate::error::{AppError, AppResult, code};
use crate::transport::types::{FileContent, SeoMeta, sha256_hex};

/// Largest file read or written, in bytes.
pub const MAX_FILE_BYTES: usize = 1024 * 1024;

fn refused() -> AppError {
    AppError::Validation {
        code: code::AI_PATH_REFUSED,
        message: "That file cannot be used.".into(),
    }
}

impl SshSite {
    /// The real path of an existing regular file inside the WordPress folder.
    async fn real_file(&self, path: &SitePath) -> AppResult<RemotePath> {
        let mut file = self.wp_path.clone();
        for part in path.as_str().split('/') {
            file = file.join(part)?;
        }
        let command = Sh::new("readlink")
            .flag("-f")
            .path(&self.wp_path)
            .and(Sh::new("readlink").flag("-f").path(&file))
            .build();
        let output = self.run(&command, READ_TIMEOUT).await?;
        let mut lines = output.stdout.lines();
        let (Some(root), Some(real), true) = (lines.next(), lines.next(), output.succeeded())
        else {
            return Err(refused());
        };
        if !inside_root(root.trim(), real.trim()) {
            return Err(refused());
        }
        let real = RemotePath::parse(real.trim()).map_err(|_| refused())?;
        let is_file = self
            .run(
                &Sh::new("test").flag("-f").path(&real).build(),
                READ_TIMEOUT,
            )
            .await?;
        if !is_file.succeeded() {
            return Err(refused());
        }
        Ok(real)
    }

    async fn cat(&self, real: &RemotePath) -> AppResult<String> {
        let size = self
            .run_ok(
                &Sh::new("wc").flag("-c").read_from(real).build(),
                READ_TIMEOUT,
            )
            .await?;
        let bytes = size.stdout.trim().parse::<usize>().unwrap_or(usize::MAX);
        if bytes > MAX_FILE_BYTES {
            return Err(AppError::Validation {
                code: code::AI_VALIDATION_FAILED,
                message: "That file is too large for FleetPress to work on.".into(),
            });
        }
        Ok(self
            .run_ok(&Sh::new("cat").path(real).build(), READ_TIMEOUT)
            .await?
            .stdout)
    }

    pub(super) async fn read_site_file(&self, path: &SitePath) -> AppResult<FileContent> {
        let real = self.real_file(path).await?;
        let content = self.cat(&real).await?;
        Ok(FileContent {
            path: path.as_str().to_owned(),
            sha256: sha256_hex(&content),
            content,
        })
    }

    pub(super) async fn write_site_file(
        &self,
        path: &SitePath,
        content: &str,
        expected_sha256: &str,
    ) -> AppResult<()> {
        if content.len() > MAX_FILE_BYTES {
            return Err(refused());
        }
        let real = self.real_file(path).await?;
        if sha256_hex(&self.cat(&real).await?) != expected_sha256 {
            return Err(AppError::Conflict {
                code: code::AI_VALIDATION_FAILED,
                message: "The file changed since it was read, so it was not saved.".into(),
            });
        }
        // Next to the file, then renamed over it: a half-written file is never live.
        let folder = real.parent().ok_or_else(refused)?;
        let temp = folder.join(&format!(".fleetpress-{}.tmp", uuid::Uuid::now_v7()))?;
        let command = Sh::new("cat")
            .write_to(&temp)
            .and(
                Sh::new("chmod")
                    .path_option("--reference", &real)
                    .path(&temp)
                    .quiet_errors()
                    .or(Sh::new("true"))
                    .group(),
            )
            .and(Sh::new("mv").flag("-f").path(&temp).path(&real))
            .build();
        let output = self
            .run_with_input(&command, content.as_bytes(), READ_TIMEOUT)
            .await?;
        if !output.succeeded() {
            let _ = self
                .run(&Sh::new("rm").flag("-f").path(&temp).build(), READ_TIMEOUT)
                .await;
            return Err(errors::command_failed(
                output.exit,
                &output.stdout,
                &output.stderr,
            ));
        }
        Ok(())
    }

    /// `php -l` on the code, in FleetPress's own folder. `None` when PHP is not on the PATH.
    pub(super) async fn lint_site_php(&self, code: &str) -> AppResult<Option<bool>> {
        let folder = fleetpress_dir().join("tmp")?;
        let file = folder.join(&format!("lint-{}.php", uuid::Uuid::now_v7()))?;
        let write = Sh::new("mkdir")
            .flag("-p")
            .path(&folder)
            .and(Sh::new("cat").write_to(&file))
            .build();
        self.run_with_input(&write, code.as_bytes(), READ_TIMEOUT)
            .await?
            .into_success()?;
        let lint = self
            .run(&Sh::new("php").flag("-l").path(&file).build(), READ_TIMEOUT)
            .await;
        let _ = self
            .run(&Sh::new("rm").flag("-f").path(&file).build(), READ_TIMEOUT)
            .await;
        let lint = lint?;
        Ok(match lint.exit {
            0 => Some(true),
            127 => None,
            _ => Some(false),
        })
    }

    /// The active SEO plugin and its meta keys for title and description.
    async fn seo_keys(&self) -> AppResult<(&'static str, &'static str, &'static str)> {
        for (slug, plugin, title, description) in [
            (
                "wordpress-seo",
                "yoast",
                "_yoast_wpseo_title",
                "_yoast_wpseo_metadesc",
            ),
            (
                "seo-by-rank-math",
                "rankmath",
                "rank_math_title",
                "rank_math_description",
            ),
        ] {
            let active = self
                .run(
                    &self.wp(|wp| wp.flag("plugin").flag("is-active").arg(slug)),
                    READ_TIMEOUT,
                )
                .await?;
            if active.succeeded() {
                return Ok((plugin, title, description));
            }
        }
        Err(AppError::Validation {
            code: code::AI_VALIDATION_FAILED,
            message: "No supported SEO plugin (Yoast SEO or Rank Math) is active on this site."
                .into(),
        })
    }

    async fn meta(&self, post_id: u64, key: &str) -> AppResult<String> {
        let id = post_id.to_string();
        let output = self
            .run(
                &self.wp(|wp| wp.flag("post").flag("meta").flag("get").arg(&id).arg(key)),
                READ_TIMEOUT,
            )
            .await?;
        // "Not set" is an empty value, not an error.
        Ok(output.stdout.trim_end_matches('\n').to_owned())
    }

    pub(super) async fn read_seo(&self, post_id: u64) -> AppResult<SeoMeta> {
        #[derive(serde::Deserialize)]
        struct Row {
            post_title: String,
            url: String,
        }
        let (plugin, title_key, description_key) = self.seo_keys().await?;
        let id = post_id.to_string();
        let list = self
            .run_ok(
                &self.wp(|wp| {
                    wp.flag("post")
                        .flag("list")
                        .option("--post__in", &id)
                        .flag("--post_type=any")
                        .flag("--post_status=any")
                        .flag("--fields=post_title,url")
                        .flag("--format=json")
                }),
                READ_TIMEOUT,
            )
            .await?;
        let rows: Vec<Row> = parse_json(&list.stdout)?;
        let row = rows
            .into_iter()
            .next()
            .ok_or(AppError::NotFound(crate::error::Entity::Site))?;
        Ok(SeoMeta {
            post_id,
            plugin: plugin.to_owned(),
            url: row.url,
            post_title: row.post_title,
            title: self.meta(post_id, title_key).await?,
            description: self.meta(post_id, description_key).await?,
        })
    }

    pub(super) async fn write_seo(
        &self,
        post_id: u64,
        field: SeoField,
        value: &str,
    ) -> AppResult<SeoMeta> {
        let (_, title_key, description_key) = self.seo_keys().await?;
        let key = match field {
            SeoField::Title => title_key,
            SeoField::Description => description_key,
        };
        let id = post_id.to_string();
        // The value goes on stdin: WP-CLI reads it from there when it is left out, so a
        // value starting with "-" can never be taken for an option.
        self.run_with_input(
            &self.wp(|wp| {
                wp.flag("post")
                    .flag("meta")
                    .flag("update")
                    .arg(&id)
                    .arg(key)
            }),
            value.as_bytes(),
            READ_TIMEOUT,
        )
        .await?
        .into_success()?;
        self.read_seo(post_id).await
    }
}
