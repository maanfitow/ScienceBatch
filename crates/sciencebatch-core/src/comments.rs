use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const COMMENTS_SCHEMA_VERSION: u32 = 1;
pub const COMMENTS_DIR_NAME: &str = ".sciencebatch";
pub const COMMENTS_FILE_NAME: &str = "comments.json";
pub const COMMENTS_RELATIVE_PATH: &str = ".sciencebatch/comments.json";

const MAX_QUOTE_CHARS: usize = 2000;
const MAX_CONTEXT_CHARS: usize = 400;
const MAX_CONTEXT_LINES: usize = 2;
const MAX_CONTEXT_FALLBACK_GAP_LINES: usize = 20;

static ID_COUNTER: AtomicU64 = AtomicU64::new(1);
static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommentThreadStatus {
    Open,
    Resolved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommentAuthorKind {
    User,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentAnchor {
    pub start_line: u32,
    pub end_line: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_column: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_column: Option<u32>,
    pub quote: String,
    pub context_before: String,
    pub context_after: String,
    #[serde(default)]
    pub detached: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentMessage {
    pub id: String,
    pub author: String,
    pub author_kind: CommentAuthorKind,
    pub body: String,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentThread {
    pub id: String,
    pub file_path: String,
    pub anchor: CommentAnchor,
    pub status: CommentThreadStatus,
    pub created_at: String,
    pub updated_at: String,
    pub messages: Vec<CommentMessage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentsStore {
    pub schema_version: u32,
    pub threads: Vec<CommentThread>,
}

impl Default for CommentsStore {
    fn default() -> Self {
        Self {
            schema_version: COMMENTS_SCHEMA_VERSION,
            threads: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateCommentThreadInput {
    pub file_path: String,
    pub start_line: u32,
    #[serde(default)]
    pub end_line: Option<u32>,
    #[serde(default)]
    pub start_column: Option<u32>,
    #[serde(default)]
    pub end_column: Option<u32>,
    #[serde(default)]
    pub quote: Option<String>,
    #[serde(default)]
    pub content_override: Option<String>,
    pub author: String,
    pub author_kind: CommentAuthorKind,
    pub body: String,
}

/// Generate a unique, collision-resistant identifier with the given prefix.
pub fn generate_id(prefix: &str) -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let seq = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}_{millis}_{seq}")
}

/// Format the current UTC wall-clock time as an RFC3339 timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn utc_timestamp_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format_unix_timestamp_rfc3339(secs)
}

/// Convert Unix epoch seconds to an RFC3339 UTC timestamp using Howard Hinnant's civil-date algorithm.
pub fn format_unix_timestamp_rfc3339(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if month <= 2 { 1 } else { 0 };

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Normalize a project-relative POSIX path for comment anchors, rejecting escapes or invalid syntax.
pub fn normalize_comment_file_path(raw: &str) -> Result<String, String> {
    if raw.contains('\0') {
        return Err("comments.invalid_path: Path cannot contain NUL bytes.".to_string());
    }
    if raw.contains(':') {
        return Err("comments.invalid_path: Path cannot contain drive or scheme colons.".to_string());
    }
    if raw.trim().is_empty() {
        return Err("comments.invalid_path: Path cannot be empty.".to_string());
    }

    let raw_path = Path::new(raw);
    if raw_path.is_absolute() || raw_path.has_root() {
        return Err("comments.invalid_path: Path must be relative to the project root.".to_string());
    }

    let posix = raw.replace('\\', "/");
    if posix.starts_with('/') {
        return Err("comments.invalid_path: Path cannot start with '/'.".to_string());
    }

    let mut parts = Vec::new();
    for segment in posix.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                return Err(
                    "comments.invalid_path: Path cannot contain '..' traversal segments.".to_string(),
                );
            }
            other => parts.push(other),
        }
    }

    if parts.is_empty() {
        return Err("comments.invalid_path: Path must identify a file inside the project.".to_string());
    }

    Ok(parts.join("/"))
}

fn canonical_project_root(project_root: &Path) -> Result<PathBuf, String> {
    let canonical = fs::canonicalize(project_root).map_err(|e| {
        format!(
            "comments.invalid_path: Cannot resolve project root '{}': {e}",
            project_root.display()
        )
    })?;
    if !canonical.is_dir() {
        return Err(format!(
            "comments.invalid_path: Project root '{}' is not a directory.",
            project_root.display()
        ));
    }
    Ok(canonical)
}

fn inspect_comments_storage(canonical_root: &Path) -> Result<(PathBuf, PathBuf, bool, bool), String> {
    let dir = canonical_root.join(COMMENTS_DIR_NAME);
    let file = dir.join(COMMENTS_FILE_NAME);

    let dir_exists = match fs::symlink_metadata(&dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(
                    "comments.invalid_path: '.sciencebatch' cannot be a symbolic link.".to_string(),
                );
            }
            if !meta.is_dir() {
                return Err(
                    "comments.invalid_path: '.sciencebatch' must be a directory.".to_string(),
                );
            }
            let canonical_dir = fs::canonicalize(&dir).map_err(|e| {
                format!(
                    "comments.io_failed: Cannot resolve '{}': {e}",
                    dir.display()
                )
            })?;
            if canonical_dir.parent() != Some(canonical_root) && !canonical_dir.starts_with(canonical_root) {
                return Err(
                    "comments.invalid_path: '.sciencebatch' resolves outside the project root."
                        .to_string(),
                );
            }
            true
        }
        Err(err) if err.kind() == ErrorKind::NotFound => false,
        Err(err) => {
            return Err(format!(
                "comments.io_failed: Cannot inspect '{}': {err}",
                dir.display()
            ));
        }
    };

    let file_exists = if dir_exists {
        match fs::symlink_metadata(&file) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(
                        "comments.invalid_path: '.sciencebatch/comments.json' cannot be a symbolic link."
                            .to_string(),
                    );
                }
                if !meta.is_file() {
                    return Err(
                        "comments.invalid_path: '.sciencebatch/comments.json' must be a regular file."
                            .to_string(),
                    );
                }
                true
            }
            Err(err) if err.kind() == ErrorKind::NotFound => false,
            Err(err) => {
                return Err(format!(
                    "comments.io_failed: Cannot inspect '{}': {err}",
                    file.display()
                ));
            }
        }
    } else {
        false
    };

    Ok((dir, file, dir_exists, file_exists))
}

