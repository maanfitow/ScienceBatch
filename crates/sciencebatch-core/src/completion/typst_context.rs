use serde::{Deserialize, Serialize};

/// Lexical context classification at a cursor offset inside a Typst document.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum TypstContextKind {
    Text,
    MathInline,
    MathDisplay,
    Blocked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Text,
    MathInline,
    MathDisplay,
    Blocked,
}

impl From<Mode> for TypstContextKind {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Text => Self::Text,
            Mode::MathInline => Self::MathInline,
            Mode::MathDisplay => Self::MathDisplay,
            Mode::Blocked => Self::Blocked,
        }
    }
}

fn char_at(source: &str, byte_idx: usize) -> Option<char> {
    source.get(byte_idx..).and_then(|s| s.chars().next())
}

fn prev_char(source: &str, byte_idx: usize) -> Option<(usize, char)> {
    source.get(..byte_idx).and_then(|s| s.char_indices().next_back())
}

fn is_word_char(ch: Option<char>) -> bool {
    ch.is_some_and(|c| c.is_alphanumeric() || c == '_')
}

fn is_ident_start(ch: Option<char>) -> bool {
    ch.is_some_and(|c| c.is_alphabetic() || c == '_')
}

fn is_ident_cont(ch: Option<char>) -> bool {
    ch.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

fn is_ref_cont(ch: Option<char>) -> bool {
    ch.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == ':' || c == '-')
}

fn is_inside_math_identifier(source: &str, offset: usize) -> bool {
    let left = prev_char(source, offset).map(|(_, c)| c);
    let right = char_at(source, offset);
    if is_word_char(left) && is_word_char(right) {
        return true;
    }
    if is_word_char(left) && right == Some('.') {
        let next = char_at(source, offset + 1);
        if is_word_char(next) {
            return true;
        }
    }
    if left == Some('.') && is_word_char(right) {
        if let Some((dot_idx, _)) = prev_char(source, offset) {
            let before_dot = prev_char(source, dot_idx).map(|(_, c)| c);
            if is_word_char(before_dot) {
                return true;
            }
        }
    }
    false
}

fn is_url_start(source: &str, start: usize) -> bool {
    let Some(slice) = source.get(start..) else {
        return false;
    };
    let mut chars = slice.char_indices();
    let Some((_, first)) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic() {
        return false;
    }
    let mut count = 1usize;
    for (idx, ch) in chars {
        if idx >= 256 || count >= 256 {
            return false;
        }
        if ch == ':' {
            return slice.get(idx..).is_some_and(|rest| rest.starts_with("://"));
        }
        if !(ch.is_ascii_alphanumeric() || matches!(ch, '+' | '.' | '-')) {
            return false;
        }
        count += 1;
    }
    false
}

fn skip_block_comment(source: &str, start: usize) -> (usize, bool) {
    let mut depth = 1usize;
    let mut j = start + 2;
    let bytes = source.as_bytes();
    while j < bytes.len() && depth > 0 {
        if bytes[j..].starts_with(b"/*") {
            depth += 1;
            j += 2;
        } else if bytes[j..].starts_with(b"*/") {
            depth -= 1;
            j += 2;
        } else if let Some(ch) = char_at(source, j) {
            j += ch.len_utf8();
        } else {
            break;
        }
    }
    (j, depth == 0)
}

fn skip_string(source: &str, start: usize) -> (usize, bool) {
    let mut j = start + 1;
    while let Some(ch) = char_at(source, j) {
        if ch == '\\' {
            j += 1;
            if let Some(escaped) = char_at(source, j) {
                j += escaped.len_utf8();
            }
            continue;
        }
        if ch == '"' {
            return (j + 1, true);
        }
        j += ch.len_utf8();
    }
    (source.len(), false)
}

fn skip_raw_span(source: &str, start: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut n = 1usize;
    while start + n < bytes.len() && bytes[start + n] == b'`' {
        n += 1;
    }
    let marker = &source[start..start + n];
    let end = source[start + n..].find(marker)?;
    Some(start + n + end + n)
}

fn skip_escape(source: &str, start: usize) -> Option<usize> {
    let after_slash = start + 1;
    let next = char_at(source, after_slash)?;
    Some(after_slash + next.len_utf8())
}

