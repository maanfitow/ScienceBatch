use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use regex::Regex;

use super::{
    build_line_starts, collapse_whitespace, create_unique_item_id, get_line_number_at,
    mask_range_preserving_newlines, normalize_newlines, OutlineItem,
};

struct SectionMeta {
    level: usize,
    kind_label: &'static str,
}

fn section_meta(command: &str) -> Option<SectionMeta> {
    match command {
        "part" => Some(SectionMeta {
            level: 0,
            kind_label: "Part",
        }),
        "chapter" => Some(SectionMeta {
            level: 1,
            kind_label: "Ch",
        }),
        "section" => Some(SectionMeta {
            level: 2,
            kind_label: "H1",
        }),
        "subsection" => Some(SectionMeta {
            level: 3,
            kind_label: "H2",
        }),
        "subsubsection" => Some(SectionMeta {
            level: 4,
            kind_label: "H3",
        }),
        "paragraph" => Some(SectionMeta {
            level: 5,
            kind_label: "H4",
        }),
        "subparagraph" => Some(SectionMeta {
            level: 6,
            kind_label: "H5",
        }),
        "frametitle" => Some(SectionMeta {
            level: 3,
            kind_label: "Frame",
        }),
        _ => None,
    }
}

fn is_format_command(name: &str) -> bool {
    matches!(
        name,
        "textbf"
            | "textit"
            | "emph"
            | "underline"
            | "texttt"
            | "textrm"
            | "textsc"
            | "textsf"
            | "textnormal"
            | "textup"
            | "textsl"
            | "mbox"
            | "text"
    )
}

static HEADING_START_RE: OnceLock<Regex> = OnceLock::new();
static BEGIN_FRAME_RE: OnceLock<Regex> = OnceLock::new();
static IGNORED_ENV_RE: OnceLock<Regex> = OnceLock::new();
static NEWCOMMAND_RE: OnceLock<Regex> = OnceLock::new();
static DEF_RE: OnceLock<Regex> = OnceLock::new();
static VERB_RE: OnceLock<Regex> = OnceLock::new();
static IFFALSE_RE: OnceLock<Regex> = OnceLock::new();
static FI_RE: OnceLock<Regex> = OnceLock::new();
static IF_RE: OnceLock<Regex> = OnceLock::new();
static TEXORPDF_RE: OnceLock<Regex> = OnceLock::new();
static LABEL_RE: OnceLock<Regex> = OnceLock::new();
static CMD_WS_RE: OnceLock<Regex> = OnceLock::new();

fn is_latex_word_byte(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'@'
}

fn is_ws_byte(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

fn is_escaped(bytes: &[u8], index: usize) -> bool {
    let mut backslashes = 0usize;
    let mut i = index;
    while i > 0 && bytes[i - 1] == b'\\' {
        backslashes += 1;
        i -= 1;
    }
    backslashes % 2 == 1
}

fn next_char_len(text: &str, idx: usize) -> usize {
    text.get(idx..)
        .and_then(|s| s.chars().next())
        .map_or(1, char::len_utf8)
}

fn skip_ws_and_comments(text: &str, mut i: usize) -> usize {
    let bytes = text.as_bytes();
    while i < bytes.len() {
        if is_ws_byte(bytes[i]) {
            i += 1;
            continue;
        }
        if bytes[i] == b'%' && !is_escaped(bytes, i) {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += next_char_len(text, i);
            }
            continue;
        }
        break;
    }
    i
}

