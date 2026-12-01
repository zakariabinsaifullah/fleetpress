//! The four safety gates every AI write must pass (Phase 8.5).
//!
//! 1. The session has a plan the **user approved**, and this write is one of its steps.
//! 2. The target is in scope and not on the deny list ([`super::paths`]).
//! 3. A **backup** of the target was taken in this session.
//! 4. **Validation**: PHP is syntax-checked (SSH: `php -l`; connector: refused unless the
//!    rescue helper is available, and the plugin checks syntax itself), and the size change
//!    is reasonable.
//!
//! Nothing a site returns can pass a gate: approval comes only from the user's click in
//! the app, never from tool output or model text.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::paths::{self, SitePath};
use crate::error::{AppError, AppResult, code};
use crate::transport::ConnectionMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Low,
    Medium,
    High,
}

/// The tools that change something on the site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WriteTool {
    EditFile,
    SeoMetaWrite,
    ClearCaches,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanStep {
    pub id: String,
    /// One plain-language line, shown to the user.
    pub title: String,
    pub tool: WriteTool,
    /// A file path for `edit_file`, `seo:<post id>:<field>` for `seo_meta_write`, `""` for caches.
    #[serde(default)]
    pub target: String,
    pub risk: Risk,
    #[serde(default)]
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub summary: String,
    pub steps: Vec<PlanStep>,
}

pub const MAX_STEPS: usize = 20;

impl Plan {
    /// A plan as proposed by the model: every step must be well-formed and in scope
    /// before the user is even asked.
    pub fn validated(self) -> AppResult<Self> {
        if self.steps.is_empty() || self.steps.len() > MAX_STEPS {
            return Err(refused(
                code::AI_PLAN_INVALID,
                format!("A plan needs 1 to {MAX_STEPS} steps."),
            ));
        }
        let mut ids = HashSet::new();
        for step in &self.steps {
            if step.id.trim().is_empty() || !ids.insert(step.id.as_str()) {
                return Err(refused(
                    code::AI_PLAN_INVALID,
                    "Each plan step needs its own id.",
                ));
            }
            match step.tool {
                WriteTool::EditFile => {
                    paths::check_editable(&step.target)?;
                }
                WriteTool::SeoMetaWrite => {
                    SeoTarget::parse(&step.target)?;
                }
                WriteTool::ClearCaches => {}
            }
        }
        Ok(self)
    }
}

/// `seo:<post id>:<field>` - one SEO field of one post or page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeoTarget {
    pub post_id: u64,
    pub field: SeoField,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeoField {
    Title,
    Description,
}

impl SeoTarget {
    pub fn parse(target: &str) -> AppResult<Self> {
        let bad = || {
            refused(
                code::AI_PATH_REFUSED,
                "An SEO change must name a post and a field, such as seo:42:description.",
            )
        };
        let mut parts = target.split(':');
        let (Some("seo"), Some(id), Some(field), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(bad());
        };
        let post_id = id
            .parse::<u64>()
            .ok()
            .filter(|id| *id > 0)
            .ok_or_else(bad)?;
        let field = match field {
            "title" => SeoField::Title,
            "description" => SeoField::Description,
            _ => return Err(bad()),
        };
        Ok(Self { post_id, field })
    }

    pub fn key(&self) -> String {
        let field = match self.field {
            SeoField::Title => "title",
            SeoField::Description => "description",
        };
        format!("seo:{}:{field}", self.post_id)
    }
}

fn refused(code: &'static str, message: impl Into<String>) -> AppError {
    AppError::Validation {
        code,
        message: message.into(),
    }
}

/// What the session knows when a write is asked for.
#[derive(Debug, Clone)]
pub struct SessionFacts<'a> {
    pub plan: Option<&'a Plan>,
    /// Set only by the user's "Approve" click in the app.
    pub approved: bool,
    /// Targets backed up in this session (file paths and `seo:` keys).
    pub backed_up: &'a HashSet<String>,
    pub mode: ConnectionMode,
    /// The connector's rescue helper is installed and current.
    pub rescue_available: bool,
}

/// One write the model asked for.
#[derive(Debug, Clone)]
pub struct WriteRequest<'a> {
    pub step_id: &'a str,
    pub tool: WriteTool,
    pub target: &'a str,
    /// Size of what is there now and of what would replace it (edits only).
    pub old_size: usize,
    pub new_size: usize,
    /// SSH mode: the result of `php -l` on the new content. `None` if not checked.
    pub php_valid: Option<bool>,
}