fn sort_threads(threads: &mut [CommentThread]) {
    threads.sort_by(|a, b| {
        a.file_path
            .cmp(&b.file_path)
            .then_with(|| a.anchor.start_line.cmp(&b.anchor.start_line))
            .then_with(|| a.anchor.end_line.cmp(&b.anchor.end_line))
            .then_with(|| a.created_at.cmp(&b.created_at))
            .then_with(|| a.id.cmp(&b.id))
    });
}

/// Load `.sciencebatch/comments.json` from `project_root` without creating `.sciencebatch/` if absent.
pub fn load_comments(project_root: &Path) -> Result<CommentsStore, String> {
    let canonical_root = canonical_project_root(project_root)?;
    let (_, file, _, file_exists) = inspect_comments_storage(&canonical_root)?;
    if !file_exists {
        return Ok(CommentsStore::default());
    }

    let bytes = fs::read(&file).map_err(|e| {
        format!(
            "comments.io_failed: Failed to read '{}': {e}",
            file.display()
        )
    })?;
    let store: CommentsStore = serde_json::from_slice(&bytes).map_err(|e| {
        format!(
            "comments.io_failed: Failed to parse '{}': {e}",
            file.display()
        )
    })?;
    if store.schema_version != COMMENTS_SCHEMA_VERSION {
        return Err(format!(
            "comments.io_failed: Unsupported comments schema version {}.",
            store.schema_version
        ));
    }
    Ok(store)
}