fn read_balanced_group(
    text: &str,
    open_index: usize,
    open_char: u8,
    close_char: u8,
    respect_comments: bool,
) -> Option<(&str, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(open_index).copied() != Some(open_char) {
        return None;
    }

    let mut depth = 0usize;
    let mut brace_depth = 0usize;
    let mut i = open_index;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' {
            i += 1;
            if i < bytes.len() {
                i += next_char_len(text, i);
            }
            continue;
        }
        if respect_comments && b == b'%' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += next_char_len(text, i);
            }
            continue;
        }
        if open_char == b'[' {
            if b == b'{' {
                brace_depth += 1;
                i += 1;
                continue;
            }
            if b == b'}' && brace_depth > 0 {
                brace_depth -= 1;
                i += 1;
                continue;
            }
            if brace_depth == 0 {
                if b == b'[' {
                    depth += 1;
                } else if b == b']' {
                    depth -= 1;
                    if depth == 0 {
                        return Some((&text[open_index + 1..i], i + 1));
                    }
                }
            }
            i += next_char_len(text, i);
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

fn find_environment_end(text: &str, from_index: usize, env_name: &str) -> usize {
    let pattern = format!(r"\\end\s*\{{\s*{}\s*\}}", regex::escape(env_name));
    if let Ok(re) = Regex::new(&pattern) {
        if let Some(m) = re.find(&text[from_index..]) {
            return from_index + m.end();
        }
    }
    text.len()
}

fn find_iffalse_end(text: &str, from_index: usize) -> usize {
    let fi_re = FI_RE.get_or_init(|| Regex::new(r"^\\fi").unwrap());
    let if_re = IF_RE.get_or_init(|| Regex::new(r"^\\if[a-zA-Z@]*").unwrap());
    let bytes = text.as_bytes();
    let mut depth = 1usize;
    let mut i = from_index;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%' && !is_escaped(bytes, i) {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += next_char_len(text, i);
            }
            continue;
        }
        if b == b'\\' {
            let rest = &text[i..];
            if let Some(m) = fi_re.find(rest) {
                let after = i + m.end();
                if !bytes.get(after).copied().is_some_and(is_latex_word_byte) {
                    depth -= 1;
                    i = after;
                    if depth == 0 {
                        return i;
                    }
                    continue;
                }
            }
            if let Some(m) = if_re.find(rest) {
                let after = i + m.end();
                if !bytes.get(after).copied().is_some_and(is_latex_word_byte) {
                    depth += 1;
                    i = after;
                    continue;
                }
            }
            i += 1;
            if i < bytes.len() {
                i += next_char_len(text, i);
            }
            continue;
        }
        i += next_char_len(text, i);
    }

    text.len()
}

fn find_newcommand_end(text: &str, start: usize, cmd_len: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut i = skip_ws_and_comments(text, start + cmd_len);
    if i >= bytes.len() {
        return None;
    }

    if bytes[i] == b'{' {
        let (_, end) = read_balanced_group(text, i, b'{', b'}', true)?;
        i = end;
    } else if bytes[i] == b'\\' {
        i += 1;
        if i < bytes.len() && is_latex_word_byte(bytes[i]) {
            while i < bytes.len() && is_latex_word_byte(bytes[i]) {
                i += 1;
            }
        } else if i < bytes.len() {
            i += next_char_len(text, i);
        }
    } else {
        return None;
    }

    i = skip_ws_and_comments(text, i);
    if bytes.get(i) == Some(&b'[') {
        let (_, end) = read_balanced_group(text, i, b'[', b']', true)?;
        i = skip_ws_and_comments(text, end);
    }
    if bytes.get(i) == Some(&b'[') {
        let (_, end) = read_balanced_group(text, i, b'[', b']', true)?;
        i = skip_ws_and_comments(text, end);
    }
    if bytes.get(i) != Some(&b'{') {
        return None;
    }
    let (_, end) = read_balanced_group(text, i, b'{', b'}', true)?;
    Some(end)
}

fn find_def_end(text: &str, start: usize, cmd_len: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut i = skip_ws_and_comments(text, start + cmd_len);
    if bytes.get(i) != Some(&b'\\') {
        return None;
    }
    i += 1;
    if i < bytes.len() && is_latex_word_byte(bytes[i]) {
        while i < bytes.len() && is_latex_word_byte(bytes[i]) {
            i += 1;
        }
    } else if i < bytes.len() {
        i += next_char_len(text, i);
    }

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%' && !is_escaped(bytes, i) {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += next_char_len(text, i);
            }
            continue;
        }
        if b == b'\\' {
            i += 1;
            if i < bytes.len() {
                i += next_char_len(text, i);
            }
            continue;
        }
        if b == b'{' {
            let (_, end) = read_balanced_group(text, i, b'{', b'}', true)?;
            return Some(end);
        }
        i += next_char_len(text, i);
    }

    None
}

fn match_command_word_boundary(re: &Regex, text: &str, pos: usize) -> Option<(usize, String)> {
    let rest = &text[pos..];
    let caps = re.captures(rest)?;
    let full = caps.get(0)?;
    let after = pos + full.end();
    if text
        .as_bytes()
        .get(after)
        .copied()
        .is_some_and(is_latex_word_byte)
    {
        return None;
    }
    let captured = caps.get(1).map_or("", |m| m.as_str()).to_string();
    Some((full.end(), captured))
}

