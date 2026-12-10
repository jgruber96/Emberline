//! What a check has to say beyond its numbers.
//!
//! Every report in this crate carries a list of [`Notice`]s. A report with a
//! [`Severity::Problem`] describes a job that cannot be engraved as it
//! stands; one with only warnings and notes can be, and says what to look
//! at first.

use serde::Serialize;

/// How much a [`Notice`] matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Worth knowing. Nothing has to be done.
    Note,
    /// The result is likely to be spoiled unless something is done.
    Warning,
    /// The job cannot be engraved as described.
    Problem,
}

impl Severity {
    /// A short name for messages and lists.
    pub const fn label(self) -> &'static str {
        match self {
            Severity::Note => "note",
            Severity::Warning => "warning",
            Severity::Problem => "problem",
        }
    }
}

/// One thing a check found, in words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Notice {
    /// How much it matters.
    pub severity: Severity,
    /// A name for this kind of notice that does not change with its
    /// wording, such as `wrap_over_limit`, for code that acts on it.
    pub code: &'static str,
    /// What was found and what to do about it: one or two plain sentences.
    pub message: String,
}

impl Notice {
    /// Something worth knowing.
    pub fn note(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(Severity::Note, code, message)
    }

    /// Something likely to spoil the result.
    pub fn warning(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, code, message)
    }

    /// Something that stops the job.
    pub fn problem(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(Severity::Problem, code, message)
    }

    fn new(severity: Severity, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            severity,
            code,
            message: message.into(),
        }
    }
}

/// The gravest severity among `notices`, or `None` if there are none.
pub fn worst(notices: &[Notice]) -> Option<Severity> {
    notices.iter().map(|notice| notice.severity).max()
}

/// Whether none of `notices` is a [`Severity::Problem`].
pub fn no_problems(notices: &[Notice]) -> bool {
    worst(notices) != Some(Severity::Problem)
}

/// Whether one of `notices` has this `code`.
pub fn has(notices: &[Notice], code: &str) -> bool {
    notices.iter().any(|notice| notice.code == code)
}

/// The notices that stop a job, as one error: what a caller returns when it
/// was asked to go ahead with a job whose check found problems. `what` names
/// the thing checked, such as `rotary setup`.
///
/// Returns `Ok(())` when there is no problem among them.
pub fn refuse_problems(what: &str, notices: &[Notice]) -> ember_core::Result<()> {
    let mut problems = ember_core::Problems::new();
    for notice in notices {
        if notice.severity == Severity::Problem {
            problems.add(notice.code, notice.message.clone());
        }
    }
    problems.finish(what)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_worst_notice_decides() {
        assert_eq!(worst(&[]), None);
        assert!(no_problems(&[]));
        let notices = [
            Notice::note("a", "worth knowing"),
            Notice::warning("b", "look at this"),
        ];
        assert_eq!(worst(&notices), Some(Severity::Warning));
        assert!(no_problems(&notices));
        assert!(has(&notices, "b"));
        assert!(!has(&notices, "c"));
        let stopped = [
            Notice::problem("c", "does not fit"),
            Notice::note("a", "worth knowing"),
        ];
        assert_eq!(worst(&stopped), Some(Severity::Problem));
        assert!(!no_problems(&stopped));
    }

    #[test]
    fn problems_become_one_error_that_lists_them() {
        let notices = [
            Notice::warning("wrap_over_limit", "wraps 45 percent"),
            Notice::problem("handle_overlap", "reaches the handle"),
            Notice::problem("wraps_onto_itself", "goes all the way round"),
        ];
        let error = refuse_problems("rotary setup", &notices).unwrap_err();
        assert_eq!(error.kind(), ember_core::ErrorKind::Invalid);
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["handle_overlap", "wraps_onto_itself"]);
        assert!(
            error
                .to_string()
                .starts_with("invalid rotary setup: handle_overlap: reaches the handle"),
            "{error}"
        );
        refuse_problems("rotary setup", &notices[..1]).unwrap();
    }

    #[test]
    fn a_notice_serializes_with_its_severity_and_code() {
        let notice = Notice::warning("focus_exceeds", "the focus drifts by 3 mm");
        assert_eq!(
            serde_json::to_value(&notice).unwrap(),
            serde_json::json!({
                "severity": "warning",
                "code": "focus_exceeds",
                "message": "the focus drifts by 3 mm"
            })
        );
        assert_eq!(Severity::Problem.label(), "problem");
        assert!(Severity::Note < Severity::Warning && Severity::Warning < Severity::Problem);
    }
}