/// Persist `store` atomically to `.sciencebatch/comments.json`, or clean up empty storage when `threads` is empty.
pub fn save_comments(project_root: &Path, store: &CommentsStore) -> Result<(), String> {
    let canonical_root = canonical_project_root(project_root)?;
    let (dir, file, dir_exists, file_exists) = inspect_comments_storage(&canonical_root)?;

    if store.threads.is_empty() {
        if file_exists {
            fs::remove_file(&file).map_err(|e| {
                format!(
                    "comments.io_failed: Failed to remove empty comments file '{}': {e}",
                    file.display()
                )
            })?;
        }
        if dir_exists {
            let _ = fs::remove_dir(&dir);
        }
        return Ok(());
    }

    if !dir_exists {
        match fs::create_dir(&dir) {
            Ok(()) => {}
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
            Err(err) => {
                return Err(format!(
                    "comments.io_failed: Failed to create '{}': {err}",
                    dir.display()
                ));
            }
        }
        inspect_comments_storage(&canonical_root)?;
    }

    let mut sorted_threads = store.threads.clone();
    sort_threads(&mut sorted_threads);
    let payload = CommentsStore {
        schema_version: COMMENTS_SCHEMA_VERSION,
        threads: sorted_threads,
    };

    let mut json = serde_json::to_string_pretty(&payload)
        .map_err(|e| format!("comments.io_failed: Failed to serialize comments: {e}"))?;
    json.push('\n');

    let seq = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = dir.join(format!(".comments.{}.{seq}.tmp", std::process::id()));

    let write_res = (|| -> std::io::Result<()> {
        let mut tmp_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        tmp_file.write_all(json.as_bytes())?;
        tmp_file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "comments.io_failed: Failed to write temporary comments file '{}': {err}",
            tmp_path.display()
        ));
    }

    let rename_res = match fs::rename(&tmp_path, &file) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == ErrorKind::AlreadyExists => {
            let _ = fs::remove_file(&file);
            fs::rename(&tmp_path, &file)
        }
        Err(err) => Err(err),
    };
    if let Err(err) = rename_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "comments.io_failed: Failed to replace '{}': {err}",
            file.display()
        ));
    }

    Ok(())
}

fn truncate_head_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    collected
}

fn truncate_tail_chars(text: &str, max_chars: usize) -> String {
    let total = text.chars().count();
    if total <= max_chars {
        return text.to_string();
    }
    text.chars().skip(total - max_chars).collect()
}

/// Capture a `CommentAnchor` from document `content` at the given 1-indexed line span.
pub fn capture_anchor_from_content(
    content: &str,
    start_line: u32,
    end_line: Option<u32>,
    start_column: Option<u32>,
    end_column: Option<u32>,
    quote_override: Option<&str>,
) -> Result<CommentAnchor, String> {
    if start_line == 0 {
        return Err("comments.invalid_line: startLine must be >= 1.".to_string());
    }
    let resolved_end = end_line.unwrap_or(start_line);
    if resolved_end < start_line {
        return Err("comments.invalid_line: endLine must be >= startLine.".to_string());
    }

    let lines: Vec<&str> = content.lines().collect();
    let line_count = lines.len() as u32;

    if line_count == 0 {
        if start_line > 1 || resolved_end > 1 {
            return Err(format!(
                "comments.invalid_line: Line {start_line} is out of bounds for an empty file."
            ));
        }
        let quote = quote_override
            .map(|q| truncate_head_chars(q, MAX_QUOTE_CHARS))
            .unwrap_or_default();
        return Ok(CommentAnchor {
            start_line: 1,
            end_line: 1,
            start_column,
            end_column,
            quote,
            context_before: String::new(),
            context_after: String::new(),
            detached: false,
        });
    }

    if start_line > line_count {
        return Err(format!(
            "comments.invalid_line: startLine {start_line} exceeds file line count ({line_count})."
        ));
    }
    if end_line.is_some_and(|end| end > line_count) {
        return Err(format!(
            "comments.invalid_line: endLine {resolved_end} exceeds file line count ({line_count})."
        ));
    }
    let clamped_end = resolved_end.min(line_count);
    let start_idx = (start_line - 1) as usize;
    let end_idx_exclusive = clamped_end as usize;

    let raw_quote = match quote_override {
        Some(q) if !q.is_empty() => q.to_string(),
        _ => lines[start_idx..end_idx_exclusive].join("\n"),
    };
    let quote = truncate_head_chars(&raw_quote, MAX_QUOTE_CHARS);

    let before_start = start_idx.saturating_sub(MAX_CONTEXT_LINES);
    let context_before = truncate_tail_chars(
        &lines[before_start..start_idx].join("\n"),
        MAX_CONTEXT_CHARS,
    );

    let after_end = (end_idx_exclusive + MAX_CONTEXT_LINES).min(lines.len());
    let context_after = truncate_head_chars(
        &lines[end_idx_exclusive..after_end].join("\n"),
        MAX_CONTEXT_CHARS,
    );

    Ok(CommentAnchor {
        start_line,
        end_line: clamped_end,
        start_column,
        end_column,
        quote,
        context_before,
        context_after,
        detached: false,
    })
}

