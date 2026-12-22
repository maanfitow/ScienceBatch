use serde::{Deserialize, Serialize};

/// Plain-text expansion of an LSP/Monaco snippet with UTF-16 code-unit cursor offsets
/// suitable for mobile/Kotlin editors that do not ship a full snippet engine.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlainSnippetExpansion {
    pub plain_text: String,
    pub cursor_offset: usize,
    pub selection_end_offset: usize,
}

#[derive(Default)]
struct ExpansionState {
    out: String,
    utf16_len: usize,
    first_tabstop: Option<(usize, usize)>,
    zero_tabstop: Option<(usize, usize)>,
}

impl ExpansionState {
    fn push_str(&mut self, s: &str) {
        self.out.push_str(s);
        self.utf16_len += s.encode_utf16().count();
    }

    fn push_char(&mut self, ch: char) {
        self.out.push(ch);
        self.utf16_len += ch.len_utf16();
    }

    fn record_tabstop(&mut self, index: usize, start: usize, end: usize) {
        if index == 1 && self.first_tabstop.is_none() {
            self.first_tabstop = Some((start, end));
        } else if index == 0 && self.zero_tabstop.is_none() {
            self.zero_tabstop = Some((start, end));
        }
    }
}

fn parse_digits(bytes: &[u8], start: usize) -> (Option<usize>, usize) {
    let mut i = start;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == start {
        return (None, start);
    }
    let parsed = std::str::from_utf8(&bytes[start..i])
        .ok()
        .and_then(|s| s.parse::<usize>().ok());
    (parsed, i)
}

fn first_choice_option(raw: &str) -> String {
    let mut out = String::new();
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(&next) = chars.peek() {
                if matches!(next, ',' | '|' | '\\' | '$') {
                    out.push(next);
                    chars.next();
                    continue;
                }
            }
        }
        if ch == ',' || ch == '|' {
            break;
        }
        out.push(ch);
    }
    out
}

fn expand_range(snippet: &str, mut pos: usize, stop_at_brace: bool, state: &mut ExpansionState) -> usize {
    let bytes = snippet.as_bytes();
    while pos < bytes.len() {
        let ch = snippet[pos..].chars().next().unwrap();
        let ch_len = ch.len_utf8();

        if stop_at_brace && ch == '}' {
            return pos + 1;
        }

        if ch == '\\' && pos + 1 < bytes.len() {
            let next = snippet[pos + 1..].chars().next().unwrap();
            if next == '$' || next == '}' || next == '\\' || (stop_at_brace && next == ',') {
                state.push_char(next);
                pos += 1 + next.len_utf8();
                continue;
            }
            state.push_char('\\');
            pos += 1;
            continue;
        }

        if ch == '$' {
            // Bare tabstop: $0, $1, ...
            let (digits, after_digits) = parse_digits(bytes, pos + 1);
            if let Some(index) = digits {
                let cursor = state.utf16_len;
                state.record_tabstop(index, cursor, cursor);
                pos = after_digits;
                continue;
            }

            // Braced tabstop / placeholder / choice: ${N}, ${N:...}, ${N|a,b|}
            if pos + 1 < bytes.len() && bytes[pos + 1] == b'{' {
                let (braced_digits, after_idx) = parse_digits(bytes, pos + 2);
                if let Some(index) = braced_digits {
                    if after_idx < bytes.len() {
                        match bytes[after_idx] {
                            b'}' => {
                                let cursor = state.utf16_len;
                                state.record_tabstop(index, cursor, cursor);
                                pos = after_idx + 1;
                                continue;
                            }
                            b':' => {
                                let start = state.utf16_len;
                                let next_pos = expand_range(snippet, after_idx + 1, true, state);
                                let end = state.utf16_len;
                                state.record_tabstop(index, start, end);
                                pos = next_pos;
                                continue;
                            }
                            b'|' => {
                                let mut end_pipe = after_idx + 1;
                                let mut escaped = false;
                                while end_pipe < bytes.len() {
                                    let b = bytes[end_pipe];
                                    if escaped {
                                        escaped = false;
                                        end_pipe += 1;
                                        continue;
                                    }
                                    if b == b'\\' {
                                        escaped = true;
                                        end_pipe += 1;
                                        continue;
                                    }
                                    if b == b'|'
                                        && end_pipe + 1 < bytes.len()
                                        && bytes[end_pipe + 1] == b'}'
                                    {
                                        break;
                                    }
                                    end_pipe += 1;
                                }
                                if end_pipe + 1 < bytes.len()
                                    && bytes[end_pipe] == b'|'
                                    && bytes[end_pipe + 1] == b'}'
                                {
                                    let raw_choices = &snippet[after_idx + 1..end_pipe];
                                    let choice = first_choice_option(raw_choices);
                                    let start = state.utf16_len;
                                    state.push_str(&choice);
                                    let end = state.utf16_len;
                                    state.record_tabstop(index, start, end);
                                    pos = end_pipe + 2;
                                    continue;
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }

        state.push_char(ch);
        pos += ch_len;
    }

    pos
}

/// Converts an LSP/Monaco snippet into plain text and returns UTF-16 code-unit
/// selection bounds for the first tabstop (`$1`), falling back to `$0` or end of text.
pub fn expand_snippet_to_plain(snippet: &str) -> PlainSnippetExpansion {
    let mut state = ExpansionState::default();
    expand_range(snippet, 0, false, &mut state);
    let (cursor_offset, selection_end_offset) = state
        .first_tabstop
        .or(state.zero_tabstop)
        .unwrap_or((state.utf16_len, state.utf16_len));
    PlainSnippetExpansion {
        plain_text: state.out,
        cursor_offset,
        selection_end_offset,
    }
}
