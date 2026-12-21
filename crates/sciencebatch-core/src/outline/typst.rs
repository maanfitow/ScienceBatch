use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;

use super::{
    build_line_starts, collapse_whitespace, create_unique_item_id, get_line_number_at,
    mask_range_preserving_newlines, normalize_newlines, OutlineItem,
};

static ATX_RE: OnceLock<Regex> = OnceLock::new();
static INLINE_CALL_RE: OnceLock<Regex> = OnceLock::new();
static BACKTICK_RE: OnceLock<Regex> = OnceLock::new();
static BOLD_RE: OnceLock<Regex> = OnceLock::new();
static ITALIC_RE: OnceLock<Regex> = OnceLock::new();
static BODY_NAMED_RE: OnceLock<Regex> = OnceLock::new();
static STR_ARG_RE: OnceLock<Regex> = OnceLock::new();
static TRAILING_LABEL_RE: OnceLock<Regex> = OnceLock::new();
static LEADING_LABEL_RE: OnceLock<Regex> = OnceLock::new();
static OUTLINED_FALSE_RE: OnceLock<Regex> = OnceLock::new();
static LEVEL_RE: OnceLock<Regex> = OnceLock::new();

fn is_hws(b: u8) -> bool {
    matches!(b, b' ' | b'\t')
}

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

fn next_char_len(text: &str, idx: usize) -> usize {
    text.get(idx..)
        .and_then(|s| s.chars().next())
        .map_or(1, char::len_utf8)
}

fn is_typst_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_typst_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn preprocess_typst(content: &str) -> String {
    let normalized = normalize_newlines(content);
    let mut masked_bytes = normalized.as_bytes().to_vec();
    let bytes = normalized.as_bytes();
    let mut i = 0usize;
    let mut in_string = false;

    while i < bytes.len() {
        let at_line_start = i == 0 || bytes[i - 1] == b'\n';
        if at_line_start {
            let mut ws_end = i;
            while ws_end < bytes.len() && is_hws(bytes[ws_end]) {
                ws_end += 1;
            }
            if bytes[ws_end..].starts_with(b"```") {
                let mut fence_len = 0usize;
                while ws_end + fence_len < bytes.len() && bytes[ws_end + fence_len] == b'`' {
                    fence_len += 1;
                }
                let fence_start = i;
                let marker = &normalized[ws_end..ws_end + fence_len];
                let Some(rel_nl) = normalized[ws_end + fence_len..].find('\n') else {
                    mask_range_preserving_newlines(&mut masked_bytes, fence_start, bytes.len());
                    break;
                };
                let mut scan = ws_end + fence_len + rel_nl + 1;
                let mut closed_at = bytes.len();
                while scan < bytes.len() {
                    let mut line_ws_end = scan;
                    while line_ws_end < bytes.len() && is_hws(bytes[line_ws_end]) {
                        line_ws_end += 1;
                    }
                    if normalized[line_ws_end..].starts_with(marker) {
                        let mut close_ticks = 0usize;
                        while line_ws_end + close_ticks < bytes.len()
                            && bytes[line_ws_end + close_ticks] == b'`'
                        {
                            close_ticks += 1;
                        }
                        let after_ticks = line_ws_end + close_ticks;
                        let line_end = normalized[after_ticks..]
                            .find('\n')
                            .map_or(bytes.len(), |n| after_ticks + n);
                        if normalized[after_ticks..line_end].trim().is_empty() {
                            closed_at = line_end;
                            break;
                        }
                    }
                    match normalized[scan..].find('\n') {
                        Some(n) => scan = scan + n + 1,
                        None => break,
                    }
                }
                mask_range_preserving_newlines(&mut masked_bytes, fence_start, closed_at);
                i = closed_at;
                in_string = false;
                continue;
            }
        }

        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i += 1;
                if i < bytes.len() {
                    i += next_char_len(&normalized, i);
                }
                continue;
            }
            if b == b'"' || b == b'\n' {
                in_string = false;
            }
            i += next_char_len(&normalized, i);
            continue;
        }
        if b == b'"' {
            in_string = true;
            i += 1;
            continue;
        }
        if b == b'`' {
            let tick_start = i;
            let mut tick_count = 0usize;
            while i + tick_count < bytes.len() && bytes[i + tick_count] == b'`' {
                tick_count += 1;
            }
            let marker = &normalized[i..i + tick_count];
            if tick_count >= 3 {
                let end_pos = normalized[i + tick_count..]
                    .find(marker)
                    .map_or(bytes.len(), |p| i + tick_count + p + tick_count);
                mask_range_preserving_newlines(&mut masked_bytes, tick_start, end_pos);
                i = end_pos;
                continue;
            }
            let line_end = normalized[i + tick_count..]
                .find('\n')
                .map_or(bytes.len(), |n| i + tick_count + n);
            if let Some(rel) = normalized[i + tick_count..line_end].find(marker) {
                i = i + tick_count + rel + tick_count;
                continue;
            }
            i += tick_count;
            continue;
        }
        if bytes[i..].starts_with(b"/*") {
            let comment_start = i;
            let mut depth = 1usize;
            i += 2;
            while i < bytes.len() && depth > 0 {
                if bytes[i..].starts_with(b"/*") {
                    depth += 1;
                    i += 2;
                } else if bytes[i..].starts_with(b"*/") {
                    depth -= 1;
                    i += 2;
                } else {
                    i += next_char_len(&normalized, i);
                }
            }
            mask_range_preserving_newlines(&mut masked_bytes, comment_start, i);
            continue;
        }
        if bytes[i..].starts_with(b"//") {
            let is_url_scheme = i > 0 && bytes[i - 1] == b':';
            if !is_url_scheme {
                let comment_start = i;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += next_char_len(&normalized, i);
                }
                mask_range_preserving_newlines(&mut masked_bytes, comment_start, i);
                continue;
            }
        }
        i += next_char_len(&normalized, i);
    }

    String::from_utf8(masked_bytes).expect("mask preserves UTF-8 boundaries")
}