fn span_matches_quote(span: &[&str], quote: &str, quote_lines: &[&str], allow_substring: bool) -> bool {
    if span.is_empty() {
        return false;
    }
    let joined = span.join("\n");
    if joined == quote {
        return true;
    }
    if span.len() == 1 {
        let line_trimmed = span[0].trim();
        let quote_trimmed = quote.trim();
        if !quote_trimmed.is_empty() {
            if line_trimmed == quote_trimmed {
                return true;
            }
            if allow_substring && span[0].contains(quote_trimmed) {
                return true;
            }
        }
        return false;
    }
    if span.len() == quote_lines.len() {
        return span
            .iter()
            .zip(quote_lines.iter())
            .all(|(a, b)| a.trim() == b.trim());
    }
    false
}

fn context_slice_matches(slice: &[&str], expected: &str, is_before: bool) -> bool {
    let expected_trimmed = expected.trim();
    if expected_trimmed.is_empty() || slice.is_empty() {
        return false;
    }
    let joined = slice.join("\n");
    if joined == expected || joined.trim() == expected_trimmed {
        return true;
    }
    let expected_lines: Vec<&str> = expected.lines().collect();
    if expected_lines.len() == 1 && slice.len() == 2 {
        return if is_before {
            slice[1].trim() == expected_trimmed
        } else {
            slice[0].trim() == expected_trimmed
        };
    }
    if expected_lines.len() == 2 && slice.len() == 1 {
        return if is_before {
            slice[0].trim() == expected_lines[1].trim()
        } else {
            slice[0].trim() == expected_lines[0].trim()
        };
    }
    if slice.len() == expected_lines.len() {
        return slice
            .iter()
            .zip(expected_lines.iter())
            .all(|(a, b)| a.trim() == b.trim());
    }
    false
}

fn lines_match_exact_count(slice: &[&str], expected_lines: &[&str]) -> bool {
    slice.len() == expected_lines.len()
        && slice
            .iter()
            .zip(expected_lines.iter())
            .all(|(a, b)| a.trim() == b.trim())
}

