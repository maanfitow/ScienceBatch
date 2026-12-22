use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::comments::{
    self, CommentAuthorKind, CommentThreadStatus, CreateCommentThreadInput,
};

use super::project::{canonical_root, reject_symlink_ancestors};
use super::{as_error, check_allowed_root, AutomationError, OperationContext, PublicDiagnostic};

fn required_non_empty_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, AutomationError> {
    let raw = args.get(key).and_then(Value::as_str).ok_or_else(|| {
        as_error(
            "usage.invalid_argument",
            format!("Missing string option '{key}'."),
            2,
        )
    })?;
    if raw.trim().is_empty() {
        return Err(as_error(
            "usage.invalid_argument",
            format!("Option '{key}' cannot be empty."),
            2,
        ));
    }
    Ok(raw)
}

fn optional_u32(args: &Value, key: &str) -> Result<Option<u32>, AutomationError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => {
            let num = value.as_u64().ok_or_else(|| {
                as_error(
                    "usage.invalid_argument",
                    format!("Option '{key}' must be a non-negative integer."),
                    2,
                )
            })?;
            let parsed = u32::try_from(num).map_err(|_| {
                as_error(
                    "usage.invalid_argument",
                    format!("Option '{key}' exceeds u32 range."),
                    2,
                )
            })?;
            Ok(Some(parsed))
        }
    }
}

fn parse_status(raw: &str) -> Result<CommentThreadStatus, AutomationError> {
    match raw {
        "open" => Ok(CommentThreadStatus::Open),
        "resolved" => Ok(CommentThreadStatus::Resolved),
        _ => Err(as_error(
            "usage.invalid_argument",
            "Status must be 'open' or 'resolved'.",
            2,
        )),
    }
}

fn parse_author_kind(raw: &str) -> Result<CommentAuthorKind, AutomationError> {
    match raw {
        "user" => Ok(CommentAuthorKind::User),
        "agent" => Ok(CommentAuthorKind::Agent),
        _ => Err(as_error(
            "usage.invalid_argument",
            "authorKind must be 'user' or 'agent'.",
            2,
        )),
    }
}

fn resolve_project_root(
    args: &Value,
    context: &OperationContext,
) -> Result<PathBuf, AutomationError> {
    let project_arg = required_non_empty_str(args, "project")?;
    let root = canonical_root(Path::new(project_arg))?;
    check_allowed_root(&root, context)?;
    Ok(root)
}

fn map_comments_error(error: String) -> AutomationError {
    if error.starts_with("comments.invalid_path:") {
        AutomationError::new("path.outside_project", error, 2)
    } else if error.starts_with("comments.not_found:") {
        AutomationError::new("comments.not_found", error, 2)
    } else if error.starts_with("comments.empty_body:")
        || error.starts_with("comments.empty_author:")
        || error.starts_with("comments.invalid_line:")
    {
        AutomationError::new("usage.invalid_argument", error, 2)
    } else {
        AutomationError::new("io.project_unavailable", error, 3)
    }
}

pub(super) fn list(
    args: &Value,
    context: &OperationContext,
) -> Result<(Value, Vec<PublicDiagnostic>), AutomationError> {
    let root = resolve_project_root(args, context)?;
    let file_filter = match args.get("file") {
        None | Some(Value::Null) => None,
        Some(Value::String(raw)) => {
            Some(comments::normalize_comment_file_path(raw).map_err(map_comments_error)?)
        }
        Some(_) => {
            return Err(as_error(
                "usage.invalid_argument",
                "Option 'file' must be a string.",
                2,
            ))
        }
    };
    let status_filter = match args.get("status") {
        None | Some(Value::Null) => None,
        Some(Value::String(raw)) => Some(parse_status(raw)?),
        Some(_) => {
            return Err(as_error(
                "usage.invalid_argument",
                "Option 'status' must be 'open' or 'resolved'.",
                2,
            ))
        }
    };

    let store = comments::list_comments(&root, file_filter.as_deref(), status_filter)
        .map_err(map_comments_error)?;
    Ok((
        json!({
            "project": root.to_string_lossy(),
            "schemaVersion": store.schema_version,
            "threads": store.threads,
        }),
        vec![],
    ))
}

