use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use regex::Regex;

use super::catalog::{typst_completions, typst_symbols};
use super::extract::{extract_bibtex_keys, extract_typst_labels};
use super::typst_context::{classify_typst_context, TypstContextKind};
use super::{
    byte_idx_to_utf16_col, filter_bib_files, filter_image_files, filter_subfiles, get_line_str,
    line_col_to_byte_offset, make_item, utf16_col_to_byte_idx, CompletionDocFormat, CompletionKind,
    CompletionRequest, CompletionResponse,
};

static MATH_SYM_RE: OnceLock<Regex> = OnceLock::new();
static MARKUP_SYM_RE: OnceLock<Regex> = OnceLock::new();
static IMG_RE: OnceLock<Regex> = OnceLock::new();
static BIB_RE: OnceLock<Regex> = OnceLock::new();
static INC_RE: OnceLock<Regex> = OnceLock::new();
static FONT_RE: OnceLock<Regex> = OnceLock::new();
static REF_RE: OnceLock<Regex> = OnceLock::new();
static HASH_RE: OnceLock<Regex> = OnceLock::new();
static WORD_RE: OnceLock<Regex> = OnceLock::new();

fn typst_completion_i18n_key(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut in_sep = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
            in_sep = false;
        } else if !in_sep {
            out.push('_');
            in_sep = true;
        }
    }
    out
}