fn preprocess_latex(content: &str) -> (String, HashSet<usize>) {
    let normalized = normalize_newlines(content);
    let mut masked_bytes = normalized.as_bytes().to_vec();
    let mut comment_only_lines = HashSet::new();

    for (line_idx, line) in normalized.split('\n').enumerate() {
        if line.trim_start().starts_with('%') {
            comment_only_lines.insert(line_idx + 1);
        }
    }

    let env_re = IGNORED_ENV_RE
        .get_or_init(|| Regex::new(r"^\\begin\s*\{\s*(verbatim\*?|lstlisting|comment)\s*\}").unwrap());
    let iffalse_re = IFFALSE_RE.get_or_init(|| Regex::new(r"^\\iffalse").unwrap());
    let newcmd_re = NEWCOMMAND_RE
        .get_or_init(|| Regex::new(r"^\\(?:(?:re)?newcommand|providecommand)\*?").unwrap());
    let def_re = DEF_RE.get_or_init(|| Regex::new(r"^\\(?:g|e|x)?def").unwrap());
    let verb_re = VERB_RE.get_or_init(|| Regex::new(r"^\\verb\*?([^\s*a-zA-Z])").unwrap());

    let bytes = normalized.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%' && !is_escaped(bytes, i) {
            let start = i;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += next_char_len(&normalized, i);
            }
            mask_range_preserving_newlines(&mut masked_bytes, start, i);
            continue;
        }
        if b == b'\\' {
            let rest = &normalized[i..];

            if let Some(caps) = env_re.captures(rest) {
                let full_len = caps.get(0).unwrap().end();
                let env_name = caps.get(1).unwrap().as_str();
                let end_index = find_environment_end(&normalized, i + full_len, env_name);
                mask_range_preserving_newlines(&mut masked_bytes, i, end_index);
                i = end_index;
                continue;
            }
            if let Some((full_len, _)) = match_command_word_boundary(iffalse_re, &normalized, i) {
                let end_index = find_iffalse_end(&normalized, i + full_len);
                mask_range_preserving_newlines(&mut masked_bytes, i, end_index);
                i = end_index;
                continue;
            }
            if let Some((full_len, _)) = match_command_word_boundary(newcmd_re, &normalized, i) {
                if let Some(end_index) = find_newcommand_end(&normalized, i, full_len) {
                    mask_range_preserving_newlines(&mut masked_bytes, i, end_index);
                    i = end_index;
                    continue;
                }
            }
            if let Some((full_len, _)) = match_command_word_boundary(def_re, &normalized, i) {
                if let Some(end_index) = find_def_end(&normalized, i, full_len) {
                    mask_range_preserving_newlines(&mut masked_bytes, i, end_index);
                    i = end_index;
                    continue;
                }
            }
            if let Some(caps) = verb_re.captures(rest) {
                let full_len = caps.get(0).unwrap().end();
                let delim = caps.get(1).unwrap().as_str();
                let search_from = i + full_len;
                let line_end = normalized[i..]
                    .find('\n')
                    .map_or(normalized.len(), |n| i + n);
                if let Some(rel_close) = normalized[search_from..line_end].find(delim) {
                    let close_end = search_from + rel_close + delim.len();
                    mask_range_preserving_newlines(&mut masked_bytes, i, close_end);
                    i = close_end;
                    continue;
                }
            }

            i += 1;
            if i < bytes.len() {
                i += next_char_len(&normalized, i);
            }
            continue;
        }
        i += next_char_len(&normalized, i);
    }

    let masked = String::from_utf8(masked_bytes).expect("mask preserves UTF-8 boundaries");
    (masked, comment_only_lines)
}