pub(super) fn add(
    args: &Value,
    context: &OperationContext,
) -> Result<(Value, Vec<PublicDiagnostic>), AutomationError> {
    if !context.allow_write {
        return Err(AutomationError::new(
            "permission.write_required",
            "Adding review comments requires --allow-write.",
            2,
        ));
    }

    let root = resolve_project_root(args, context)?;
    let body = required_non_empty_str(args, "body")?;
    let author = match args.get("author") {
        None | Some(Value::Null) => "AI Assistant".to_string(),
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                "AI Assistant".to_string()
            } else {
                trimmed.to_string()
            }
        }
        Some(_) => {
            return Err(as_error(
                "usage.invalid_argument",
                "Option 'author' must be a string.",
                2,
            ))
        }
    };
    let author_kind = match args.get("authorKind") {
        None | Some(Value::Null) => CommentAuthorKind::Agent,
        Some(Value::String(raw)) => parse_author_kind(raw)?,
        Some(_) => {
            return Err(as_error(
                "usage.invalid_argument",
                "Option 'authorKind' must be 'user' or 'agent'.",
                2,
            ))
        }
    };

    let thread_id = match args.get("threadId") {
        None | Some(Value::Null) => None,
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err(as_error(
                    "usage.invalid_argument",
                    "Option 'threadId' cannot be empty.",
                    2,
                ));
            }
            Some(trimmed)
        }
        Some(_) => {
            return Err(as_error(
                "usage.invalid_argument",
                "Option 'threadId' must be a string.",
                2,
            ))
        }
    };

    if let Some(tid) = thread_id {
        for forbidden in [
            "file",
            "startLine",
            "endLine",
            "startColumn",
            "endColumn",
            "quote",
        ] {
            if args.get(forbidden).is_some_and(|v| !v.is_null()) {
                return Err(as_error(
                    "usage.invalid_argument",
                    format!("Option '{forbidden}' cannot be supplied when replying to 'threadId'."),
                    2,
                ));
            }
        }
        let thread = comments::reply_comment_thread(&root, tid, &author, author_kind, body)
            .map_err(map_comments_error)?;
        return Ok((
            json!({
                "project": root.to_string_lossy(),
                "mode": "reply",
                "thread": thread,
            }),
            vec![],
        ));
    }

    let file_raw = required_non_empty_str(args, "file")?;
    let normalized_file =
        comments::normalize_comment_file_path(file_raw).map_err(map_comments_error)?;
    let start_line = optional_u32(args, "startLine")?.ok_or_else(|| {
        as_error(
            "usage.invalid_argument",
            "Missing integer option 'startLine'.",
            2,
        )
    })?;
    if start_line == 0 {
        return Err(as_error(
            "usage.invalid_argument",
            "Option 'startLine' must be >= 1.",
            2,
        ));
    }
    let end_line = optional_u32(args, "endLine")?;
    if let Some(end) = end_line {
        if end < start_line {
            return Err(as_error(
                "usage.invalid_argument",
                "Option 'endLine' must be >= 'startLine'.",
                2,
            ));
        }
    }
    let start_column = optional_u32(args, "startColumn")?;
    let end_column = optional_u32(args, "endColumn")?;
    let quote = match args.get("quote") {
        None | Some(Value::Null) => None,
        Some(Value::String(raw)) => Some(raw.clone()),
        Some(_) => {
            return Err(as_error(
                "usage.invalid_argument",
                "Option 'quote' must be a string.",
                2,
            ))
        }
    };

    let target = root.join(&normalized_file);
    reject_symlink_ancestors(&root, &target)?;
    if let Ok(meta) = fs::symlink_metadata(&target) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(as_error(
                "path.symlink_rejected",
                "Comment target must be a regular project file.",
                2,
            ));
        }
    }

    let thread = comments::add_comment_thread(
        &root,
        CreateCommentThreadInput {
            file_path: normalized_file,
            start_line,
            end_line,
            start_column,
            end_column,
            quote,
            content_override: None,
            author,
            author_kind,
            body: body.to_string(),
        },
    )
    .map_err(map_comments_error)?;

    Ok((
        json!({
            "project": root.to_string_lossy(),
            "mode": "create",
            "thread": thread,
        }),
        vec![],
    ))
}

