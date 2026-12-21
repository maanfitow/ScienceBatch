use std::collections::BTreeSet;
use std::sync::OnceLock;

use regex::Regex;

static LATEX_MACRO_BRACKET_RE: OnceLock<Regex> = OnceLock::new();
static LATEX_MACRO_DEF_RE: OnceLock<Regex> = OnceLock::new();
static LATEX_NEWIF_RE: OnceLock<Regex> = OnceLock::new();
static LATEX_COUNTER_RE: OnceLock<Regex> = OnceLock::new();
static LATEX_LENGTH_RE: OnceLock<Regex> = OnceLock::new();
static BIBTEX_ENTRY_RE: OnceLock<Regex> = OnceLock::new();
static LATEX_LABEL_RE: OnceLock<Regex> = OnceLock::new();
static TYPST_LABEL_RE: OnceLock<Regex> = OnceLock::new();

/// Extracts custom macro names from LaTeX class (`.cls`), style (`.sty`), or source files.
/// Recognizes `\newcommand`, `\renewcommand`, `\providecommand`, `\DeclareMathOperator`,
/// `\DeclareRobustCommand`, LaTeX3 `\(New|Renew|Provide|Declare)DocumentCommand`,
/// `\def`, `\let`, `\newif`, `\newcounter`, and `\newlength` definitions.
pub fn extract_latex_macros(source: &str) -> Vec<String> {
    let mut discovered = BTreeSet::new();

    let bracket_re = LATEX_MACRO_BRACKET_RE.get_or_init(|| {
        Regex::new(
            r"\\(?:(?:re)?newcommand|providecommand|DeclareMathOperator|DeclareRobustCommand|(?:New|Renew|Provide|Declare)DocumentCommand)\*?\s*\{?\\([a-zA-Z]+)\}?",
        )
        .expect("valid latex bracket macro regex")
    });
    for caps in bracket_re.captures_iter(source) {
        if let Some(m) = caps.get(1) {
            discovered.insert(m.as_str().to_string());
        }
    }

    let def_re = LATEX_MACRO_DEF_RE.get_or_init(|| {
        Regex::new(
            r"\\(?:def|let|(?:(?:re)?newcommand|providecommand|DeclareRobustCommand)\*?)\s*\\([a-zA-Z]+)",
        )
        .expect("valid latex def macro regex")
    });
    for caps in def_re.captures_iter(source) {
        if let Some(m) = caps.get(1) {
            discovered.insert(m.as_str().to_string());
        }
    }

    let newif_re = LATEX_NEWIF_RE
        .get_or_init(|| Regex::new(r"\\newif\s*\\if([a-zA-Z]+)").expect("valid latex newif regex"));
    for caps in newif_re.captures_iter(source) {
        if let Some(m) = caps.get(1) {
            let name = m.as_str();
            discovered.insert(format!("if{name}"));
            discovered.insert(format!("{name}true"));
            discovered.insert(format!("{name}false"));
        }
    }

    let counter_re = LATEX_COUNTER_RE.get_or_init(|| {
        Regex::new(r"\\newcounter\s*\{([a-zA-Z]+)\}").expect("valid latex counter regex")
    });
    for caps in counter_re.captures_iter(source) {
        if let Some(m) = caps.get(1) {
            let name = m.as_str();
            discovered.insert(name.to_string());
            discovered.insert(format!("the{name}"));
        }
    }

    let length_re = LATEX_LENGTH_RE.get_or_init(|| {
        Regex::new(r"\\newlength\s*\{?\\([a-zA-Z]+)\}?").expect("valid latex length regex")
    });
    for caps in length_re.captures_iter(source) {
        if let Some(m) = caps.get(1) {
            discovered.insert(m.as_str().to_string());
        }
    }

    discovered.into_iter().collect()
}

/// Extracts citation entry keys from BibTeX source text, ignoring `@comment`,
/// `@preamble`, and `@string` pseudo-entries.
pub fn extract_bibtex_keys(source: &str) -> Vec<String> {
    let re = BIBTEX_ENTRY_RE.get_or_init(|| {
        Regex::new(r"@([a-zA-Z]+)\s*\{\s*([^,\s}]+)").expect("valid bibtex entry regex")
    });
    let mut keys = BTreeSet::new();
    for caps in re.captures_iter(source) {
        let Some(entry_type) = caps.get(1).map(|m| m.as_str()) else {
            continue;
        };
        if entry_type.eq_ignore_ascii_case("comment")
            || entry_type.eq_ignore_ascii_case("preamble")
            || entry_type.eq_ignore_ascii_case("string")
        {
            continue;
        }
        if let Some(key) = caps.get(2).map(|m| m.as_str().trim()) {
            if !key.is_empty() {
                keys.insert(key.to_string());
            }
        }
    }
    keys.into_iter().collect()
}

/// Extracts `\label{...}` identifiers from LaTeX source preserving encounter order.
pub fn extract_latex_labels(source: &str) -> Vec<String> {
    let re = LATEX_LABEL_RE
        .get_or_init(|| Regex::new(r"\\label\{([^}]+)\}").expect("valid latex label regex"));
    let mut seen = BTreeSet::new();
    let mut labels = Vec::new();
    for caps in re.captures_iter(source) {
        if let Some(m) = caps.get(1) {
            let trimmed = m.as_str().trim();
            if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
                labels.push(trimmed.to_string());
            }
        }
    }
    labels
}

/// Extracts `<label>` identifiers from Typst source preserving encounter order.
pub fn extract_typst_labels(source: &str) -> Vec<String> {
    let re = TYPST_LABEL_RE
        .get_or_init(|| Regex::new(r"<([a-zA-Z0-9_:-]+)>").expect("valid typst label regex"));
    let mut seen = BTreeSet::new();
    let mut labels = Vec::new();
    for caps in re.captures_iter(source) {
        if let Some(m) = caps.get(1) {
            let trimmed = m.as_str().trim();
            if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
                labels.push(trimmed.to_string());
            }
        }
    }
    labels
}