fn find_equation_close(source: &str, start: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"//") {
            let nl = source[i..].find('\n')?;
            i = i + nl + 1;
            continue;
        }
        if bytes[i..].starts_with(b"/*") {
            let (end, closed) = skip_block_comment(source, i);
            if !closed {
                return None;
            }
            i = end;
            continue;
        }
        let ch = char_at(source, i)?;
        if ch == '"' {
            let (end, _closed) = skip_string(source, i);
            i = end;
            continue;
        }
        if ch == '`' {
            i = skip_raw_span(source, i)?;
            continue;
        }
        if ch == '\\' {
            i = skip_escape(source, i).unwrap_or(source.len());
            continue;
        }
        if ch == '$' {
            return Some(i);
        }
        i += ch.len_utf8();
    }
    None
}

fn consume_balanced(source: &str, start: usize, open: char, close: char) -> Option<usize> {
    if char_at(source, start) != Some(open) {
        return None;
    }
    let bytes = source.as_bytes();
    let mut groups = Vec::new();
    let mut i = start;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"//") {
            let nl = source[i..].find('\n')?;
            i = i + nl + 1;
            continue;
        }
        if bytes[i..].starts_with(b"/*") {
            let (end, closed) = skip_block_comment(source, i);
            if !closed {
                return None;
            }
            i = end;
            continue;
        }
        let ch = char_at(source, i)?;
        if ch == '"' {
            let (end, closed) = skip_string(source, i);
            if !closed {
                return None;
            }
            i = end;
            continue;
        }
        if ch == '`' {
            i = skip_raw_span(source, i)?;
            continue;
        }
        if ch == '\\' {
            i = skip_escape(source, i).unwrap_or(source.len());
            continue;
        }
        match ch {
            '[' => groups.push(']'),
            '{' => groups.push('}'),
            '(' => groups.push(')'),
            ']' | '}' | ')' => {
                if groups.last().copied() != Some(ch) {
                    return None;
                }
                groups.pop();
                if groups.is_empty() {
                    return if ch == close { Some(i + 1) } else { None };
                }
            }
            _ => {}
        }
        i += ch.len_utf8();
    }
    None
}

fn consume_code_statement(source: &str, start: usize) -> usize {
    let bytes = source.as_bytes();
    let mut groups = Vec::new();
    let mut i = start;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"//") {
            let nl = source[i..].find('\n');
            if groups.is_empty() {
                return nl.map_or(source.len(), |n| i + n);
            }
            match nl {
                Some(n) => {
                    i = i + n + 1;
                    continue;
                }
                None => return source.len(),
            }
        }
        if bytes[i..].starts_with(b"/*") {
            let (end, closed) = skip_block_comment(source, i);
            if !closed {
                return source.len();
            }
            i = end;
            continue;
        }
        let Some(ch) = char_at(source, i) else {
            break;
        };
        if ch == '"' {
            let (end, _closed) = skip_string(source, i);
            i = end;
            continue;
        }
        if ch == '`' {
            match skip_raw_span(source, i) {
                Some(end) => {
                    i = end;
                    continue;
                }
                None => return source.len(),
            }
        }
        if ch == '\\' {
            i = skip_escape(source, i).unwrap_or(source.len());
            continue;
        }
        if ch == '\n' && groups.is_empty() {
            let mut prev_idx = i;
            while prev_idx > start {
                let Some((p, pch)) = prev_char(source, prev_idx) else {
                    break;
                };
                if pch == ' ' || pch == '\t' || pch == '\r' {
                    prev_idx = p;
                } else {
                    if matches!(pch, '=' | '+' | '*' | '/' | ',' | ':' | '\\' | '-') {
                        prev_idx = usize::MAX;
                    }
                    break;
                }
            }
            if prev_idx == usize::MAX {
                i += 1;
                continue;
            }
            return i;
        }
        match ch {
            '[' => groups.push(']'),
            '{' => groups.push('}'),
            '(' => groups.push(')'),
            ']' | '}' | ')' => {
                if groups.last().copied() == Some(ch) {
                    groups.pop();
                }
            }
            _ => {}
        }
        i += ch.len_utf8();
    }
    source.len()
}

fn has_unclosed_group_before(source: &str, offset: usize) -> bool {
    let bytes = source.as_bytes();
    let mut stack: Vec<(char, usize)> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"//") {
            match source[i..].find('\n') {
                Some(nl) => i = i + nl + 1,
                None => i = source.len(),
            }
            continue;
        }
        if bytes[i..].starts_with(b"/*") {
            let (end, closed) = skip_block_comment(source, i);
            if !closed {
                return end >= offset;
            }
            i = end;
            continue;
        }
        let Some(ch) = char_at(source, i) else {
            break;
        };
        if ch == '"' {
            let (end, _closed) = skip_string(source, i);
            i = end;
            continue;
        }
        if ch == '`' {
            match skip_raw_span(source, i) {
                Some(end) => {
                    i = end;
                    continue;
                }
                None => return i >= offset,
            }
        }
        if ch == '\\' {
            i = skip_escape(source, i).unwrap_or(source.len());
            continue;
        }
        match ch {
            '[' => stack.push((']', i)),
            '{' => stack.push(('}', i)),
            '(' => stack.push((')', i)),
            ']' | '}' | ')' => {
                if stack.last().map(|(c, _)| *c) != Some(ch) {
                    return i < offset;
                }
                stack.pop();
            }
            _ => {}
        }
        i += ch.len_utf8();
    }
    stack.iter().any(|(_, idx)| *idx < offset)
}