fn unwrap_latex_macros(input: &str) -> String {
    let texorpdf_re =
        TEXORPDF_RE.get_or_init(|| Regex::new(r"^\\texorpdfstring\s*").unwrap());
    let label_re = LABEL_RE.get_or_init(|| Regex::new(r"^\\label\s*").unwrap());
    let cmd_ws_re = CMD_WS_RE.get_or_init(|| Regex::new(r"^\\([a-zA-Z@]+)\s*").unwrap());

    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'\\' {
            let rest = &input[i..];

            if let Some(m) = texorpdf_re.find(rest) {
                let after_cmd = i + "\\texorpdfstring".len();
                if !bytes
                    .get(after_cmd)
                    .copied()
                    .is_some_and(is_latex_word_byte)
                {
                    let first_start = i + m.end();
                    if let Some((first_content, first_end)) =
                        read_balanced_group(input, first_start, b'{', b'}', false)
                    {
                        let mut second_start = first_end;
                        while second_start < bytes.len() && is_ws_byte(bytes[second_start]) {
                            second_start += 1;
                        }
                        if let Some((_, second_end)) =
                            read_balanced_group(input, second_start, b'{', b'}', false)
                        {
                            out.push_str(&unwrap_latex_macros(first_content));
                            i = second_end;
                            continue;
                        }
                    }
                }
            }

            if let Some(m) = label_re.find(rest) {
                let after_cmd = i + "\\label".len();
                if !bytes
                    .get(after_cmd)
                    .copied()
                    .is_some_and(is_latex_word_byte)
                {
                    if let Some((_, arg_end)) =
                        read_balanced_group(input, i + m.end(), b'{', b'}', false)
                    {
                        i = arg_end;
                        continue;
                    }
                }
            }

            if let Some(caps) = cmd_ws_re.captures(rest) {
                let cmd_name = caps.get(1).unwrap().as_str();
                if is_format_command(cmd_name) {
                    let arg_start = i + caps.get(0).unwrap().end();
                    if let Some((arg_content, arg_end)) =
                        read_balanced_group(input, arg_start, b'{', b'}', false)
                    {
                        out.push_str(&unwrap_latex_macros(arg_content));
                        i = arg_end;
                        continue;
                    }
                }
            }

            if i + 1 < bytes.len() {
                let next = bytes[i + 1];
                if next == b'\\' || next == b' ' {
                    out.push(' ');
                    i += 2;
                    continue;
                }
                if matches!(next, b'&' | b'%' | b'_' | b'$' | b'#' | b'{' | b'}') {
                    out.push(next as char);
                    i += 2;
                    continue;
                }
            }
        }

        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn extract_first_latex_label(text: &str) -> Option<String> {
    let label_re = LABEL_RE.get_or_init(|| Regex::new(r"^\\label\s*").unwrap());
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            let rest = &text[i..];
            if let Some(m) = label_re.find(rest) {
                let after_cmd = i + "\\label".len();
                if !bytes
                    .get(after_cmd)
                    .copied()
                    .is_some_and(is_latex_word_byte)
                {
                    if let Some((content, end)) =
                        read_balanced_group(text, i + m.end(), b'{', b'}', false)
                    {
                        let trimmed = content.trim();
                        if !trimmed.is_empty() {
                            return Some(trimmed.to_string());
                        }
                        i = end;
                        continue;
                    }
                }
            }
            i += 1;
            if i < bytes.len() {
                i += next_char_len(text, i);
            }
            continue;
        }
        i += next_char_len(text, i);
    }
    None
}

fn clean_latex_title(raw_title: &str) -> (String, Option<String>) {
    let label = extract_first_latex_label(raw_title);
    let unwrapped = unwrap_latex_macros(raw_title);
    (collapse_whitespace(&unwrapped), label)
}

fn find_next_heading_offset(masked: &str, from_index: usize) -> usize {
    let heading_re = HEADING_START_RE.get_or_init(|| {
        Regex::new(r"^\\(?:part|chapter|subsubsection|subsection|section|subparagraph|paragraph|frametitle)").unwrap()
    });
    let frame_re = BEGIN_FRAME_RE.get_or_init(|| Regex::new(r"^\\begin\s*\{\s*frame\s*\}").unwrap());
    let bytes = masked.as_bytes();
    let mut i = from_index;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            if match_command_word_boundary(heading_re, masked, i).is_some()
                || frame_re.is_match(&masked[i..])
            {
                return i;
            }
            i += 1;
            if i < bytes.len() {
                i += next_char_len(masked, i);
            }
            continue;
        }
        i += next_char_len(masked, i);
    }
    masked.len()
}

fn find_trailing_latex_label(
    masked: &str,
    line_starts: &[usize],
    comment_only_lines: &HashSet<usize>,
    after_offset: usize,
) -> Option<String> {
    let next_heading_offset = find_next_heading_offset(masked, after_offset);
    let closing_line = get_line_number_at(line_starts, after_offset.saturating_sub(1));
    let closing_line_end = line_starts.get(closing_line).copied().unwrap_or(masked.len());

    let same_line_limit = closing_line_end.min(next_heading_offset);
    if after_offset < same_line_limit {
        if let Some(lbl) = extract_first_latex_label(&masked[after_offset..same_line_limit]) {
            return Some(lbl);
        }
    }

    let mut non_comment_checked = 0usize;
    let mut line_num = closing_line + 1;
    while line_num <= line_starts.len() && non_comment_checked < 2 {
        let line_start = line_starts[line_num - 1];
        if line_start >= next_heading_offset {
            break;
        }
        let raw_line_end = line_starts.get(line_num).copied().unwrap_or(masked.len());
        let line_limit = raw_line_end.min(next_heading_offset);

        if !comment_only_lines.contains(&line_num) {
            non_comment_checked += 1;
            if let Some(lbl) = extract_first_latex_label(&masked[line_start..line_limit]) {
                return Some(lbl);
            }
        }
        line_num += 1;
    }

    None
}