/// What a write is allowed to touch once all gates pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cleared {
    File(SitePath),
    Seo(SeoTarget),
    Caches,
}

/// Runs the four gates. The first one that fails says why.
pub fn check_write(facts: &SessionFacts<'_>, request: &WriteRequest<'_>) -> AppResult<Cleared> {
    // Gate 1: an approved plan with this exact step.
    let Some(plan) = facts.plan.filter(|_| facts.approved) else {
        return Err(refused(
            code::AI_NOT_APPROVED,
            "Nothing can change before you approve the plan.",
        ));
    };
    let Some(step) = plan.steps.iter().find(|step| step.id == request.step_id) else {
        return Err(refused(
            code::AI_NOT_APPROVED,
            "That change is not one of the steps you approved.",
        ));
    };
    if step.tool != request.tool || step.target != request.target {
        return Err(refused(
            code::AI_NOT_APPROVED,
            "That change does not match the approved step.",
        ));
    }

    // Gate 2: scope and deny list.
    let cleared = match request.tool {
        WriteTool::EditFile => Cleared::File(paths::check_editable(request.target)?),
        WriteTool::SeoMetaWrite => Cleared::Seo(SeoTarget::parse(request.target)?),
        WriteTool::ClearCaches => return Ok(Cleared::Caches),
    };

    // Gate 3: a backup from this session.
    let key = match &cleared {
        Cleared::File(path) => path.as_str().to_owned(),
        Cleared::Seo(seo) => seo.key(),
        Cleared::Caches => String::new(),
    };
    if !facts.backed_up.contains(&key) {
        return Err(refused(
            code::AI_NO_BACKUP,
            "There is no backup of this from this session, so it was not changed.",
        ));
    }

    // Gate 4: validation.
    if let Cleared::File(path) = &cleared {
        if path.is_php() {
            match facts.mode {
                ConnectionMode::Ssh if request.php_valid != Some(true) => {
                    return Err(refused(
                        code::AI_VALIDATION_FAILED,
                        "The new PHP code has a syntax error, so it was not saved.",
                    ));
                }
                ConnectionMode::Connector if !facts.rescue_available => {
                    return Err(refused(
                        code::AI_VALIDATION_FAILED,
                        "PHP files are only changed through the plugin when its rescue helper is working.",
                    ));
                }
                _ => {}
            }
        }
        if !reasonable_size(request.old_size, request.new_size) {
            return Err(refused(
                code::AI_VALIDATION_FAILED,
                "The change would make the file much smaller or larger than before, so it was not saved.",
            ));
        }
    }
    Ok(cleared)
}