const CODE_KEYWORDS: &[&str] = &[
    "let", "set", "show", "import", "include", "if", "else", "for", "while", "return", "break",
    "continue", "context", "not",
];

/// Conservative Typst lexer matching `src/editor/writing/typstContext.ts`.
/// `offset` is a UTF-8 byte index on a character boundary inside `source`.
pub fn classify_typst_context(source: &str, offset: usize) -> TypstContextKind {
    if offset > source.len() || !source.is_char_boundary(offset) {
        return TypstContextKind::Blocked;
    }
    if has_unclosed_group_before(source, offset) {
        return TypstContextKind::Blocked;
    }

    let bytes = source.as_bytes();
    let mut mode = Mode::Text;
    let mut math_start: Option<usize> = None;
    let mut stack: Vec<(char, Mode)> = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        let Some(c) = char_at(source, i) else {
            break;
        };
        if offset == i && c != '#' {
            if mode == Mode::Blocked {
                return TypstContextKind::Blocked;
            }
            if matches!(mode, Mode::MathInline | Mode::MathDisplay)
                && is_inside_math_identifier(source, offset)
            {
                return TypstContextKind::Blocked;
            }
            return mode.into();
        }
        if mode == Mode::Blocked {
            mode = stack.last().map_or(Mode::Text, |(_, m)| *m);
        }

        if bytes[i..].starts_with(b"/*") {
            let (j, closed) = skip_block_comment(source, i);
            if !closed {
                return TypstContextKind::Blocked;
            }
            if offset > i && offset <= j {
                return TypstContextKind::Blocked;
            }
            i = j;
            continue;
        }
        if bytes[i..].starts_with(b"//") {
            let j = source[i..].find('\n').map_or(source.len(), |n| i + n);
            if offset > i && offset <= j {
                return TypstContextKind::Blocked;
            }
            i = if j < source.len() { j + 1 } else { j };
            continue;
        }
        if c == '"' {
            let (j, closed) = skip_string(source, i);
            if offset > i && offset < j {
                return TypstContextKind::Blocked;
            }
            if !closed || offset == j {
                return TypstContextKind::Blocked;
            }
            i = j;
            continue;
        }
        if c == '`' {
            let Some(j) = skip_raw_span(source, i) else {
                return TypstContextKind::Blocked;
            };
            if offset > i && offset <= j {
                return TypstContextKind::Blocked;
            }
            i = j;
            continue;
        }
        if c == '$' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j] == b'$' {
                j += 1;
            }
            if j - i != 1 {
                return TypstContextKind::Blocked;
            }
            if offset > i && offset < j {
                return TypstContextKind::Blocked;
            }
            if mode == Mode::Text {
                let Some(close) = find_equation_close(source, j) else {
                    return TypstContextKind::Blocked;
                };
                let start_ws = char_at(source, j).is_some_and(char::is_whitespace);
                let end_ws = prev_char(source, close).is_some_and(|(_, ch)| ch.is_whitespace());
                mode = if start_ws && end_ws {
                    Mode::MathDisplay
                } else {
                    Mode::MathInline
                };
                math_start = Some(i);
            } else if matches!(mode, Mode::MathInline | Mode::MathDisplay) {
                let Some(ms) = math_start else {
                    return TypstContextKind::Blocked;
                };
                let start_ws = char_at(source, ms + 1).is_some_and(char::is_whitespace);
                let end_ws = prev_char(source, i).is_some_and(|(_, ch)| ch.is_whitespace());
                let expected_display = start_ws && end_ws;
                if expected_display != (mode == Mode::MathDisplay) {
                    return TypstContextKind::Blocked;
                }
                mode = Mode::Text;
                math_start = None;
            } else {
                return TypstContextKind::Blocked;
            }
            i = j;
            continue;
        }
        if c == '\\' {
            let Some(j) = skip_escape(source, i) else {
                return TypstContextKind::Blocked;
            };
            if offset > i && offset < j {
                return TypstContextKind::Blocked;
            }
            i = j;
            continue;
        }
        if mode == Mode::Text && c == '<' {
            if let Some(rel_close) = source[i + 1..].find('>') {
                let close = i + 1 + rel_close;
                let inner = &source[i + 1..close];
                if !inner
                    .chars()
                    .any(|ch| ch.is_whitespace() || ch == '<' || ch == '>')
                {
                    if offset > i && offset <= close + 1 {
                        return TypstContextKind::Blocked;
                    }
                    i = close + 1;
                    continue;
                }
            }
        }
        if mode == Mode::Text && c == '@' && is_word_char(char_at(source, i + 1)) {
            let mut j = i + 1;
            while let Some(ch) = char_at(source, j) {
                if is_ref_cont(Some(ch)) {
                    j += ch.len_utf8();
                } else {
                    break;
                }
            }
            if offset > i && offset <= j {
                return TypstContextKind::Blocked;
            }
            i = j;
            continue;
        }
        if mode == Mode::Text && is_url_start(source, i) {
            let mut j = i;
            while let Some(ch) = char_at(source, j) {
                if ch.is_whitespace() || matches!(ch, '<' | '>' | '(' | ')' | '[' | ']' | '{' | '}')
                {
                    break;
                }
                j += ch.len_utf8();
            }
            if offset > i && offset <= j {
                return TypstContextKind::Blocked;
            }
            i = j;
            continue;
        }
        if c == '#' {
            let mut j = i + 1;
            if !is_ident_start(char_at(source, j)) {
                return TypstContextKind::Blocked;
            }
            while let Some(ch) = char_at(source, j) {
                if is_ident_cont(Some(ch)) {
                    j += ch.len_utf8();
                } else {
                    break;
                }
            }
            let kw_end = j;
            while char_at(source, j) == Some('.') && is_ident_start(char_at(source, j + 1)) {
                j += 1;
                while let Some(ch) = char_at(source, j) {
                    if is_ident_cont(Some(ch)) {
                        j += ch.len_utf8();
                    } else {
                        break;
                    }
                }
            }
            let mut lookahead = j;
            while let Some(ch) = char_at(source, lookahead) {
                if ch.is_whitespace() && ch != '\n' {
                    lookahead += ch.len_utf8();
                } else {
                    break;
                }
            }
            if char_at(source, lookahead) == Some('(') {
                let Some(parsed) = consume_balanced(source, lookahead, '(', ')') else {
                    return TypstContextKind::Blocked;
                };
                j = parsed;
                lookahead = j;
                while let Some(ch) = char_at(source, lookahead) {
                    if ch.is_whitespace() && ch != '\n' {
                        lookahead += ch.len_utf8();
                    } else {
                        break;
                    }
                }
            }
            let keyword = &source[i + 1..kw_end];
            if CODE_KEYWORDS.contains(&keyword) {
                j = consume_code_statement(source, i + 1);
            } else if char_at(source, lookahead) == Some('[') {
                if consume_balanced(source, lookahead, '[', ']').is_none() {
                    return TypstContextKind::Blocked;
                }
                if offset == lookahead {
                    return TypstContextKind::Blocked;
                }
                if offset >= i && offset < lookahead {
                    return TypstContextKind::Blocked;
                }
                i = lookahead + 1;
                stack.push((']', mode));
                mode = Mode::Text;
                continue;
            } else if char_at(source, lookahead) == Some('=')
                || source[lookahead..].starts_with("+=")
                || source[lookahead..].starts_with("-=")
            {
                j = consume_code_statement(source, i + 1);
            }
            if offset >= i && offset < j {
                return TypstContextKind::Blocked;
            }
            i = j;
            continue;
        }
        match c {
            '[' => stack.push((']', mode)),
            '{' => stack.push(('}', mode)),
            '(' => stack.push((')', mode)),
            ']' | '}' | ')' => {
                let Some((expected, prev_mode)) = stack.last().copied() else {
                    return TypstContextKind::Blocked;
                };
                if expected != c {
                    return TypstContextKind::Blocked;
                }
                stack.pop();
                mode = prev_mode;
            }
            _ => {}
        }
        i += c.len_utf8();
    }

    if offset == source.len() {
        if matches!(mode, Mode::MathInline | Mode::MathDisplay) {
            return TypstContextKind::Blocked;
        }
        return if stack.is_empty() {
            mode.into()
        } else {
            TypstContextKind::Blocked
        };
    }

    TypstContextKind::Blocked
}