pub(super) fn resolve(
    args: &Value,
    context: &OperationContext,
) -> Result<(Value, Vec<PublicDiagnostic>), AutomationError> {
    if !context.allow_write {
        return Err(AutomationError::new(
            "permission.write_required",
            "Updating review comment status requires --allow-write.",
            2,
        ));
    }

    let root = resolve_project_root(args, context)?;
    let thread_id = required_non_empty_str(args, "threadId")?.trim();
    let status = match args.get("status") {
        None | Some(Value::Null) => CommentThreadStatus::Resolved,
        Some(Value::String(raw)) => parse_status(raw)?,
        Some(_) => {
            return Err(as_error(
                "usage.invalid_argument",
                "Option 'status' must be 'open' or 'resolved'.",
                2,
            ))
        }
    };

    let thread =
        comments::set_comment_thread_status(&root, thread_id, status).map_err(map_comments_error)?;
    Ok((
        json!({
            "project": root.to_string_lossy(),
            "thread": thread,
        }),
        vec![],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

    fn temp_project() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sciencebatch-automation-comments-{}-{}",
            std::process::id(),
            TEST_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("main.tex"), "Line 1\nLine 2\nLine 3\n").unwrap();
        dir
    }

    #[test]
    fn comments_list_works_read_only_without_creating_dir() {
        let root = temp_project();
        let ctx = OperationContext {
            allow_write: false,
            ..OperationContext::default()
        };
        let (data, _) = list(&json!({"project": root}), &ctx).unwrap();
        assert_eq!(data["schemaVersion"], 1);
        assert_eq!(data["threads"].as_array().unwrap().len(), 0);
        assert!(!root.join(".sciencebatch").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn comments_add_and_resolve_enforce_write_permission() {
        let root = temp_project();
        let ro_ctx = OperationContext {
            allow_write: false,
            ..OperationContext::default()
        };
        let add_err = add(
            &json!({"project": root, "file": "main.tex", "startLine": 1, "body": "Check"}),
            &ro_ctx,
        )
        .unwrap_err();
        assert_eq!(add_err.code, "permission.write_required");
        assert_eq!(add_err.exit_code, 2);

        let resolve_err = resolve(
            &json!({"project": root, "threadId": "thr_1"}),
            &ro_ctx,
        )
        .unwrap_err();
        assert_eq!(resolve_err.code, "permission.write_required");
        assert_eq!(resolve_err.exit_code, 2);

        let rw_ctx = OperationContext {
            allow_write: true,
            ..OperationContext::default()
        };
        let (created, _) = add(
            &json!({
                "project": root,
                "file": "main.tex",
                "startLine": 2,
                "body": "Needs citation."
            }),
            &rw_ctx,
        )
        .unwrap();
        assert_eq!(created["mode"], "create");
        let thread_id = created["thread"]["id"].as_str().unwrap().to_string();
        assert_eq!(created["thread"]["messages"][0]["author"], "AI Assistant");
        assert_eq!(created["thread"]["messages"][0]["authorKind"], "agent");

        // Reply rejects file/startLine conflicts.
        let conflict_err = add(
            &json!({
                "project": root,
                "threadId": thread_id,
                "file": "main.tex",
                "body": "Conflicting args"
            }),
            &rw_ctx,
        )
        .unwrap_err();
        assert_eq!(conflict_err.code, "usage.invalid_argument");

        let (replied, _) = add(
            &json!({
                "project": root,
                "threadId": thread_id,
                "author": "Reviewer",
                "authorKind": "user",
                "body": "Will fix."
            }),
            &rw_ctx,
        )
        .unwrap();
        assert_eq!(replied["mode"], "reply");
        assert_eq!(replied["thread"]["messages"].as_array().unwrap().len(), 2);

        let (resolved, _) = resolve(
            &json!({
                "project": root,
                "threadId": thread_id
            }),
            &rw_ctx,
        )
        .unwrap();
        assert_eq!(resolved["thread"]["status"], "resolved");

        let (reopened, _) = resolve(
            &json!({
                "project": root,
                "threadId": thread_id,
                "status": "open"
            }),
            &rw_ctx,
        )
        .unwrap();
        assert_eq!(reopened["thread"]["status"], "open");

        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn comments_add_rejects_symlink_target_file() {
        let root = temp_project();
        let outside = temp_project();
        std::os::unix::fs::symlink(outside.join("main.tex"), root.join("link.tex")).unwrap();
        let rw_ctx = OperationContext {
            allow_write: true,
            ..OperationContext::default()
        };
        let err = add(
            &json!({
                "project": root,
                "file": "link.tex",
                "startLine": 1,
                "body": "Should fail"
            }),
            &rw_ctx,
        )
        .unwrap_err();
        assert_eq!(err.code, "path.symlink_rejected");
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(outside);
    }
}