/// Reconcile an existing `CommentAnchor` against updated document `content`.
/// Returns `true` if any field of `anchor` changed.
pub fn reconcile_thread_anchor(anchor: &mut CommentAnchor, content: &str) -> bool {
    let original = anchor.clone();
    let lines: Vec<&str> = content.lines().collect();
    let line_count = lines.len() as u32;

    if anchor.quote.trim().is_empty() {
        if line_count == 0 {
            anchor.start_line = 1;
            anchor.end_line = 1;
            anchor.detached = true;
        } else {
            let clamped_start = anchor.start_line.clamp(1, line_count);
            let clamped_end = anchor.end_line.max(clamped_start).clamp(1, line_count);
            anchor.start_line = clamped_start;
            anchor.end_line = clamped_end;
            anchor.detached = false;
        }
        return *anchor != original;
    }

    if line_count == 0 {
        anchor.start_line = 1;
        anchor.end_line = 1;
        anchor.detached = true;
        return *anchor != original;
    }

    let quote_lines: Vec<&str> = anchor.quote.lines().collect();
    let allow_substring = anchor.start_column.is_some();

    // Exact span check at current anchor lines.
    if anchor.start_line >= 1
        && anchor.end_line >= anchor.start_line
        && anchor.end_line <= line_count
    {
        let current_span = &lines[(anchor.start_line - 1) as usize..anchor.end_line as usize];
        if span_matches_quote(current_span, &anchor.quote, &quote_lines, allow_substring) {
            anchor.detached = false;
            return *anchor != original;
        }
    }

    // Search all candidate spans matching the anchor quote.
    let span_len = quote_lines.len().max(1);
    if span_len <= lines.len() {
        let has_before = !anchor.context_before.trim().is_empty();
        let has_after = !anchor.context_after.trim().is_empty();
        let mut best: Option<(i32, u32, usize)> = None;

        for idx in 0..=(lines.len() - span_len) {
            let candidate = &lines[idx..idx + span_len];
            if !span_matches_quote(candidate, &anchor.quote, &quote_lines, allow_substring) {
                continue;
            }

            let mut score = 0i32;
            if has_before && idx > 0 {
                let before_start = idx.saturating_sub(MAX_CONTEXT_LINES);
                let before_slice = &lines[before_start..idx];
                if context_slice_matches(before_slice, &anchor.context_before, true) {
                    score += 2;
                }
            }
            if has_after && idx + span_len < lines.len() {
                let after_end = (idx + span_len + MAX_CONTEXT_LINES).min(lines.len());
                let after_slice = &lines[idx + span_len..after_end];
                if context_slice_matches(after_slice, &anchor.context_after, false) {
                    score += 2;
                }
            }

            let candidate_start = (idx + 1) as u32;
            let distance = candidate_start.abs_diff(anchor.start_line);
            let better = match best {
                None => true,
                Some((best_score, best_dist, _)) => {
                    score > best_score || (score == best_score && distance < best_dist)
                }
            };
            if better {
                best = Some((score, distance, idx));
            }
        }

        if let Some((_, _, idx)) = best {
            anchor.start_line = (idx + 1) as u32;
            anchor.end_line = (idx + span_len) as u32;
            anchor.detached = false;
            return *anchor != original;
        }
    }

    // Context-only fallback when both surrounding contexts bracket a small span.
    if !anchor.context_before.trim().is_empty() && !anchor.context_after.trim().is_empty() {
        let before_lines: Vec<&str> = anchor.context_before.lines().collect();
        let after_lines: Vec<&str> = anchor.context_after.lines().collect();
        if !before_lines.is_empty()
            && !after_lines.is_empty()
            && before_lines.len() <= lines.len()
            && after_lines.len() <= lines.len()
        {
            let before_ends: Vec<usize> = (before_lines.len()..=lines.len())
                .filter(|&end| {
                    lines_match_exact_count(&lines[end - before_lines.len()..end], &before_lines)
                })
                .collect();
            let after_starts: Vec<usize> = (0..=(lines.len() - after_lines.len()))
                .filter(|&start| {
                    lines_match_exact_count(&lines[start..start + after_lines.len()], &after_lines)
                })
                .collect();

            let mut best_bracket: Option<(u32, usize, usize, usize)> = None;
            for &b_end in &before_ends {
                for &a_start in &after_starts {
                    if a_start > b_end && (a_start - b_end) <= MAX_CONTEXT_FALLBACK_GAP_LINES {
                        let candidate_start = (b_end + 1) as u32;
                        let distance = candidate_start.abs_diff(anchor.start_line);
                        let gap = a_start - b_end;
                        let better = match best_bracket {
                            None => true,
                            Some((best_dist, best_gap, _, _)) => {
                                distance < best_dist || (distance == best_dist && gap < best_gap)
                            }
                        };
                        if better {
                            best_bracket = Some((distance, gap, b_end, a_start));
                        }
                    }
                }
            }

            if let Some((_, _, b_end, a_start)) = best_bracket {
                anchor.start_line = (b_end + 1) as u32;
                anchor.end_line = a_start as u32;
                anchor.detached = false;
                return *anchor != original;
            }
        }
    }

    // Orphaned fallback: clamp lines and mark detached without dropping the thread.
    let clamped_start = anchor.start_line.clamp(1, line_count);
    let clamped_end = anchor.end_line.max(clamped_start).clamp(1, line_count);
    anchor.start_line = clamped_start;
    anchor.end_line = clamped_end;
    anchor.detached = true;
    *anchor != original
}