/// Parses structural outline items from a LaTeX source document.
pub fn parse_latex_outline(content: &str, file_path: &str, file_name: &str) -> Vec<OutlineItem> {
    let (masked, comment_only_lines) = preprocess_latex(content);
    let line_starts = build_line_starts(&masked);
    let bytes = masked.as_bytes();
    let mut items = Vec::new();
    let mut line_counts = HashMap::new();

    let frame_re = BEGIN_FRAME_RE.get_or_init(|| Regex::new(r"^\\begin\s*\{\s*frame\s*\}").unwrap());
    let heading_re = HEADING_START_RE.get_or_init(|| {
        Regex::new(r"^\\(part|chapter|subsubsection|subsection|section|subparagraph|paragraph|frametitle)").unwrap()
    });

    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'\\' {
            i += next_char_len(&masked, i);
            continue;
        }

        let rest = &masked[i..];
        if let Some(m) = frame_re.find(rest) {
            let start_line = get_line_number_at(&line_starts, i);
            let mut cursor = skip_ws_and_comments(&masked, i + m.end());

            while bytes.get(cursor) == Some(&b'[') {
                if let Some((_, opt_end)) = read_balanced_group(&masked, cursor, b'[', b']', false) {
                    cursor = skip_ws_and_comments(&masked, opt_end);
                } else {
                    break;
                }
            }

            if bytes.get(cursor) == Some(&b'{') {
                if let Some((title_raw, title_end)) =
                    read_balanced_group(&masked, cursor, b'{', b'}', false)
                {
                    let (title, inner_label) = clean_latex_title(title_raw);
                    if !title.is_empty() {
                        let label = inner_label.or_else(|| {
                            find_trailing_latex_label(
                                &masked,
                                &line_starts,
                                &comment_only_lines,
                                title_end,
                            )
                        });
                        items.push(OutlineItem {
                            id: create_unique_item_id(file_path, start_line, &mut line_counts),
                            title,
                            level: 3,
                            line: start_line,
                            file_path: file_path.to_string(),
                            file_name: file_name.to_string(),
                            raw_command: Some("frame".to_string()),
                            kind_label: Some("Frame".to_string()),
                            label,
                            starred: None,
                        });
                    }
                    i = title_end;
                    continue;
                }
            }
            i += m.end();
            continue;
        }

        if let Some((full_len, command)) = match_command_word_boundary(heading_re, &masked, i) {
            let start_line = get_line_number_at(&line_starts, i);
            let mut cursor = i + full_len;
            while cursor < bytes.len() && is_ws_byte(bytes[cursor]) {
                cursor += 1;
            }

            let mut starred = false;
            if bytes.get(cursor) == Some(&b'*') {
                starred = true;
                cursor += 1;
            }

            cursor = skip_ws_and_comments(&masked, cursor);
            if bytes.get(cursor) == Some(&b'[') {
                if let Some((_, short_end)) = read_balanced_group(&masked, cursor, b'[', b']', false)
                {
                    cursor = skip_ws_and_comments(&masked, short_end);
                }
            }

            if bytes.get(cursor) == Some(&b'{') {
                if let Some((title_raw, title_end)) =
                    read_balanced_group(&masked, cursor, b'{', b'}', false)
                {
                    let (title, inner_label) = clean_latex_title(title_raw);
                    if !title.is_empty() {
                        if let Some(meta) = section_meta(&command) {
                            let label = inner_label.or_else(|| {
                                find_trailing_latex_label(
                                    &masked,
                                    &line_starts,
                                    &comment_only_lines,
                                    title_end,
                                )
                            });
                            items.push(OutlineItem {
                                id: create_unique_item_id(file_path, start_line, &mut line_counts),
                                title,
                                level: meta.level,
                                line: start_line,
                                file_path: file_path.to_string(),
                                file_name: file_name.to_string(),
                                raw_command: Some(command),
                                kind_label: Some(meta.kind_label.to_string()),
                                label,
                                starred: starred.then_some(true),
                            });
                        }
                    }
                    i = title_end;
                    continue;
                }
            }
            i += full_len;
            continue;
        }

        i += 1;
        if i < bytes.len() {
            i += next_char_len(&masked, i);
        }
    }

    items
}
