pub mod catalog;
pub mod extract;
pub mod latex;
pub mod snippet;
pub mod typst;
pub mod typst_context;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use extract::{extract_bibtex_keys, extract_latex_labels, extract_latex_macros, extract_typst_labels};
pub use snippet::{expand_snippet_to_plain, PlainSnippetExpansion};
pub use typst_context::{classify_typst_context, TypstContextKind};

/// Maximum document byte size processed by interactive completion/hover to keep latency bounded.
pub const MAX_COMPLETION_SOURCE_BYTES: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CompletionKind {
    Function,
    Snippet,
    Reference,
    Value,
    File,
    Class,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CompletionDocFormat {
    Plain,
    MarkdownCommand,
    MarkdownEnvironment,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CompletionRequest {
    pub engine: String,
    pub source: String,
    /// 1-based line number.
    pub line: usize,
    /// 1-based UTF-16 code-unit column matching Monaco and Kotlin/Android editors.
    pub column: usize,
    #[serde(default)]
    pub project_files: Vec<String>,
    #[serde(default)]
    pub system_fonts: Vec<String>,
    #[serde(default)]
    pub custom_macros: Vec<String>,
    #[serde(default)]
    pub bib_keys: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CompletionItem {
    pub label: String,
    pub kind: CompletionKind,
    pub insert_text: String,
    pub is_snippet: bool,
    pub plain_text: String,
    /// 0-based UTF-16 offset inside `plain_text`.
    pub cursor_offset: usize,
    /// 0-based UTF-16 offset inside `plain_text`.
    pub selection_end_offset: usize,
    /// 1-based UTF-16 replacement start column on the request line.
    pub replace_start_col: usize,
    /// 1-based UTF-16 replacement end column on the request line.
    pub replace_end_col: usize,
    pub sort_text: String,
    pub filter_text: String,
    pub detail: String,
    pub documentation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_i18n_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_i18n_key: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub i18n_params: BTreeMap<String, String>,
    pub doc_format: CompletionDocFormat,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CompletionResponse {
    pub items: Vec<CompletionItem>,
    pub trigger_context: String,
}

impl CompletionResponse {
    pub(crate) fn empty(trigger_context: &str) -> Self {
        Self {
            items: Vec::new(),
            trigger_context: trigger_context.to_string(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HoverRequest {
    pub engine: String,
    pub source: String,
    /// 1-based line number.
    pub line: usize,
    /// 1-based UTF-16 code-unit column.
    pub column: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HoverResponse {
    pub title_i18n_key: String,
    pub title_fallback: String,
    pub subject: String,
    pub detail_i18n_key: String,
    pub detail: String,
    pub doc_i18n_key: String,
    pub documentation: String,
    pub start_line: usize,
    pub start_col: usize,
    pub end_line: usize,
    pub end_col: usize,
}

pub(crate) fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Returns the 1-based line slice without its trailing `\n` or `\r\n`.
pub(crate) fn get_line_str(source: &str, line: usize) -> Option<&str> {
    if line == 0 {
        return None;
    }
    source
        .split('\n')
        .nth(line - 1)
        .map(|s| s.strip_suffix('\r').unwrap_or(s))
}

/// Converts a 1-based UTF-16 code-unit column into a clamped UTF-8 byte index within `line`.
pub(crate) fn utf16_col_to_byte_idx(line: &str, col_1based: usize) -> usize {
    let target_utf16 = col_1based.saturating_sub(1);
    let mut acc = 0usize;
    for (byte_idx, ch) in line.char_indices() {
        if acc >= target_utf16 {
            return byte_idx;
        }
        acc += ch.len_utf16();
        if acc > target_utf16 {
            // Avoid splitting a surrogate pair; stay at char boundary start.
            return byte_idx;
        }
    }
    line.len()
}

/// Converts a UTF-8 byte index within `line` into a 1-based UTF-16 code-unit column.
pub(crate) fn byte_idx_to_utf16_col(line: &str, byte_idx: usize) -> usize {
    let clamped = byte_idx.min(line.len());
    let slice = match line.get(..clamped) {
        Some(s) => s,
        None => {
            let mut safe = clamped;
            while safe > 0 && !line.is_char_boundary(safe) {
                safe -= 1;
            }
            &line[..safe]
        }
    };
    utf16_len(slice) + 1
}

/// Converts a 1-based `(line, utf16_col)` position into a UTF-8 byte offset within `source`.
pub(crate) fn line_col_to_byte_offset(source: &str, line: usize, col_1based: usize) -> usize {
    if line == 0 {
        return 0;
    }
    let mut offset = 0usize;
    for (idx, chunk) in source.split('\n').enumerate() {
        if idx + 1 == line {
            let clean = chunk.strip_suffix('\r').unwrap_or(chunk);
            return offset + utf16_col_to_byte_idx(clean, col_1based);
        }
        offset += chunk.len() + 1;
    }
    source.len()
}

pub(crate) fn filter_image_files(files: &[String]) -> Vec<String> {
    const EXTS: &[&str] = &["png", "jpg", "jpeg", "svg", "webp", "pdf", "gif"];
    files
        .iter()
        .filter(|file| {
            file.rsplit('.')
                .next()
                .filter(|_| file.contains('.'))
                .is_some_and(|ext| EXTS.contains(&ext.to_ascii_lowercase().as_str()))
        })
        .cloned()
        .collect()
}

pub(crate) fn filter_bib_files(files: &[String]) -> Vec<String> {
    files
        .iter()
        .filter(|file| file.ends_with(".bib"))
        .cloned()
        .collect()
}

pub(crate) fn filter_cls_files(files: &[String]) -> Vec<String> {
    files
        .iter()
        .filter(|file| file.ends_with(".cls"))
        .cloned()
        .collect()
}

pub(crate) fn filter_subfiles(files: &[String], engine: &str) -> Vec<String> {
    let ext = if engine.eq_ignore_ascii_case("typst") {
        ".typ"
    } else {
        ".tex"
    };
    files
        .iter()
        .filter(|file| file.ends_with(ext))
        .cloned()
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn make_item(
    label: String,
    kind: CompletionKind,
    insert_text: String,
    is_snippet: bool,
    replace_start_col: usize,
    replace_end_col: usize,
    sort_text: String,
    filter_text: String,
    detail: String,
    documentation: String,
    detail_i18n_key: Option<String>,
    doc_i18n_key: Option<String>,
    i18n_params: BTreeMap<String, String>,
    doc_format: CompletionDocFormat,
) -> CompletionItem {
    let (plain_text, cursor_offset, selection_end_offset) = if is_snippet {
        let expanded = expand_snippet_to_plain(&insert_text);
        (
            expanded.plain_text,
            expanded.cursor_offset,
            expanded.selection_end_offset,
        )
    } else {
        let len = utf16_len(&insert_text);
        (insert_text.clone(), len, len)
    };

    CompletionItem {
        label,
        kind,
        insert_text,
        is_snippet,
        plain_text,
        cursor_offset,
        selection_end_offset,
        replace_start_col,
        replace_end_col,
        sort_text,
        filter_text,
        detail,
        documentation,
        detail_i18n_key,
        doc_i18n_key,
        i18n_params,
        doc_format,
    }
}

/// Computes context-aware autocompletion items for LaTeX or Typst documents.
pub fn complete_document(request: &CompletionRequest) -> CompletionResponse {
    if request.source.len() > MAX_COMPLETION_SOURCE_BYTES {
        return CompletionResponse::empty("too_large");
    }
    if request.engine.eq_ignore_ascii_case("latex") {
        latex::complete_latex(request)
    } else if request.engine.eq_ignore_ascii_case("typst") {
        typst::complete_typst(request)
    } else {
        CompletionResponse::empty("unsupported")
    }
}

/// Computes hover documentation for LaTeX commands and environments.
pub fn hover_document(request: &HoverRequest) -> Option<HoverResponse> {
    if request.source.len() > MAX_COMPLETION_SOURCE_BYTES {
        return None;
    }
    if request.engine.eq_ignore_ascii_case("latex") {
        latex::hover_latex(request)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