/// Reconcile all threads belonging to `file_path` in `threads` against `content`.
/// Returns `true` if any anchor changed.
pub fn reconcile_file_threads(
    threads: &mut [CommentThread],
    file_path: &str,
    content: &str,
) -> bool {
    let target = normalize_comment_file_path(file_path).unwrap_or_else(|_| file_path.to_string());
    let mut changed = false;
    for thread in threads.iter_mut() {
        if thread.file_path == target && reconcile_thread_anchor(&mut thread.anchor, content) {
            changed = true;
        }
    }
    changed
}

/// List comment threads in `project_root`, optionally filtered by `file_path` and `status`.
pub fn list_comments(
    project_root: &Path,
    file_path: Option<&str>,
    status: Option<CommentThreadStatus>,
) -> Result<CommentsStore, String> {
    let normalized_filter = match file_path {
        Some(raw) => Some(normalize_comment_file_path(raw)?),
        None => None,
    };

    let mut store = load_comments(project_root)?;
    store.threads.retain(|thread| {
        if let Some(ref target) = normalized_filter {
            if &thread.file_path != target {
                return false;
            }
        }
        if let Some(expected_status) = status {
            if thread.status != expected_status {
                return false;
            }
        }
        true
    });
    sort_threads(&mut store.threads);
    Ok(store)
}

fn read_confined_file_text(canonical_root: &Path, normalized_rel: &str) -> Result<Option<String>, String> {
    let mut current = canonical_root.to_path_buf();
    let segments: Vec<&str> = normalized_rel.split('/').collect();
    for (idx, seg) in segments.iter().enumerate() {
        current.push(seg);
        match fs::symlink_metadata(&current) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(format!(
                        "comments.invalid_path: Path '{normalized_rel}' cannot pass through symbolic links."
                    ));
                }
                let is_last = idx + 1 == segments.len();
                if !is_last && !meta.is_dir() {
                    return Err(format!(
                        "comments.invalid_path: Parent component of '{normalized_rel}' is not a directory."
                    ));
                }
                if is_last && !meta.is_file() {
                    return Err(format!(
                        "comments.invalid_path: Target '{normalized_rel}' must be a regular file."
                    ));
                }
            }
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
            Err(err) => {
                return Err(format!(
                    "comments.io_failed: Cannot inspect '{normalized_rel}': {err}"
                ));
            }
        }
    }

    let bytes = fs::read(&current).map_err(|e| {
        format!(
            "comments.io_failed: Failed to read '{normalized_rel}': {e}"
        )
    })?;
    let text = String::from_utf8(bytes).map_err(|_| {
        format!("comments.io_failed: File '{normalized_rel}' is not valid UTF-8 text.")
    })?;
    Ok(Some(text))
}

