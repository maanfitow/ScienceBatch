pub mod latex;
pub mod typst;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

pub use latex::parse_latex_outline;
pub use typst::parse_typst_outline;

/// A single structural heading or frame item extracted from a LaTeX or Typst document.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OutlineItem {
    pub id: String,
    pub title: String,
    pub level: usize,
    pub line: usize,
    pub file_path: String,
    pub file_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starred: Option<bool>,
}

/// Nested hierarchical tree node wrapping an [`OutlineItem`].
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OutlineTreeNode {
    pub item: OutlineItem,
    pub depth: usize,
    pub children: Vec<OutlineTreeNode>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OutlineRequest {
    pub engine: String,
    pub source: String,
    pub file_path: String,
    pub file_name: String,
    #[serde(default)]
    pub cursor_line: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OutlineResponse {
    pub items: Vec<OutlineItem>,
    pub tree: Vec<OutlineTreeNode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_id: Option<String>,
}

pub(crate) fn normalize_newlines(content: &str) -> String {
    if !content.contains('\r') {
        return content.to_string();
    }
    let mut out = String::with_capacity(content.len());
    let bytes = content.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' {
            out.push('\n');
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 2;
            } else {
                i += 1;
            }
        } else {
            let ch = content[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

pub(crate) fn build_line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0usize];
    for (idx, b) in text.as_bytes().iter().enumerate() {
        if *b == b'\n' {
            starts.push(idx + 1);
        }
    }
    starts
}

pub(crate) fn get_line_number_at(line_starts: &[usize], offset: usize) -> usize {
    let mut low = 0isize;
    let mut high = line_starts.len() as isize - 1;
    while low <= high {
        let mid = (low + high) >> 1;
        if line_starts[mid as usize] <= offset {
            low = mid + 1;
        } else {
            high = mid - 1;
        }
    }
    (high + 1).max(1) as usize
}

/// Replaces every byte in `[start..end]` except `b'\n'` with ASCII space `b' '`.
/// Because `b' '` is single-byte valid UTF-8, this preserves exact byte offsets and line numbers.
/// Callers must pass UTF-8 character boundaries (or ranges fully containing multi-byte chars).
pub(crate) fn mask_range_preserving_newlines(bytes: &mut [u8], start: usize, end: usize) {
    let limit = end.min(bytes.len());
    for byte in &mut bytes[start.min(limit)..limit] {
        if *byte != b'\n' {
            *byte = b' ';
        }
    }
}

pub(crate) fn create_unique_item_id(
    file_path: &str,
    line: usize,
    line_counts: &mut HashMap<usize, usize>,
) -> String {
    let count = line_counts.entry(line).or_insert(0);
    *count += 1;
    if *count == 1 {
        format!("{file_path}-{line}")
    } else {
        format!("{file_path}-{line}-{count}")
    }
}

pub(crate) fn collapse_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Parses a flat list of outline items for a LaTeX or Typst document.
pub fn parse_document_outline(
    engine: &str,
    content: &str,
    file_path: &str,
    file_name: &str,
) -> Vec<OutlineItem> {
    if engine.eq_ignore_ascii_case("typst") {
        parse_typst_outline(content, file_path, file_name)
    } else {
        parse_latex_outline(content, file_path, file_name)
    }
}

/// Builds a normalized hierarchical outline tree from a flat slice of [`OutlineItem`]s.
pub fn build_outline_tree(items: &[OutlineItem]) -> Vec<OutlineTreeNode> {
    let mut roots: Vec<OutlineTreeNode> = Vec::new();
    let mut path_indices: Vec<usize> = Vec::new();
    let mut path_levels: Vec<usize> = Vec::new();

    for item in items {
        while let Some(&last_level) = path_levels.last() {
            if last_level >= item.level {
                path_levels.pop();
                path_indices.pop();
            } else {
                break;
            }
        }

        let depth = path_indices.len();
        let node = OutlineTreeNode {
            item: item.clone(),
            depth,
            children: Vec::new(),
        };

        if path_indices.is_empty() {
            roots.push(node);
            path_indices.push(roots.len() - 1);
            path_levels.push(item.level);
        } else {
            let mut target = &mut roots[path_indices[0]].children;
            for &idx in &path_indices[1..] {
                target = &mut target[idx].children;
            }
            target.push(node);
            path_indices.push(target.len() - 1);
            path_levels.push(item.level);
        }
    }

    roots
}

/// Returns the ID of the last outline item with `item.line <= cursor_line`, or `None`.
pub fn find_active_outline_id(items: &[OutlineItem], cursor_line: Option<usize>) -> Option<String> {
    let line = cursor_line?;
    let mut active_id: Option<&str> = None;
    for item in items {
        if item.line <= line {
            active_id = Some(item.id.as_str());
        }
    }
    active_id.map(str::to_string)
}

/// Parses outline items, builds the nested tree, and resolves the active item for `cursor_line`.
pub fn build_outline_response(request: &OutlineRequest) -> OutlineResponse {
    let items = parse_document_outline(
        &request.engine,
        &request.source,
        &request.file_path,
        &request.file_name,
    );
    let tree = build_outline_tree(&items);
    let active_id = find_active_outline_id(&items, request.cursor_line);
    OutlineResponse {
        items,
        tree,
        active_id,
    }
}

#[cfg(test)]
mod tests;