pub fn complete_typst(req: &CompletionRequest) -> CompletionResponse {
    let Some(line_str) = get_line_str(&req.source, req.line) else {
        return CompletionResponse::empty("out_of_range");
    };
    let cursor_byte_in_line = utf16_col_to_byte_idx(line_str, req.column);
    let end_col = byte_idx_to_utf16_col(line_str, cursor_byte_in_line);
    let text_until = &line_str[..cursor_byte_in_line];
    let cursor_byte_offset = line_col_to_byte_offset(&req.source, req.line, req.column);

    // Native Typst symbols in math mode, or explicit `#sym.` in markup text mode.
    let symbol_context = classify_typst_context(&req.source, cursor_byte_offset);
    let math_sym_re = MATH_SYM_RE.get_or_init(|| Regex::new(r"([a-zA-Z][a-zA-Z0-9.]*)$").unwrap());
    let markup_sym_re =
        MARKUP_SYM_RE.get_or_init(|| Regex::new(r"#sym\.([a-zA-Z][a-zA-Z0-9.]*)?$").unwrap());

    let math_symbol_prefix = matches!(
        symbol_context,
        TypstContextKind::MathInline | TypstContextKind::MathDisplay
    )
    .then(|| {
        math_sym_re
            .captures(text_until)
            .and_then(|c| c.get(1).map(|m| m.as_str()))
    })
    .flatten();

    let markup_symbol_match = markup_sym_re.captures(text_until);
    let markup_context_is_text = if let Some(ref caps) = markup_symbol_match {
        let prefix_len = caps.get(1).map_or(0, |m| m.as_str().len());
        let hash_offset = cursor_byte_offset.saturating_sub(prefix_len + "#sym.".len());
        if hash_offset <= cursor_byte_offset
            && cursor_byte_offset <= req.source.len()
            && req.source.is_char_boundary(hash_offset)
            && req.source.is_char_boundary(cursor_byte_offset)
        {
            let mut masked = String::with_capacity(req.source.len());
            masked.push_str(&req.source[..hash_offset]);
            for _ in hash_offset..cursor_byte_offset {
                masked.push(' ');
            }
            masked.push_str(&req.source[cursor_byte_offset..]);
            classify_typst_context(&masked, hash_offset) == TypstContextKind::Text
        } else {
            false
        }
    } else {
        false
    };

    if math_symbol_prefix.is_some() || (markup_symbol_match.is_some() && markup_context_is_text) {
        let is_markup = markup_symbol_match.is_some();
        let prefix = math_symbol_prefix
            .or_else(|| {
                markup_symbol_match
                    .as_ref()
                    .and_then(|c| c.get(1).map(|m| m.as_str()))
            })
            .unwrap_or("");
        let start_col = byte_idx_to_utf16_col(line_str, cursor_byte_in_line - prefix.len());
        let needle = prefix.to_ascii_lowercase();

        let mut items: Vec<_> = typst_symbols()
            .iter()
            .enumerate()
            .filter(|(_, symbol)| {
                needle.is_empty()
                    || symbol
                        .native_identifier
                        .to_ascii_lowercase()
                        .contains(&needle)
                    || symbol.name.to_ascii_lowercase().contains(&needle)
                    || symbol
                        .aliases
                        .iter()
                        .any(|a| a.to_ascii_lowercase().contains(&needle))
            })
            .map(|(index, symbol)| {
                let label = if is_markup {
                    format!("#sym.{}", symbol.native_identifier)
                } else {
                    symbol.native_identifier.clone()
                };
                let rank = if symbol.native_identifier.starts_with(prefix) {
                    "00"
                } else {
                    "10"
                };
                let filter_text = format!(
                    "{} {} {}",
                    symbol.native_identifier,
                    symbol.name,
                    symbol.aliases.join(" ")
                );
                let mut params = BTreeMap::new();
                params.insert("id".to_string(), symbol.native_identifier.clone());
                make_item(
                    label,
                    CompletionKind::Value,
                    symbol.native_identifier.clone(),
                    false,
                    start_col,
                    end_col,
                    format!("{rank}_{index:03}_{}", symbol.native_identifier),
                    filter_text,
                    format!("{} ({})", symbol.name, symbol.glyph),
                    format!("Built-in Typst symbol: {}", symbol.native_identifier),
                    None,
                    Some("completion.typst.symbolDocumentation".to_string()),
                    params,
                    CompletionDocFormat::Plain,
                )
            })
            .collect();

        if math_symbol_prefix.is_some() && "mat".starts_with(&needle) {
            items.push(make_item(
                "mat".to_string(),
                CompletionKind::Function,
                "mat(delim: \"(\", ${1:1, 2; 3, 4})".to_string(),
                true,
                start_col,
                end_col,
                "00_mat_matrix".to_string(),
                "mat matrix".to_string(),
                "Matrix expression".to_string(),
                "Creates a matrix in Typst math using commas for columns and semicolons for rows."
                    .to_string(),
                Some("completion.typst.matDetail".to_string()),
                Some("completion.typst.matDocumentation".to_string()),
                BTreeMap::new(),
                CompletionDocFormat::Plain,
            ));
        }

        return CompletionResponse {
            items,
            trigger_context: "symbol".to_string(),
        };
    }

    // Case 1: #image("..."
    let img_re = IMG_RE.get_or_init(|| Regex::new(r#"(?:#?image\s*\(\s*)"([^"]*)$"#).unwrap());
    if let Some(caps) = img_re.captures(text_until) {
        let prefix = caps.get(1).map_or("", |m| m.as_str());
        let start_col = byte_idx_to_utf16_col(line_str, cursor_byte_in_line - prefix.len());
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
                    "Project Image Asset".to_string(),
                    format!("Insert image path: {img_path}"),
                    Some("completion.typst.imageDetail".to_string()),
                    Some("completion.typst.imageDocumentation".to_string()),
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

    // Case 2: #bibliography("..."
    let bib_re =
        BIB_RE.get_or_init(|| Regex::new(r#"(?:#?bibliography\s*\(\s*)"([^"]*)$"#).unwrap());
    if let Some(caps) = bib_re.captures(text_until) {
        let prefix = caps.get(1).map_or("", |m| m.as_str());
        let start_col = byte_idx_to_utf16_col(line_str, cursor_byte_in_line - prefix.len());
        let items = filter_bib_files(&req.project_files)
            .into_iter()
            .enumerate()
            .map(|(idx, b_file)| {
                let mut params = BTreeMap::new();
                params.insert("path".to_string(), b_file.clone());
                make_item(
                    b_file.clone(),
                    CompletionKind::File,
                    b_file.clone(),
                    false,
                    start_col,
                    end_col,
                    format!("00_bib_{idx:03}_{b_file}"),
                    b_file.clone(),
                    "Project Bibliography File (.bib)".to_string(),
                    format!("Typst bibliography source: {b_file}"),
                    Some("completion.typst.bibDetail".to_string()),
                    Some("completion.typst.bibDocumentation".to_string()),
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

    // Case 3: #include "..." or #import "..."
    let inc_re =
        INC_RE.get_or_init(|| Regex::new(r#"(?:#?(?:include|import)\s+)"([^"]*)$"#).unwrap());
    if let Some(caps) = inc_re.captures(text_until) {
        let prefix = caps.get(1).map_or("", |m| m.as_str());
        let start_col = byte_idx_to_utf16_col(line_str, cursor_byte_in_line - prefix.len());
        let items = filter_subfiles(&req.project_files, "typst")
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
                    format!("00_inc_{idx:03}_{s_file}"),
                    s_file.clone(),
                    "Typst Submodule File (.typ)".to_string(),
                    format!("Include Typst file: {s_file}"),
                    Some("completion.typst.includeDetail".to_string()),
                    Some("completion.typst.includeDocumentation".to_string()),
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

    // Case 3.5: font: "..." or font: ("..."
    let font_re =
        FONT_RE.get_or_init(|| Regex::new(r#"(?:^|[\s,(])font:\s*(?:\([^)]*)?"([^"]*)$"#).unwrap());
    if let Some(caps) = font_re.captures(text_until) {
        let prefix = caps.get(1).map_or("", |m| m.as_str());
        let start_col = byte_idx_to_utf16_col(line_str, cursor_byte_in_line - prefix.len());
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
                    Some("completion.typst.systemFontDetail".to_string()),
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

    // Case 4: @label cross-references merged with project/inline .bib citation keys
    let ref_re = REF_RE.get_or_init(|| Regex::new(r"@([a-zA-Z0-9_:-]*)$").unwrap());
    if let Some(caps) = ref_re.captures(text_until) {
        let prefix = caps.get(1).map_or("", |m| m.as_str());
        let start_col = byte_idx_to_utf16_col(line_str, cursor_byte_in_line - prefix.len());

        let mut seen = BTreeSet::new();
        let mut items = Vec::new();
        for (idx, lbl) in extract_typst_labels(&req.source).into_iter().enumerate() {
            if seen.insert(lbl.clone()) {
                let mut params = BTreeMap::new();
                params.insert("label".to_string(), lbl.clone());
                items.push(make_item(
                    format!("@{lbl}"),
                    CompletionKind::Reference,
                    lbl.clone(),
                    false,
                    start_col,
                    end_col,
                    format!("00_ref_{idx:03}_{lbl}"),
                    format!("@{lbl}"),
                    "Typst Cross-reference Target".to_string(),
                    format!("Reference label: <{lbl}>"),
                    Some("completion.typst.refDetail".to_string()),
                    Some("completion.typst.refDocumentation".to_string()),
                    params,
                    CompletionDocFormat::Plain,
                ));
            }
        }

        let mut cite_idx = 0usize;
        for key in req
            .bib_keys
            .iter()
            .map(|s| s.trim())
            .chain(extract_bibtex_keys(&req.source).iter().map(|s| s.as_str()))
        {
            if !key.is_empty() && seen.insert(key.to_string()) {
                let mut params = BTreeMap::new();
                params.insert("key".to_string(), key.to_string());
                items.push(make_item(
                    format!("@{key}"),
                    CompletionKind::Value,
                    key.to_string(),
                    false,
                    start_col,
                    end_col,
                    format!("01_cite_{cite_idx:03}_{key}"),
                    format!("@{key}"),
                    "Bibliography Citation Key".to_string(),
                    format!("Cite entry: @{key}"),
                    Some("completion.typst.citeDetail".to_string()),
                    Some("completion.typst.citeDocumentation".to_string()),
                    params,
                    CompletionDocFormat::Plain,
                ));
                cite_idx += 1;
            }
        }

        if !items.is_empty() {
            return CompletionResponse {
                items,
                trigger_context: "ref".to_string(),
            };
        }
    }

    // Default: Typst catalog items (`#`-prefixed or bare words) + markup shortcuts when bare
    let hash_re = HASH_RE.get_or_init(|| Regex::new(r"#([a-zA-Z_0-9.]*)$").unwrap());
    let word_re = WORD_RE.get_or_init(|| Regex::new(r"([a-zA-Z0-9_]+)$").unwrap());

    let (is_hash_prefixed, hash_prefix, word_prefix, start_col) =
        if let Some(caps) = hash_re.captures(text_until) {
            let full = caps.get(0).map_or("", |m| m.as_str());
            let prefix = caps.get(1).map_or("", |m| m.as_str());
            (
                true,
                prefix.to_ascii_lowercase(),
                String::new(),
                byte_idx_to_utf16_col(line_str, cursor_byte_in_line - full.len()),
            )
        } else if let Some(m) = word_re.find(text_until) {
            (
                false,
                String::new(),
                m.as_str().to_ascii_lowercase(),
                byte_idx_to_utf16_col(line_str, m.start()),
            )
        } else {
            (false, String::new(), String::new(), end_col)
        };

    let mut items = Vec::with_capacity(typst_completions().len() + 3);
    for item in typst_completions() {
        let name_lower = item.name.to_ascii_lowercase();
        let label = if is_hash_prefixed {
            format!("#{}", item.name)
        } else {
            item.name.clone()
        };
        let insert_text = if is_hash_prefixed {
            format!("#{}", item.insert_text)
        } else {
            item.insert_text.clone()
        };
        let key = typst_completion_i18n_key(&item.name);

        let priority = if is_hash_prefixed && !hash_prefix.is_empty() {
            if name_lower == hash_prefix {
                "00"
            } else if name_lower.starts_with(&hash_prefix) {
                "05"
            } else if name_lower.contains(&hash_prefix) {
                "30"
            } else {
                "50"
            }
        } else if !is_hash_prefixed && !word_prefix.is_empty() && name_lower.starts_with(&word_prefix)
        {
            "05"
        } else {
            "20"
        };

        items.push(make_item(
            label.clone(),
            CompletionKind::Snippet,
            insert_text,
            true,
            start_col,
            end_col,
            format!("{priority}_{label}"),
            label,
            item.detail.clone(),
            item.documentation.clone(),
            Some(format!("typstCompletions.{key}.detail")),
            Some(format!("typstCompletions.{key}.documentation")),
            BTreeMap::new(),
            CompletionDocFormat::MarkdownCommand,
        ));
    }

    if !is_hash_prefixed {
        items.push(make_item(
            "= Heading 1".to_string(),
            CompletionKind::Snippet,
            "= ${1:Section Title} <${2:sec:label}>\n".to_string(),
            true,
            start_col,
            end_col,
            "40_=1".to_string(),
            "= Heading 1".to_string(),
            "Top-level section heading".to_string(),
            "Top-level section heading with cross-reference label".to_string(),
            Some("completion.typst.heading1Detail".to_string()),
            Some("completion.typst.heading1Documentation".to_string()),
            BTreeMap::new(),
            CompletionDocFormat::Plain,
        ));
        items.push(make_item(
            "== Heading 2".to_string(),
            CompletionKind::Snippet,
            "== ${1:Subsection Title} <${2:subsec:label}>\n".to_string(),
            true,
            start_col,
            end_col,
            "40_=2".to_string(),
            "== Heading 2".to_string(),
            "Second-level subsection heading".to_string(),
            "Second-level subsection heading with cross-reference label".to_string(),
            Some("completion.typst.heading2Detail".to_string()),
            Some("completion.typst.heading2Documentation".to_string()),
            BTreeMap::new(),
            CompletionDocFormat::Plain,
        ));
        items.push(make_item(
            "$ equation $ (block)".to_string(),
            CompletionKind::Snippet,
            "$ ${1:E = m c^2} $ <${2:eq:label}>\n".to_string(),
            true,
            start_col,
            end_col,
            "40_$eq".to_string(),
            "$ equation".to_string(),
            "Display math equation block".to_string(),
            "Display math equation block with reference label".to_string(),
            Some("completion.typst.blockMathDetail".to_string()),
            Some("completion.typst.blockMathDocumentation".to_string()),
            BTreeMap::new(),
            CompletionDocFormat::Plain,
        ));
    }

    CompletionResponse {
        items,
        trigger_context: if is_hash_prefixed { "command" } else { "markup" }.to_string(),
    }
}