/// Create and persist a new review comment thread in `project_root`.
pub fn add_comment_thread(
    project_root: &Path,
    input: CreateCommentThreadInput,
) -> Result<CommentThread, String> {
    let body = input.body.trim();
    if body.is_empty() {
        return Err("comments.empty_body: Comment body cannot be empty.".to_string());
    }
    let author = input.author.trim();
    if author.is_empty() {
        return Err("comments.empty_author: Comment author cannot be empty.".to_string());
    }
    if input.start_line == 0 {
        return Err("comments.invalid_line: startLine must be >= 1.".to_string());
    }
    if let Some(end_line) = input.end_line {
        if end_line < input.start_line {
            return Err("comments.invalid_line: endLine must be >= startLine.".to_string());
        }
    }

    let normalized_file = normalize_comment_file_path(&input.file_path)?;
    let canonical_root = canonical_project_root(project_root)?;

    let anchor = if let Some(ref content) = input.content_override {
        capture_anchor_from_content(
            content,
            input.start_line,
            input.end_line,
            input.start_column,
            input.end_column,
            input.quote.as_deref(),
        )?
    } else if let Some(disk_content) = read_confined_file_text(&canonical_root, &normalized_file)? {
        capture_anchor_from_content(
            &disk_content,
            input.start_line,
            input.end_line,
            input.start_column,
            input.end_column,
            input.quote.as_deref(),
        )?
    } else {
        CommentAnchor {
            start_line: input.start_line,
            end_line: input.end_line.unwrap_or(input.start_line),
            start_column: input.start_column,
            end_column: input.end_column,
            quote: input
                .quote
                .as_deref()
                .map(|q| truncate_head_chars(q, MAX_QUOTE_CHARS))
                .unwrap_or_default(),
            context_before: String::new(),
            context_after: String::new(),
            detached: false,
        }
    };

    let now = utc_timestamp_now();
    let thread = CommentThread {
        id: generate_id("thr"),
        file_path: normalized_file,
        anchor,
        status: CommentThreadStatus::Open,
        created_at: now.clone(),
        updated_at: now.clone(),
        messages: vec![CommentMessage {
            id: generate_id("msg"),
            author: author.to_string(),
            author_kind: input.author_kind,
            body: body.to_string(),
            created_at: now,
            updated_at: None,
        }],
    };

    let mut store = load_comments(&canonical_root)?;
    store.threads.push(thread.clone());
    save_comments(&canonical_root, &store)?;
    Ok(thread)
}

/// Append a reply message to an existing comment thread.
pub fn reply_comment_thread(
    project_root: &Path,
    thread_id: &str,
    author: &str,
    author_kind: CommentAuthorKind,
    body: &str,
) -> Result<CommentThread, String> {
    let trimmed_body = body.trim();
    if trimmed_body.is_empty() {
        return Err("comments.empty_body: Comment body cannot be empty.".to_string());
    }
    let trimmed_author = author.trim();
    if trimmed_author.is_empty() {
        return Err("comments.empty_author: Comment author cannot be empty.".to_string());
    }

    let mut store = load_comments(project_root)?;
    let now = utc_timestamp_now();
    let updated = {
        let thread = store
            .threads
            .iter_mut()
            .find(|t| t.id == thread_id)
            .ok_or_else(|| {
                format!("comments.not_found: Comment thread '{thread_id}' was not found.")
            })?;
        thread.messages.push(CommentMessage {
            id: generate_id("msg"),
            author: trimmed_author.to_string(),
            author_kind,
            body: trimmed_body.to_string(),
            created_at: now.clone(),
            updated_at: None,
        });
        thread.updated_at = now;
        thread.clone()
    };

    save_comments(project_root, &store)?;
    Ok(updated)
}

/// Edit the body of an existing message inside a comment thread.
pub fn edit_comment_message(
    project_root: &Path,
    thread_id: &str,
    message_id: &str,
    body: &str,
) -> Result<CommentThread, String> {
    let trimmed_body = body.trim();
    if trimmed_body.is_empty() {
        return Err("comments.empty_body: Comment body cannot be empty.".to_string());
    }

    let mut store = load_comments(project_root)?;
    let now = utc_timestamp_now();
    let updated = {
        let thread = store
            .threads
            .iter_mut()
            .find(|t| t.id == thread_id)
            .ok_or_else(|| {
                format!("comments.not_found: Comment thread '{thread_id}' was not found.")
            })?;
        let message = thread
            .messages
            .iter_mut()
            .find(|m| m.id == message_id)
            .ok_or_else(|| {
                format!(
                    "comments.not_found: Comment message '{message_id}' was not found in thread '{thread_id}'."
                )
            })?;
        message.body = trimmed_body.to_string();
        message.updated_at = Some(now.clone());
        thread.updated_at = now;
        thread.clone()
    };

    save_comments(project_root, &store)?;
    Ok(updated)
}