fn read_balanced_delim(
    text: &str,
    open_index: usize,
    open_char: u8,
    close_char: u8,
) -> Option<(&str, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(open_index).copied() != Some(open_char) {
        return None;
    }
    let mut depth = 0usize;
    let mut i = open_index;
    let mut in_string = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i += 1;
                if i < bytes.len() {
                    i += next_char_len(text, i);
                }
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += next_char_len(text, i);
            continue;
        }
        if b == b'"' {
            in_string = true;
            i += 1;
            continue;
        }
        if b == b'`' {
            let mut ticks = 0usize;
            while i + ticks < bytes.len() && bytes[i + ticks] == b'`' {
                ticks += 1;
            }
            let marker = &text[i..i + ticks];
            if let Some(rel) = text[i + ticks..].find(marker) {
                i = i + ticks + rel + ticks;
                continue;
            }
            i += ticks;
            continue;
        }
        if b == open_char {
            depth += 1;
        } else if b == close_char {
            depth -= 1;
            if depth == 0 {
                return Some((&text[open_index + 1..i], i + 1));
            }
        }
        i += next_char_len(text, i);
    }
    None
}

fn unwrap_inline_calls(input: &str) -> String {
    let inline_re = INLINE_CALL_RE
        .get_or_init(|| Regex::new(r"^#(?:emph|strong|underline|smallcaps|strike)\s*").unwrap());
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'#' {
            if let Some(m) = inline_re.find(&input[i..]) {
                let bracket_start = i + m.end();
                if bytes.get(bracket_start) == Some(&b'[') {
                    if let Some((body, end)) =
                        read_balanced_delim(input, bracket_start, b'[', b']')
                    {
                        out.push_str(&unwrap_inline_calls(body));
                        i = end;
                        continue;
                    }
                }
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn strip_delimited_emphasis(input: &str, delim: char, word_boundary_check: bool) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;

    while i < chars.len() {
        if chars[i] == delim {
            let valid_before = if word_boundary_check {
                i == 0 || chars[i - 1].is_whitespace() || matches!(chars[i - 1], '(' | '[' | '"' | '\'')
            } else {
                true
            };
            if valid_before && i + 1 < chars.len() && !chars[i + 1].is_whitespace() && chars[i + 1] != delim {
                let mut end = i + 1;
                while end < chars.len() && chars[end] != '\n' {
                    if chars[end] == delim && !chars[end - 1].is_whitespace() {
                        let valid_after = if word_boundary_check {
                            end + 1 == chars.len()
                                || chars[end + 1].is_whitespace()
                                || matches!(
                                    chars[end + 1],
                                    '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '"' | '\''
                                )
                        } else {
                            true
                        };
                        if valid_after {
                            break;
                        }
                    }
                    end += 1;
                }
                if end < chars.len() && chars[end] == delim {
                    for &c in &chars[i + 1..end] {
                        out.push(c);
                    }
                    i = end + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn clean_typst_title(raw_title: &str) -> String {
    let backtick_re = BACKTICK_RE.get_or_init(|| Regex::new(r"`([^`\n]+)`").unwrap());
    let _ = (BOLD_RE.get_or_init(|| Regex::new(r"\*").unwrap()), ITALIC_RE.get_or_init(|| Regex::new(r"_").unwrap()));
    let unwrapped = unwrap_inline_calls(raw_title);
    let no_ticks = backtick_re.replace_all(&unwrapped, "$1");
    let no_bold = strip_delimited_emphasis(&no_ticks, '*', false);
    let no_italic = strip_delimited_emphasis(&no_bold, '_', true);
    collapse_whitespace(&no_italic)
}

fn extract_heading_body_from_args(args_text: &str) -> Option<&str> {
    let body_re = BODY_NAMED_RE.get_or_init(|| Regex::new(r"\bbody\s*:\s*").unwrap());
    let str_re = STR_ARG_RE.get_or_init(|| Regex::new(r#"^"((?:[^"\\]|\\.)*)""#).unwrap());
    let bytes = args_text.as_bytes();

    if let Some(m) = body_re.find(args_text) {
        let value_start = m.end();
        if bytes.get(value_start) == Some(&b'[') {
            if let Some((content, _)) = read_balanced_delim(args_text, value_start, b'[', b']') {
                return Some(content);
            }
        }
        if bytes.get(value_start) == Some(&b'"') {
            if let Some(caps) = str_re.captures(&args_text[value_start..]) {
                return caps.get(1).map(|c| c.as_str());
            }
        }
    }

    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && is_ws(bytes[i]) {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b'[' {
            if let Some((content, _)) = read_balanced_delim(args_text, i, b'[', b']') {
                return Some(content);
            }
        }
        if bytes[i] == b'"' {
            if let Some(caps) = str_re.captures(&args_text[i..]) {
                return caps.get(1).map(|c| c.as_str());
            }
        }
        while i < bytes.len() && bytes[i] != b',' {
            if bytes[i] == b'(' {
                if let Some((_, end)) = read_balanced_delim(args_text, i, b'(', b')') {
                    i = end;
                    continue;
                }
            }
            if bytes[i] == b'[' {
                if let Some((_, end)) = read_balanced_delim(args_text, i, b'[', b']') {
                    i = end;
                    continue;
                }
            }
            i += next_char_len(args_text, i);
        }
        if i < bytes.len() && bytes[i] == b',' {
            i += 1;
        }
    }

    None
}

fn extract_trailing_label(text: &str) -> (&str, Option<String>) {
    let re = TRAILING_LABEL_RE
        .get_or_init(|| Regex::new(r"\s*<([a-zA-Z0-9_.:-]+)>\s*$").unwrap());
    match re.captures(text) {
        Some(caps) => {
            let full = caps.get(0).unwrap();
            let label = caps.get(1).unwrap().as_str().to_string();
            (&text[..full.start()], Some(label))
        }
        None => (text, None),
    }
}

/// Parses structural outline items from a Typst source document.
pub fn parse_typst_outline(content: &str, file_path: &str, file_name: &str) -> Vec<OutlineItem> {
    let masked = preprocess_typst(content);
    let line_starts = build_line_starts(&masked);
    let bytes = masked.as_bytes();
    let mut items = Vec::new();
    let mut line_counts = HashMap::new();

    let atx_re = ATX_RE.get_or_init(|| Regex::new(r"^(={1,6})\s+(.+)$").unwrap());
    let outlined_false_re =
        OUTLINED_FALSE_RE.get_or_init(|| Regex::new(r"\boutlined\s*:\s*false\b").unwrap());
    let level_re = LEVEL_RE.get_or_init(|| Regex::new(r"\blevel\s*:\s*(\d+)\b").unwrap());
    let leading_label_re =
        LEADING_LABEL_RE.get_or_init(|| Regex::new(r"^\s*<([a-zA-Z0-9_.:-]+)>").unwrap());

    let mut i = 0usize;
    let mut in_string = false;

    while i < bytes.len() {
        let at_line_start = i == 0 || bytes[i - 1] == b'\n';
        if at_line_start {
            in_string = false;
            let mut ws_end = i;
            while ws_end < bytes.len() && is_hws(bytes[ws_end]) {
                ws_end += 1;
            }
            let line_end = masked[ws_end..]
                .find('\n')
                .map_or(bytes.len(), |n| ws_end + n);
            let trimmed = &masked[ws_end..line_end];

            if let Some(caps) = atx_re.captures(trimmed) {
                let line_num = get_line_number_at(&line_starts, i);
                let marker = caps.get(1).unwrap().as_str();
                let body_raw = caps.get(2).unwrap().as_str();
                let (without_label, label) = extract_trailing_label(body_raw);
                let title = clean_typst_title(without_label);
                if !title.is_empty() {
                    let level_num = marker.len();
                    items.push(OutlineItem {
                        id: create_unique_item_id(file_path, line_num, &mut line_counts),
                        title,
                        level: level_num - 1,
                        line: line_num,
                        file_path: file_path.to_string(),
                        file_name: file_name.to_string(),
                        raw_command: Some(marker.to_string()),
                        kind_label: Some(format!("H{level_num}")),
                        label,
                        starred: None,
                    });
                }
                i = (line_end + 1).min(bytes.len());
                continue;
            }
        }

        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i += 1;
                if i < bytes.len() {
                    i += next_char_len(&masked, i);
                }
                continue;
            }
            if b == b'"' || b == b'\n' {
                in_string = false;
            }
            i += next_char_len(&masked, i);
            continue;
        }
        if b == b'"' {
            in_string = true;
            i += 1;
            continue;
        }
        if b == b'`' {
            let mut ticks = 0usize;
            while i + ticks < bytes.len() && bytes[i + ticks] == b'`' {
                ticks += 1;
            }
            let marker = &masked[i..i + ticks];
            if let Some(rel) = masked[i + ticks..].find(marker) {
                i = i + ticks + rel + ticks;
                continue;
            }
            i += ticks;
            continue;
        }

        if b == b'#' && masked[i..].starts_with("#heading") {
            let valid_before = i == 0 || !is_typst_word_byte(bytes[i - 1]);
            let valid_after = bytes
                .get(i + 8)
                .copied()
                .is_none_or(|nb| !is_typst_ident_cont(nb));

            if valid_before && valid_after {
                let start_line = get_line_number_at(&line_starts, i);
                let mut cursor = i + 8;
                while cursor < bytes.len() && is_ws(bytes[cursor]) {
                    cursor += 1;
                }

                let mut heading_level = 1usize;
                let mut outlined = true;
                let mut args_text: Option<&str> = None;
                let mut end_cursor = cursor;

                if bytes.get(cursor) == Some(&b'(') {
                    if let Some((args, args_end)) =
                        read_balanced_delim(&masked, cursor, b'(', b')')
                    {
                        args_text = Some(args);
                        end_cursor = args_end;
                        if outlined_false_re.is_match(args) {
                            outlined = false;
                        }
                        if let Some(caps) = level_re.captures(args) {
                            if let Ok(parsed) = caps.get(1).unwrap().as_str().parse::<usize>() {
                                heading_level = parsed.max(1);
                            }
                        }
                        cursor = end_cursor;
                        while cursor < bytes.len() && is_ws(bytes[cursor]) {
                            cursor += 1;
                        }
                    }
                }

                let mut raw_title: Option<&str> = None;
                if bytes.get(cursor) == Some(&b'[') {
                    if let Some((body, body_end)) =
                        read_balanced_delim(&masked, cursor, b'[', b']')
                    {
                        raw_title = Some(body);
                        end_cursor = body_end;
                    }
                } else if let Some(args) = args_text {
                    raw_title = extract_heading_body_from_args(args);
                }

                if outlined {
                    if let Some(title_raw) = raw_title {
                        let line_end = masked[end_cursor..]
                            .find('\n')
                            .map_or(bytes.len(), |n| end_cursor + n);
                        let label = leading_label_re
                            .captures(&masked[end_cursor..line_end])
                            .map(|caps| {
                                end_cursor += caps.get(0).unwrap().end();
                                caps.get(1).unwrap().as_str().to_string()
                            });
                        let title = clean_typst_title(title_raw);
                        if !title.is_empty() {
                            items.push(OutlineItem {
                                id: create_unique_item_id(file_path, start_line, &mut line_counts),
                                title,
                                level: heading_level - 1,
                                line: start_line,
                                file_path: file_path.to_string(),
                                file_name: file_name.to_string(),
                                raw_command: Some("heading".to_string()),
                                kind_label: Some(format!("H{heading_level}")),
                                label,
                                starred: None,
                            });
                        }
                    }
                }

                i = end_cursor.max(i + 8);
                continue;
            }
        }

        i += next_char_len(&masked, i);
    }

    items
}
