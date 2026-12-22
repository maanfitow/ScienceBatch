use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use regex::Regex;

use super::catalog::{latex_commands, latex_environments};
use super::extract::{extract_bibtex_keys, extract_latex_labels};
use super::{
    byte_idx_to_utf16_col, filter_bib_files, filter_cls_files, filter_image_files,
    filter_subfiles, get_line_str, make_item, utf16_col_to_byte_idx, CompletionDocFormat,
    CompletionKind, CompletionRequest, CompletionResponse, HoverRequest, HoverResponse,
};

static REF_RE: OnceLock<Regex> = OnceLock::new();
static CITE_RE: OnceLock<Regex> = OnceLock::new();
static IMG_RE: OnceLock<Regex> = OnceLock::new();
static BIB_RE: OnceLock<Regex> = OnceLock::new();
static CLS_RE: OnceLock<Regex> = OnceLock::new();
static INPUT_RE: OnceLock<Regex> = OnceLock::new();
static FONT_RE: OnceLock<Regex> = OnceLock::new();
static CMD_RE: OnceLock<Regex> = OnceLock::new();
static WORD_RE: OnceLock<Regex> = OnceLock::new();

fn latex_command_i18n_key(name: &str) -> String {
    match name {
        "\\item[]" => "item_opt".to_string(),
        "\\left(" => "left_paren".to_string(),
        "\\left[" => "left_bracket".to_string(),
        "\\left\\{" => "left_brace".to_string(),
        "\\left|" => "left_bar".to_string(),
        "\\left\\|" => "left_double_bar".to_string(),
        "\\entry*" => "entry_star".to_string(),
        _ => name
            .strip_prefix('\\')
            .unwrap_or(name)
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
            .collect(),
    }
}