/// An edit that shrinks a file to under half (when it was bigger than 2 KB) or makes it
/// more than four times larger is more likely a mistake than an optimisation.
fn reasonable_size(old: usize, new: usize) -> bool {
    if new == 0 && old > 0 {
        return false;
    }
    let too_small = old > 2048 && new < old / 2;
    let too_big = new > old.saturating_mul(4) + 16 * 1024;
    !too_small && !too_big
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> Plan {
        Plan {
            summary: "Make the theme lighter".into(),
            steps: vec![
                PlanStep {
                    id: "s1".into(),
                    title: "Defer a script".into(),
                    tool: WriteTool::EditFile,
                    target: "wp-content/themes/t/functions.php".into(),
                    risk: Risk::Medium,
                    why: String::new(),
                },
                PlanStep {
                    id: "s2".into(),
                    title: "Write a description".into(),
                    tool: WriteTool::SeoMetaWrite,
                    target: "seo:42:description".into(),
                    risk: Risk::Low,
                    why: String::new(),
                },
            ],
        }
    }

    fn edit(step: &str, target: &'static str) -> WriteRequest<'static> {
        WriteRequest {
            step_id: if step == "s1" { "s1" } else { "s9" },
            tool: WriteTool::EditFile,
            target,
            old_size: 4000,
            new_size: 4100,
            php_valid: Some(true),
        }
    }

    const TARGET: &str = "wp-content/themes/t/functions.php";

    fn facts<'a>(plan: &'a Plan, backed_up: &'a HashSet<String>) -> SessionFacts<'a> {
        SessionFacts {
            plan: Some(plan),
            approved: true,
            backed_up,
            mode: ConnectionMode::Ssh,
            rescue_available: true,
        }
    }

    #[test]
    fn a_write_that_passes_every_gate_is_cleared() {
        let plan = plan();
        let backed_up = HashSet::from([TARGET.to_owned()]);
        assert_eq!(
            check_write(&facts(&plan, &backed_up), &edit("s1", TARGET)).expect("cleared"),
            Cleared::File(paths::check(TARGET).expect("path"))
        );
    }

    #[test]
    fn gate_1_refuses_without_approval_or_outside_the_plan() {
        let plan = plan();
        let backed_up = HashSet::from([TARGET.to_owned()]);
        let mut unapproved = facts(&plan, &backed_up);
        unapproved.approved = false;
        assert_eq!(
            check_write(&unapproved, &edit("s1", TARGET))
                .expect_err("x")
                .code(),
            "ai_not_approved"
        );
        let no_plan = SessionFacts {
            plan: None,
            ..facts(&plan, &backed_up)
        };
        assert_eq!(
            check_write(&no_plan, &edit("s1", TARGET))
                .expect_err("x")
                .code(),
            "ai_not_approved"
        );
        assert_eq!(
            check_write(&facts(&plan, &backed_up), &edit("s9", TARGET))
                .expect_err("x")
                .code(),
            "ai_not_approved",
            "not a step in the plan"
        );
        assert_eq!(
            check_write(
                &facts(&plan, &backed_up),
                &edit("s1", "wp-content/themes/t/header.php")
            )
            .expect_err("x")
            .code(),
            "ai_not_approved",
            "a different file than the approved step"
        );
    }

    #[test]
    fn gate_2_refuses_a_target_outside_the_scope_even_if_a_step_names_it() {
        let mut plan = plan();
        plan.steps[0].target = "../wp-config.php".into();
        let backed_up = HashSet::from(["../wp-config.php".to_owned()]);
        assert_eq!(
            check_write(&facts(&plan, &backed_up), &edit("s1", "../wp-config.php"))
                .expect_err("x")
                .code(),
            "ai_path_refused"
        );
    }

    #[test]
    fn gate_3_refuses_without_a_backup_from_this_session() {
        let plan = plan();
        let none = HashSet::new();
        assert_eq!(
            check_write(&facts(&plan, &none), &edit("s1", TARGET))
                .expect_err("x")
                .code(),
            "ai_no_backup"
        );
    }

    #[test]
    fn gate_4_refuses_broken_php_risky_connector_php_and_odd_sizes() {
        let plan = plan();
        let backed_up = HashSet::from([TARGET.to_owned()]);
        let mut broken = edit("s1", TARGET);
        broken.php_valid = Some(false);
        assert_eq!(
            check_write(&facts(&plan, &backed_up), &broken)
                .expect_err("x")
                .code(),
            "ai_validation_failed"
        );
        let mut unchecked = edit("s1", TARGET);
        unchecked.php_valid = None;
        assert_eq!(
            check_write(&facts(&plan, &backed_up), &unchecked)
                .expect_err("x")
                .code(),
            "ai_validation_failed"
        );

        let no_rescue = SessionFacts {
            mode: ConnectionMode::Connector,
            rescue_available: false,
            ..facts(&plan, &backed_up)
        };
        assert_eq!(
            check_write(&no_rescue, &edit("s1", TARGET))
                .expect_err("x")
                .code(),
            "ai_validation_failed"
        );

        let mut emptied = edit("s1", TARGET);
        emptied.new_size = 10;
        assert_eq!(
            check_write(&facts(&plan, &backed_up), &emptied)
                .expect_err("x")
                .code(),
            "ai_validation_failed"
        );
    }

    #[test]
    fn plans_are_checked_before_the_user_sees_them() {
        assert!(plan().validated().is_ok());
        let mut outside = plan();
        outside.steps[0].target = "wp-config.php".into();
        assert_eq!(
            outside.validated().expect_err("x").code(),
            "ai_path_refused"
        );
        let mut twice = plan();
        twice.steps[1].id = "s1".into();
        assert_eq!(twice.validated().expect_err("x").code(), "ai_plan_invalid");
        assert_eq!(
            SeoTarget::parse("seo:0:title").expect_err("x").code(),
            "ai_path_refused"
        );
        assert_eq!(
            SeoTarget::parse("seo:42:description").expect("ok").key(),
            "seo:42:description"
        );
    }
}
