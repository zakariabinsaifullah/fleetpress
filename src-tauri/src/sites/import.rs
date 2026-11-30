//! Bulk import of sites from CSV text (optional feature).
//!
//! Columns: `name,url,mode,ssh_host,ssh_user,ssh_port,wp_path`. The first three are
//! required; a header row names the columns, in any order. Good rows are imported and bad
//! rows are reported by line number, so one mistake does not block the rest.

use serde::Serialize;

use super::{CreateSite, create};
use crate::db::Db;
use crate::error::{AppError, AppResult, code};
use crate::transport::ConnectionMode;

const MAX_CSV_BYTES: usize = 1024 * 1024;
const MAX_ROWS: usize = 1000;
const REQUIRED_COLUMNS: [&str; 3] = ["name", "url", "mode"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRowError {
    /// Line in the file where the row starts (the header is line 1).
    pub line: usize,
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub imported: usize,
    pub errors: Vec<ImportRowError>,
}

fn file_error(code: &'static str, message: impl Into<String>) -> AppError {
    AppError::Validation {
        code,
        message: message.into(),
    }
}

/// One CSV record and the line it started on.
type Record = (usize, Vec<String>);

/// Splits CSV text into records. Handles quoted fields, doubled quotes, commas and line
/// breaks inside quotes, CRLF line endings and a leading byte-order mark. Skips blank lines.
fn parse_csv(text: &str) -> AppResult<Vec<Record>> {
    let mut records: Vec<Record> = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut line = 1;
    let mut record_line = 1;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();

    let mut finish_record = |fields: &mut Vec<String>, field: &mut String, record_line: usize| {
        fields.push(std::mem::take(field).trim().to_owned());
        let is_blank = fields.iter().all(String::is_empty);
        let record = std::mem::take(fields);
        if !is_blank {
            records.push((record_line, record));
        }
    };

    while let Some(c) = chars.next() {
        match c {
            '"' if in_quotes && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' if in_quotes => in_quotes = false,
            '"' if field.trim().is_empty() => {
                field.clear();
                in_quotes = true;
            }
            ',' if !in_quotes => fields.push(std::mem::take(&mut field).trim().to_owned()),
            '\r' if !in_quotes => {}
            '\n' if !in_quotes => {
                finish_record(&mut fields, &mut field, record_line);
                line += 1;
                record_line = line;
            }
            '\n' => {
                line += 1;
                field.push(c);
            }
            other => field.push(other),
        }
    }
    if in_quotes {
        return Err(file_error(
            code::CSV_INVALID,
            format!("The row starting on line {record_line} has a quote that is never closed."),
        ));
    }
    finish_record(&mut fields, &mut field, record_line);
    Ok(records)
}

/// Where each known column is in the header row.
struct Columns {
    name: usize,
    url: usize,
    mode: usize,
    ssh_host: Option<usize>,
    ssh_user: Option<usize>,
    ssh_port: Option<usize>,
    wp_path: Option<usize>,
}

impl Columns {
    fn from_header(header: &[String]) -> AppResult<Self> {
        let position = |wanted: &str| {
            header
                .iter()
                .position(|title| title.to_lowercase() == wanted)
        };
        let required = |wanted: &str| {
            position(wanted).ok_or_else(|| {
                file_error(
                    code::CSV_MISSING_COLUMNS,
                    format!(
                        "The first line must name the columns, including: {}.",
                        REQUIRED_COLUMNS.join(", ")
                    ),
                )
            })
        };
        Ok(Self {
            name: required("name")?,
            url: required("url")?,
            mode: required("mode")?,
            ssh_host: position("ssh_host"),
            ssh_user: position("ssh_user"),
            ssh_port: position("ssh_port"),
            wp_path: position("wp_path"),
        })
    }
}

fn row_to_site(columns: &Columns, row: &[String]) -> AppResult<CreateSite> {
    let cell = |index: usize| row.get(index).map(String::as_str).unwrap_or_default();
    let optional = |index: Option<usize>| {
        index
            .map(cell)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };

    let connection_mode = match cell(columns.mode).to_lowercase().as_str() {
        "ssh" => ConnectionMode::Ssh,
        "plugin" | "connector" => ConnectionMode::Connector,
        _ => {
            return Err(file_error(
                code::INVALID_CONNECTION_MODE,
                "The mode must be \"ssh\" or \"plugin\".",
            ));
        }
    };
    let ssh_port = match optional(columns.ssh_port) {
        None => None,
        Some(text) => Some(text.parse::<u16>().map_err(|_| {
            file_error(
                code::INVALID_SSH_PORT,
                "Enter a port number from 1 to 65535. Most servers use 22.",
            )
        })?),
    };

    Ok(CreateSite {
        name: cell(columns.name).to_owned(),
        url: cell(columns.url).to_owned(),
        connection_mode,
        tags: Vec::new(),
        notes: String::new(),
        ssh_host: optional(columns.ssh_host),
        ssh_port,
        ssh_user: optional(columns.ssh_user),
        wp_path: optional(columns.wp_path),
    })
}

/// Imports every good row and reports the bad ones. Imported sites start as `pending`.
pub async fn import_csv(db: &Db, text: &str) -> AppResult<ImportReport> {
    if text.len() > MAX_CSV_BYTES {
        return Err(file_error(
            code::CSV_TOO_LARGE,
            "This file is too large. Import up to 1,000 sites at a time.",
        ));
    }
    let records = parse_csv(text)?;
    let Some(((_, header), rows)) = records.split_first() else {
        return Err(file_error(code::CSV_MISSING_COLUMNS, "The file is empty."));
    };
    let columns = Columns::from_header(header)?;
    if rows.len() > MAX_ROWS {
        return Err(file_error(
            code::CSV_TOO_LARGE,
            "This file is too large. Import up to 1,000 sites at a time.",
        ));
    }

    let mut report = ImportReport {
        imported: 0,
        errors: Vec::new(),
    };
    for (line, row) in rows {
        let outcome = match row_to_site(&columns, row) {
            Ok(site) => create(db, site).await.map(|_| ()),
            Err(error) => Err(error),
        };
        match outcome {
            Ok(()) => report.imported += 1,
            // Something is wrong with this row: report it and carry on.
            Err(error @ (AppError::Validation { .. } | AppError::Conflict { .. })) => {
                report.errors.push(ImportRowError {
                    line: *line,
                    code: error.code(),
                    message: error.to_string(),
                });
            }
            // Something is wrong with the app itself: stop.
            Err(error) => return Err(error),
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::sites;

    fn fields(record: &Record) -> Vec<&str> {
        record.1.iter().map(String::as_str).collect()
    }

    #[test]
    fn parses_plain_quoted_and_multiline_fields() {
        let text = "\u{feff}name,url,mode\r\n\"Shop, Main\",example.com,ssh\r\n\r\n\"He said \"\"hi\"\"\",b.com,plugin\n\"two\nlines\",c.com,ssh";
        let records = parse_csv(text).expect("parse");

        assert_eq!(records.len(), 4);
        assert_eq!(
            (records[0].0, fields(&records[0])),
            (1, vec!["name", "url", "mode"])
        );
        assert_eq!(
            (records[1].0, fields(&records[1])),
            (2, vec!["Shop, Main", "example.com", "ssh"])
        );
        assert_eq!(
            (records[2].0, fields(&records[2])),
            (4, vec!["He said \"hi\"", "b.com", "plugin"]),
            "blank line 3 is skipped"
        );
        assert_eq!(
            (records[3].0, fields(&records[3])),
            (5, vec!["two\nlines", "c.com", "ssh"])
        );
    }

    #[test]
    fn an_unclosed_quote_is_reported_with_its_line() {
        let error = parse_csv("name,url,mode\nA,a.com,ssh\n\"B,b.com,ssh\n").expect_err("unclosed");
        assert_eq!(error.code(), "csv_invalid");
        assert!(error.to_string().contains("line 3"), "{error}");
    }

    #[tokio::test]
    async fn imports_the_good_rows_and_reports_the_bad_one_by_line_number() {
        let db = Db::in_memory().await.expect("db");
        let csv = "name,url,mode,ssh_host,ssh_user,ssh_port,wp_path\n\
                   Alpha,alpha.example,ssh,ssh.alpha.example,fleet,2222,~/public_html\n\
                   Broken,not a url,ssh,,,,\n\
                   Beta,https://beta.example/,plugin,,,,\n";

        let report = import_csv(&db, csv).await.expect("import");
        assert_eq!(report.imported, 2);
        assert_eq!(report.errors.len(), 1);
        assert_eq!(
            (report.errors[0].line, report.errors[0].code),
            (3, "invalid_site_url")
        );

        let imported = sites::list(&db).await.expect("list");
        let summary: Vec<(&str, &str, ConnectionMode, sites::ConnectionStatus)> = imported
            .iter()
            .map(|site| {
                (
                    site.name.as_str(),
                    site.url.as_str(),
                    site.connection_mode,
                    site.connection_status,
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                (
                    "Alpha",
                    "https://alpha.example",
                    ConnectionMode::Ssh,
                    sites::ConnectionStatus::Pending
                ),
                (
                    "Beta",
                    "https://beta.example",
                    ConnectionMode::Connector,
                    sites::ConnectionStatus::Pending
                ),
            ]
        );
        let alpha = &imported[0];
        assert_eq!(
            (
                alpha.ssh_host.as_deref(),
                alpha.ssh_user.as_deref(),
                alpha.ssh_port,
                alpha.wp_path.as_deref()
            ),
            (
                Some("ssh.alpha.example"),
                Some("fleet"),
                2222,
                Some("~/public_html")
            )
        );
    }

    #[tokio::test]
    async fn reports_each_kind_of_bad_row() {
        let db = Db::in_memory().await.expect("db");
        let csv = "URL,Name,Mode,ssh_port\n\
                   one.example,One,ssh,22\n\
                   one.example,One again,plugin,\n\
                   two.example,,ssh,\n\
                   three.example,Three,ftp,\n\
                   four.example,Four,ssh,99999\n\
                   http://five.example,Five,plugin,\n";

        let report = import_csv(&db, csv).await.expect("import");
        assert_eq!(
            report.imported, 1,
            "columns may be in any order and any letter case"
        );
        let problems: Vec<(usize, &str)> = report
            .errors
            .iter()
            .map(|error| (error.line, error.code))
            .collect();
        assert_eq!(
            problems,
            [
                (3, "duplicate_site_url"),
                (4, "invalid_site_name"),
                (5, "invalid_connection_mode"),
                (6, "invalid_ssh_port"),
                (7, "connector_needs_https"),
            ]
        );
    }

    #[tokio::test]
    async fn rejects_a_file_without_the_required_columns_or_with_nothing_in_it() {
        let db = Db::in_memory().await.expect("db");
        assert_eq!(
            import_csv(&db, "name,address\nA,a.com\n")
                .await
                .expect_err("columns")
                .code(),
            "csv_missing_columns"
        );
        assert_eq!(
            import_csv(&db, "  \n\n").await.expect_err("empty").code(),
            "csv_missing_columns"
        );
        assert_eq!(
            import_csv(&db, &"x".repeat(MAX_CSV_BYTES + 1))
                .await
                .expect_err("large")
                .code(),
            "csv_too_large"
        );

        let only_header = import_csv(&db, "name,url,mode\n")
            .await
            .expect("header only");
        assert_eq!(
            only_header,
            ImportReport {
                imported: 0,
                errors: vec![]
            }
        );
    }
}