fn latex_environment_i18n_key(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for ch in name.chars() {
        if ch == '*' {
            out.push_str("_star");
        } else if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    out
}

fn is_word_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn find_word_bounds_at_byte(line: &str, byte_idx: usize) -> Option<(&str, usize, usize)> {
    let mut start = byte_idx.min(line.len());
    while start > 0 {
        if let Some((prev, ch)) = line[..start].char_indices().next_back() {
            if is_word_char(ch) {
                start = prev;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    let mut end = byte_idx.min(line.len());
    while end < line.len() {
        if let Some(ch) = line[end..].chars().next() {
            if is_word_char(ch) {
                end += ch.len_utf8();
            } else {
                break;
            }
        } else {
            break;
        }
    }
    if start < end {
        Some((&line[start..end], start, end))
    } else {
        None
    }
}

pub fn complete_latex(req: &CompletionRequest) -> CompletionResponse {
    let Some(line_str) = get_line_str(&req.source, req.line) else {
        return CompletionResponse::empty("out_of_range");
    };
    let cursor_byte = utf16_col_to_byte_idx(line_str, req.column);
    let end_col = byte_idx_to_utf16_col(line_str, cursor_byte);
    let text_until = &line_str[..cursor_byte];

    // Case A: \ref{ or \eqref{ -> dynamically scan \label{...} in document
    let ref_re = REF_RE.get_or_init(|| Regex::new(r"\\(eq)?ref\{([^}]*)$").unwrap());
    if let Some(caps) = ref_re.captures(text_until) {
        let prefix = caps.get(2).map_or("", |m| m.as_str());
        let start_col = byte_idx_to_utf16_col(line_str, cursor_byte - prefix.len());
        let items = extract_latex_labels(&req.source)
            .into_iter()
            .enumerate()
            .map(|(idx, lbl)| {
                let mut params = BTreeMap::new();
                params.insert("label".to_string(), lbl.clone());
                make_item(
                    lbl.clone(),
                    CompletionKind::Reference,
                    lbl.clone(),
                    false,
                    start_col,
                    end_col,
                    format!("00_ref_{idx:03}_{lbl}"),
                    lbl.clone(),
                    "Document label reference".to_string(),
                    format!("Reference label: \\label{{{lbl}}}"),
                    Some("completion.latex.refDetail".to_string()),
                    Some("completion.latex.refDocumentation".to_string()),
                    params,
                    CompletionDocFormat::Plain,
                )
            })
            .collect();
        return CompletionResponse {
            items,
            trigger_context: "ref".to_string(),
        };
    }

    // Case B: \cite family (comma-separated multi-keys supported) -> project .bib + inline entries
    let cite_re = CITE_RE
        .get_or_init(|| Regex::new(r"\\(?:[a-zA-Z]*cite[a-zA-Z]*)\*?(?:\[[^\]]*\])*\{([^}]*)$").unwrap());
    if let Some(caps) = cite_re.captures(text_until) {
        let raw_inside = caps.get(1).map_or("", |m| m.as_str());
        let after_comma = raw_inside.rsplit(',').next().unwrap_or(raw_inside);
        let active_prefix = after_comma.trim_start();
        let start_col = byte_idx_to_utf16_col(line_str, cursor_byte - active_prefix.len());

        let mut seen = BTreeSet::new();
        let mut keys = Vec::new();
        for key in req
            .bib_keys
            .iter()
            .map(|s| s.trim())
            .chain(extract_bibtex_keys(&req.source).iter().map(|s| s.as_str()))
        {
            if !key.is_empty() && seen.insert(key.to_string()) {
                keys.push(key.to_string());
            }
        }
        // Fallback: keep raw inline scan deterministic and deduplicated
        let items = keys
            .into_iter()
            .enumerate()
            .map(|(idx, cit)| {
                let mut params = BTreeMap::new();
                params.insert("key".to_string(), cit.clone());
                make_item(
                    cit.clone(),
                    CompletionKind::Value,
                    cit.clone(),
                    false,
                    start_col,
                    end_col,
                    format!("00_cite_{idx:03}_{cit}"),
                    cit.clone(),
                    "BibTeX citation key".to_string(),
                    format!("Cite BibTeX entry: {cit}"),
                    Some("completion.latex.citeDetail".to_string()),
                    Some("completion.latex.citeDocumentation".to_string()),
                    params,
                    CompletionDocFormat::Plain,
                )
            })
            .collect();
        return CompletionResponse {
            items,
            trigger_context: "cite".to_string(),
        };
    }

    // Case C: \includegraphics{ -> project image assets
    let img_re = IMG_RE
        .get_or_init(|| Regex::new(r"\\includegraphics(?:\[[^\]]*\])?\{([^}]*)$").unwrap());
    if let Some(caps) = img_re.captures(text_until) {
        let prefix = caps.get(1).map_or("", |m| m.as_str());
        let start_col = byte_idx_to_utf16_col(line_str, cursor_byte - prefix.len());
        let items = filter_image_files(&req.project_files)
            .into_iter()
            .enumerate()
            .map(|(idx, img_path)| {
                let mut params = BTreeMap::new();
                params.insert("path".to_string(), img_path.clone());
                make_item(
                    img_path.clone(),
                    CompletionKind::File,
                    img_path.clone(),
                    false,
                    start_col,
                    end_col,
                    format!("00_img_{idx:03}_{img_path}"),
                    img_path.clone(),
                    "Project image asset".to_string(),
                    format!("Insert image asset: {img_path}"),
                    Some("completion.latex.imageDetail".to_string()),
                    Some("completion.latex.imageDocumentation".to_string()),
                    params,
                    CompletionDocFormat::Plain,
                )
            })
            .collect();
        return CompletionResponse {
            items,
            trigger_context: "image".to_string(),
        };
    }

    // Case D: \bibliography{ or \addbibresource{ -> project .bib files
    let bib_re =
        BIB_RE.get_or_init(|| Regex::new(r"\\(?:bibliography|addbibresource)\{([^}]*)$").unwrap());
    if let Some(caps) = bib_re.captures(text_until) {
        let prefix = caps.get(1).map_or("", |m| m.as_str());
        let start_col = byte_idx_to_utf16_col(line_str, cursor_byte - prefix.len());
        let strip_ext = text_until.contains("\\bibliography{");
        let items = filter_bib_files(&req.project_files)
            .into_iter()
            .enumerate()
            .map(|(idx, b_path)| {
                let insert_value = if strip_ext {
                    b_path.strip_suffix(".bib").unwrap_or(&b_path).to_string()
                } else {
                    b_path.clone()
                };
                let mut params = BTreeMap::new();
                params.insert("path".to_string(), b_path.clone());
                make_item(
                    b_path.clone(),
                    CompletionKind::File,
                    insert_value,
                    false,
                    start_col,
                    end_col,
                    format!("00_bib_{idx:03}_{b_path}"),
                    b_path.clone(),
                    "Project bibliography file (.bib)".to_string(),
                    format!("Bibliography file: {b_path}"),
                    Some("completion.latex.bibDetail".to_string()),
                    Some("completion.latex.bibDocumentation".to_string()),
                    params,
                    CompletionDocFormat::Plain,
                )
            })
            .collect();
        return CompletionResponse {
            items,
            trigger_context: "bibliography".to_string(),
        };
    }

    // Case E: \documentclass{ -> local .cls files (fall through if none exist)
    let cls_re =
        CLS_RE.get_or_init(|| Regex::new(r"\\documentclass(?:\[[^\]]*\])?\{([^}]*)$").unwrap());
    if let Some(caps) = cls_re.captures(text_until) {
        let cls_files = filter_cls_files(&req.project_files);
        if !cls_files.is_empty() {
            let prefix = caps.get(1).map_or("", |m| m.as_str());
            let start_col = byte_idx_to_utf16_col(line_str, cursor_byte - prefix.len());
            let items = cls_files
                .into_iter()
                .enumerate()
                .map(|(idx, c_path)| {
                    let class_name = c_path.strip_suffix(".cls").unwrap_or(&c_path).to_string();
                    let mut params = BTreeMap::new();
                    params.insert("path".to_string(), c_path.clone());
                    make_item(
                        class_name.clone(),
                        CompletionKind::Class,
                        class_name.clone(),
                        false,
                        start_col,
                        end_col,
                        format!("00_cls_{idx:03}_{class_name}"),
                        class_name.clone(),
                        "Local document class (.cls)".to_string(),
                        format!("Document class file: {c_path}"),
                        Some("completion.latex.clsDetail".to_string()),
                        Some("completion.latex.clsDocumentation".to_string()),
                        params,
                        CompletionDocFormat::Plain,
                    )
                })
                .collect();
            return CompletionResponse {
                items,
                trigger_context: "cls".to_string(),
            };
        }
    }

    // Case F: \input{ or \include{ -> project .tex subfiles
    let input_re = INPUT_RE.get_or_init(|| Regex::new(r"\\(?:input|include)\{([^}]*)$").unwrap());
    if let Some(caps) = input_re.captures(text_until) {
        let prefix = caps.get(1).map_or("", |m| m.as_str());
        let start_col = byte_idx_to_utf16_col(line_str, cursor_byte - prefix.len());
        let items = filter_subfiles(&req.project_files, "latex")
            .into_iter()
            .enumerate()
            .map(|(idx, s_file)| {
                let mut params = BTreeMap::new();
                params.insert("path".to_string(), s_file.clone());
                make_item(
                    s_file.clone(),
                    CompletionKind::File,
                    s_file.clone(),
                    false,
                    start_col,
                    end_col,
                    format!("00_sub_{idx:03}_{s_file}"),
                    s_file.clone(),
                    "Project LaTeX subfile".to_string(),
                    format!("Include LaTeX file: {s_file}"),
                    Some("completion.latex.subfileDetail".to_string()),
                    Some("completion.latex.subfileDocumentation".to_string()),
                    params,
                    CompletionDocFormat::Plain,
                )
            })
            .collect();
        return CompletionResponse {
            items,
            trigger_context: "subfile".to_string(),
        };
    }

    // Case G: font family inside \setmainfont / \setsansfont / \setmonofont / \setmathfont / \newfontfamily
    let font_re = FONT_RE.get_or_init(|| {
        Regex::new(
            r"\\(?:set(?:main|sans|mono|math)font|newfontfamily(?:\{[^}]*\})?)(?:\[[^\]]*\])?\{([^}]*)$",
        )
        .unwrap()
    });
    if let Some(caps) = font_re.captures(text_until) {
        let prefix = caps.get(1).map_or("", |m| m.as_str());
        let start_col = byte_idx_to_utf16_col(line_str, cursor_byte - prefix.len());
        let items = req
            .system_fonts
            .iter()
            .enumerate()
            .map(|(idx, family)| {
                make_item(
                    family.clone(),
                    CompletionKind::Value,
                    family.clone(),
                    false,
                    start_col,
                    end_col,
                    format!("00_font_{idx:04}_{family}"),
                    family.clone(),
                    "System font".to_string(),
                    String::new(),
                    Some("completion.latex.systemFontDetail".to_string()),
                    None,
                    BTreeMap::new(),
                    CompletionDocFormat::Plain,
                )
            })
            .collect();
        return CompletionResponse {
            items,
            trigger_context: "font".to_string(),
        };
    }

    // Default: standard commands, custom project macros, and environments
    let cmd_re = CMD_RE.get_or_init(|| Regex::new(r"\\([a-zA-Z@]*)$").unwrap());
    let word_re = WORD_RE.get_or_init(|| Regex::new(r"([a-zA-Z0-9_]+)$").unwrap());

    let (is_cmd_prefixed, cmd_prefix, start_col) = if let Some(caps) = cmd_re.captures(text_until) {
        let full = caps.get(0).map_or("", |m| m.as_str());
        let prefix = caps.get(1).map_or("", |m| m.as_str());
        (
            true,
            prefix,
            byte_idx_to_utf16_col(line_str, cursor_byte - full.len()),
        )
    } else if let Some(m) = word_re.find(text_until) {
        (
            false,
            "",
            byte_idx_to_utf16_col(line_str, m.start()),
        )
    } else {
        (false, "", end_col)
    };

    let lower_prefix = cmd_prefix.to_ascii_lowercase();
    let is_begin_typed = lower_prefix.starts_with("beg") || lower_prefix.starts_with('b');

    let mut items = Vec::with_capacity(
        latex_commands().len() + req.custom_macros.len() + latex_environments().len(),
    );

    for cmd in latex_commands() {
        let key = latex_command_i18n_key(&cmd.name);
        let cmd_no_slash = cmd.name.strip_prefix('\\').unwrap_or(&cmd.name);
        let cmd_lower = cmd_no_slash.to_ascii_lowercase();
        let priority = if !lower_prefix.is_empty() {
            if cmd_lower == lower_prefix {
                "00"
            } else if cmd_lower.starts_with(&lower_prefix) {
                "05"
            } else if cmd_lower.contains(&lower_prefix) {
                "30"
            } else {
                "50"
            }
        } else {
            "20"
        };

        items.push(make_item(
            cmd.name.clone(),
            CompletionKind::Function,
            cmd.insert_text.clone(),
            true,
            start_col,
            end_col,
            format!("{priority}_{}", cmd.name),
            if is_cmd_prefixed {
                cmd.name.clone()
            } else {
                cmd_no_slash.to_string()
            },
            cmd.detail.clone(),
            cmd.documentation.clone(),
            Some(format!("latexCommands.{key}.detail")),
            Some(format!("latexCommands.{key}.documentation")),
            BTreeMap::new(),
            CompletionDocFormat::MarkdownCommand,
        ));
    }

    let mut seen_macros = BTreeSet::new();
    for macro_name in &req.custom_macros {
        let clean = macro_name.trim().trim_start_matches('\\');
        if clean.is_empty() || !seen_macros.insert(clean.to_string()) {
            continue;
        }
        let full_cmd = format!("\\{clean}");
        items.push(make_item(
            full_cmd.clone(),
            CompletionKind::Function,
            full_cmd.clone(),
            false,
            start_col,
            end_col,
            format!("15_{clean}"),
            if is_cmd_prefixed {
                full_cmd
            } else {
                clean.to_string()
            },
            "Project custom macro".to_string(),
            "Custom macro discovered in project class or style files.".to_string(),
            Some("completion.latex.customMacroDetail".to_string()),
            Some("completion.latex.customMacroDocumentation".to_string()),
            BTreeMap::new(),
            CompletionDocFormat::MarkdownCommand,
        ));
    }

    for env in latex_environments() {
        let key = latex_environment_i18n_key(&env.name);
        let env_lower = env.name.to_ascii_lowercase();
        let priority = if is_begin_typed {
            "10"
        } else if !lower_prefix.is_empty() && env_lower.starts_with(&lower_prefix) {
            "40"
        } else {
            "60"
        };
        let label = format!("\\begin{{{}}}", env.name);
        items.push(make_item(
            label.clone(),
            CompletionKind::Snippet,
            env.snippet.clone(),
            true,
            start_col,
            end_col,
            format!("{priority}_env_{}", env.name),
            if is_cmd_prefixed {
                label
            } else {
                format!("begin{{{}}}", env.name)
            },
            env.detail.clone(),
            env.documentation.clone(),
            Some(format!("latexEnvironments.{key}.detail")),
            Some(format!("latexEnvironments.{key}.documentation")),
            BTreeMap::new(),
            CompletionDocFormat::MarkdownEnvironment,
        ));
    }

    CompletionResponse {
        items,
        trigger_context: "command".to_string(),
    }
}

pub fn hover_latex(req: &HoverRequest) -> Option<HoverResponse> {
    let line_str = get_line_str(&req.source, req.line)?;
    let cursor_byte = utf16_col_to_byte_idx(line_str, req.column);
    // Match `lineContent.substring(0, position.column)` (1 char past 0-based cursor when present)
    let extended_byte = line_str
        .get(cursor_byte..)
        .and_then(|s| s.chars().next())
        .map_or(cursor_byte, |ch| cursor_byte + ch.len_utf8());
    let text_until = &line_str[..extended_byte];

    let cmd_re = CMD_RE.get_or_init(|| Regex::new(r"\\([a-zA-Z@]+)$").unwrap());
    if let Some(m) = cmd_re.find(text_until) {
        let query_name = m.as_str();
        if let Some(found_cmd) = latex_commands().iter().find(|c| c.name == query_name) {
            let key = latex_command_i18n_key(&found_cmd.name);
            let start_col = byte_idx_to_utf16_col(line_str, m.start());
            let end_col = byte_idx_to_utf16_col(line_str, m.end());
            return Some(HoverResponse {
                title_i18n_key: "completion.latex.hoverCommandHeading".to_string(),
                title_fallback: "Command".to_string(),
                subject: found_cmd.name.clone(),
                detail_i18n_key: format!("latexCommands.{key}.detail"),
                detail: found_cmd.detail.clone(),
                doc_i18n_key: format!("latexCommands.{key}.documentation"),
                documentation: found_cmd.documentation.clone(),
                start_line: req.line,
                start_col,
                end_line: req.line,
                end_col,
            });
        }
    }

    if let Some((word, w_start, w_end)) = find_word_bounds_at_byte(line_str, cursor_byte) {
        if let Some(found_env) = latex_environments().iter().find(|e| e.name == word) {
            let key = latex_environment_i18n_key(&found_env.name);
            return Some(HoverResponse {
                title_i18n_key: "completion.latex.hoverEnvironmentHeading".to_string(),
                title_fallback: "Environment".to_string(),
                subject: format!("\\begin{{{}}}", found_env.name),
                detail_i18n_key: format!("latexEnvironments.{key}.detail"),
                detail: found_env.detail.clone(),
                doc_i18n_key: format!("latexEnvironments.{key}.documentation"),
                documentation: found_env.documentation.clone(),
                start_line: req.line,
                start_col: byte_idx_to_utf16_col(line_str, w_start),
                end_line: req.line,
                end_col: byte_idx_to_utf16_col(line_str, w_end),
            });
        }
    }

    None
}
