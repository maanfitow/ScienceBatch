use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;
use tauri::{command, AppHandle, Emitter};
use tokio::process::Command;

use crate::comments::{
    self, CommentAuthorKind, CommentThread, CommentThreadStatus, CommentsStore,
    CreateCommentThreadInput,
};

pub const PROJECT_COMMENTS_CHANGED_EVENT: &str = "project-comments-changed";

const GIT_CONFIG_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCommentsChangedPayload {
    pub project_root: String,
}

pub(crate) fn emit_comments_changed(app: &AppHandle, project_root: &str) {
    let _ = app.emit(
        PROJECT_COMMENTS_CHANGED_EVENT,
        ProjectCommentsChangedPayload {
            project_root: project_root.to_string(),
        },
    );
}

async fn read_git_user_name(project_dir: Option<&Path>, global: bool) -> Option<String> {
    let mut command = Command::new("git");
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C");
    crate::automation::configure_background_command(&mut command);

    if global {
        command.args(["config", "--global", "--get", "user.name"]);
    } else if let Some(dir) = project_dir {
        command.current_dir(dir).args(["config", "--get", "user.name"]);
    } else {
        return None;
    }

    let output = tokio::time::timeout(GIT_CONFIG_TIMEOUT, command.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!name.is_empty()).then_some(name)
}