/// Update the status (`open` or `resolved`) of an existing comment thread.
pub fn set_comment_thread_status(
    project_root: &Path,
    thread_id: &str,
    status: CommentThreadStatus,
) -> Result<CommentThread, String> {
    let mut store = load_comments(project_root)?;
    let now = utc_timestamp_now();
    let updated = {
        let thread = store
            .threads
            .iter_mut()
            .find(|t| t.id == thread_id)
            .ok_or_else(|| {
                format!("comments.not_found: Comment thread '{thread_id}' was not found.")
            })?;
        thread.status = status;
        thread.updated_at = now;
        thread.clone()
    };

    save_comments(project_root, &store)?;
    Ok(updated)
}

/// Delete an entire comment thread by ID.
pub fn delete_comment_thread(project_root: &Path, thread_id: &str) -> Result<(), String> {
    let mut store = load_comments(project_root)?;
    let idx = store
        .threads
        .iter()
        .position(|t| t.id == thread_id)
        .ok_or_else(|| {
            format!("comments.not_found: Comment thread '{thread_id}' was not found.")
        })?;
    store.threads.remove(idx);
    save_comments(project_root, &store)?;
    Ok(())
}

/// Delete a single message from a thread; removes the thread when its last message is deleted.
pub fn delete_comment_message(
    project_root: &Path,
    thread_id: &str,
    message_id: &str,
) -> Result<Option<CommentThread>, String> {
    let mut store = load_comments(project_root)?;
    let thread_idx = store
        .threads
        .iter()
        .position(|t| t.id == thread_id)
        .ok_or_else(|| {
            format!("comments.not_found: Comment thread '{thread_id}' was not found.")
        })?;

    let msg_idx = store.threads[thread_idx]
        .messages
        .iter()
        .position(|m| m.id == message_id)
        .ok_or_else(|| {
            format!(
                "comments.not_found: Comment message '{message_id}' was not found in thread '{thread_id}'."
            )
        })?;

    store.threads[thread_idx].messages.remove(msg_idx);
    let result = if store.threads[thread_idx].messages.is_empty() {
        store.threads.remove(thread_idx);
        None
    } else {
        store.threads[thread_idx].updated_at = utc_timestamp_now();
        Some(store.threads[thread_idx].clone())
    };

    save_comments(project_root, &store)?;
    Ok(result)
}

/// Reconcile all comment threads for `file_path` against `content`, optionally persisting changes.
pub fn reconcile_comments_for_file(
    project_root: &Path,
    file_path: &str,
    content: &str,
    persist: bool,
) -> Result<Vec<CommentThread>, String> {
    let normalized = normalize_comment_file_path(file_path)?;
    let mut store = load_comments(project_root)?;
    let changed = reconcile_file_threads(&mut store.threads, &normalized, content);
    if persist && changed {
        save_comments(project_root, &store)?;
    }

    let mut matching: Vec<CommentThread> = store
        .threads
        .into_iter()
        .filter(|t| t.file_path == normalized)
        .collect();
    sort_threads(&mut matching);
    Ok(matching)
}

/// Update stored comment `file_path` entries after a file or directory rename/move.
/// Returns the number of updated threads.
pub fn rename_comment_file_paths(
    project_root: &Path,
    old_path: &str,
    new_path: &str,
) -> Result<usize, String> {
    let old_norm = normalize_comment_file_path(old_path)?;
    let new_norm = normalize_comment_file_path(new_path)?;
    if old_norm == new_norm {
        return Ok(0);
    }

    let mut store = load_comments(project_root)?;
    if store.threads.is_empty() {
        return Ok(0);
    }

    let old_prefix = format!("{old_norm}/");
    let mut updated = 0usize;
    for thread in &mut store.threads {
        if thread.file_path == old_norm {
            thread.file_path = new_norm.clone();
            updated += 1;
        } else if let Some(rest) = thread.file_path.strip_prefix(&old_prefix) {
            thread.file_path = format!("{new_norm}/{rest}");
            updated += 1;
        }
    }

    if updated > 0 {
        save_comments(project_root, &store)?;
    }
    Ok(updated)
}