async fn resolve_default_comment_author(project_root: Option<&str>) -> String {
    if let Ok(name) = std::env::var("GIT_AUTHOR_NAME") {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }

    if let Some(root) = project_root.map(str::trim).filter(|s| !s.is_empty()) {
        let root_path = Path::new(root);
        if root_path.is_dir() {
            if let Some(name) = read_git_user_name(Some(root_path), false).await {
                return name;
            }
        }
    }

    if let Some(name) = read_git_user_name(None, true).await {
        return name;
    }

    for env_key in ["USER", "USERNAME"] {
        if let Ok(name) = std::env::var(env_key) {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }

    "Author".to_string()
}

async fn resolve_author_or_default(
    author: Option<String>,
    project_root: &str,
) -> String {
    if let Some(explicit) = author {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    resolve_default_comment_author(Some(project_root)).await
}

#[command]
pub async fn get_default_comment_author(project_root: Option<String>) -> Result<String, String> {
    Ok(resolve_default_comment_author(project_root.as_deref()).await)
}

#[command]
pub async fn list_project_comments(
    project_root: String,
    file_path: Option<String>,
    status: Option<CommentThreadStatus>,
) -> Result<CommentsStore, String> {
    let root = PathBuf::from(project_root);
    tokio::task::spawn_blocking(move || comments::list_comments(&root, file_path.as_deref(), status))
        .await
        .map_err(|e| format!("comments.io_failed: Comment list task failed: {e}"))?
}

#[allow(clippy::too_many_arguments)]
#[command]
pub async fn create_comment_thread(
    app: AppHandle,
    project_root: String,
    file_path: String,
    start_line: u32,
    end_line: Option<u32>,
    start_column: Option<u32>,
    end_column: Option<u32>,
    quote: Option<String>,
    content_override: Option<String>,
    author: Option<String>,
    author_kind: Option<CommentAuthorKind>,
    body: String,
) -> Result<CommentThread, String> {
    let resolved_author = resolve_author_or_default(author, &project_root).await;
    let root_for_event = project_root.clone();
    let root = PathBuf::from(project_root);
    let thread = tokio::task::spawn_blocking(move || {
        comments::add_comment_thread(
            &root,
            CreateCommentThreadInput {
                file_path,
                start_line,
                end_line,
                start_column,
                end_column,
                quote,
                content_override,
                author: resolved_author,
                author_kind: author_kind.unwrap_or(CommentAuthorKind::User),
                body,
            },
        )
    })
    .await
    .map_err(|e| format!("comments.io_failed: Create comment task failed: {e}"))??;

    emit_comments_changed(&app, &root_for_event);
    Ok(thread)
}

#[command]
pub async fn reply_comment_thread(
    app: AppHandle,
    project_root: String,
    thread_id: String,
    author: Option<String>,
    author_kind: Option<CommentAuthorKind>,
    body: String,
) -> Result<CommentThread, String> {
    let resolved_author = resolve_author_or_default(author, &project_root).await;
    let root_for_event = project_root.clone();
    let root = PathBuf::from(project_root);
    let kind = author_kind.unwrap_or(CommentAuthorKind::User);
    let thread = tokio::task::spawn_blocking(move || {
        comments::reply_comment_thread(&root, &thread_id, &resolved_author, kind, &body)
    })
    .await
    .map_err(|e| format!("comments.io_failed: Reply comment task failed: {e}"))??;

    emit_comments_changed(&app, &root_for_event);
    Ok(thread)
}

#[command]
pub async fn edit_comment_message(
    app: AppHandle,
    project_root: String,
    thread_id: String,
    message_id: String,
    body: String,
) -> Result<CommentThread, String> {
    let root_for_event = project_root.clone();
    let root = PathBuf::from(project_root);
    let thread = tokio::task::spawn_blocking(move || {
        comments::edit_comment_message(&root, &thread_id, &message_id, &body)
    })
    .await
    .map_err(|e| format!("comments.io_failed: Edit comment task failed: {e}"))??;

    emit_comments_changed(&app, &root_for_event);
    Ok(thread)
}

#[command]
pub async fn set_comment_thread_status(
    app: AppHandle,
    project_root: String,
    thread_id: String,
    status: CommentThreadStatus,
) -> Result<CommentThread, String> {
    let root_for_event = project_root.clone();
    let root = PathBuf::from(project_root);
    let thread = tokio::task::spawn_blocking(move || {
        comments::set_comment_thread_status(&root, &thread_id, status)
    })
    .await
    .map_err(|e| format!("comments.io_failed: Update comment status task failed: {e}"))??;

    emit_comments_changed(&app, &root_for_event);
    Ok(thread)
}

#[command]
pub async fn delete_comment_thread(
    app: AppHandle,
    project_root: String,
    thread_id: String,
) -> Result<(), String> {
    let root_for_event = project_root.clone();
    let root = PathBuf::from(project_root);
    tokio::task::spawn_blocking(move || comments::delete_comment_thread(&root, &thread_id))
        .await
        .map_err(|e| format!("comments.io_failed: Delete comment thread task failed: {e}"))??;

    emit_comments_changed(&app, &root_for_event);
    Ok(())
}

#[command]
pub async fn delete_comment_message(
    app: AppHandle,
    project_root: String,
    thread_id: String,
    message_id: String,
) -> Result<Option<CommentThread>, String> {
    let root_for_event = project_root.clone();
    let root = PathBuf::from(project_root);
    let updated = tokio::task::spawn_blocking(move || {
        comments::delete_comment_message(&root, &thread_id, &message_id)
    })
    .await
    .map_err(|e| format!("comments.io_failed: Delete comment message task failed: {e}"))??;

    emit_comments_changed(&app, &root_for_event);
    Ok(updated)
}

#[command]
pub async fn reconcile_project_comments(
    app: AppHandle,
    project_root: String,
    file_path: String,
    content: String,
    persist: Option<bool>,
) -> Result<Vec<CommentThread>, String> {
    let persist = persist.unwrap_or(false);
    let root_for_event = project_root.clone();
    let root = PathBuf::from(project_root);
    let threads = tokio::task::spawn_blocking(move || {
        comments::reconcile_comments_for_file(&root, &file_path, &content, persist)
    })
    .await
    .map_err(|e| format!("comments.io_failed: Reconcile comments task failed: {e}"))??;

    if persist {
        emit_comments_changed(&app, &root_for_event);
    }
    Ok(threads)
}
