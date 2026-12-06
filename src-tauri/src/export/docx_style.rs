use std::collections::HashSet;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;

use regex::{NoExpand, Regex};
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::automation::configure_background_command;

const DEFAULT_ACCENT_HEX: &str = "0F4761";
const DEFAULT_LANGUAGE_TAG: &str = "en-US";
const REFERENCE_DOCX_FILENAME: &str = "__sciencebatch_reference.docx";
const REFERENCE_DOCX_TIMEOUT: Duration = Duration::from_secs(10);

const DEFAULT_A4_WIDTH_TWIPS: u32 = 11906;
const DEFAULT_A4_HEIGHT_TWIPS: u32 = 16838;
const DEFAULT_MARGIN_TOP_TWIPS: u32 = 1008;
const DEFAULT_MARGIN_RIGHT_TWIPS: u32 = 1152;
const DEFAULT_MARGIN_BOTTOM_TWIPS: u32 = 1008;
const DEFAULT_MARGIN_LEFT_TWIPS: u32 = 1152;

const CURVE_BORDERLESS_TABLE_STYLE: &str = r#"<w:style w:type="table" w:default="1" w:styleId="Table">
    <w:name w:val="Table" />
    <w:basedOn w:val="TableNormal" />
    <w:qFormat />
    <w:tblPr>
      <w:tblInd w:w="0" w:type="dxa" />
      <w:tblBorders>
        <w:top w:val="none" w:sz="0" w:space="0" w:color="auto" />
        <w:left w:val="none" w:sz="0" w:space="0" w:color="auto" />
        <w:bottom w:val="none" w:sz="0" w:space="0" w:color="auto" />
        <w:right w:val="none" w:sz="0" w:space="0" w:color="auto" />
        <w:insideH w:val="none" w:sz="0" w:space="0" w:color="auto" />
        <w:insideV w:val="none" w:sz="0" w:space="0" w:color="auto" />
      </w:tblBorders>
      <w:tblCellMar>
        <w:top w:w="45" w:type="dxa" />
        <w:left w:w="60" w:type="dxa" />
        <w:bottom w:w="65" w:type="dxa" />
        <w:right w:w="100" w:type="dxa" />
      </w:tblCellMar>
    </w:tblPr>
  </w:style>"#;

const BOOKTABS_TABLE_STYLE: &str = r#"<w:style w:type="table" w:default="1" w:styleId="Table">
    <w:name w:val="Table" />
    <w:basedOn w:val="TableNormal" />
    <w:qFormat />
    <w:rPr>
      <w:sz w:val="19" />
      <w:szCs w:val="19" />
    </w:rPr>
    <w:tblPr>
      <w:tblW w:w="5000" w:type="pct" />
      <w:jc w:val="center" />
      <w:tblInd w:w="0" w:type="dxa" />
      <w:tblBorders>
        <w:top w:val="single" w:sz="8" w:space="0" w:color="374151" />
        <w:left w:val="none" w:sz="0" w:space="0" w:color="auto" />
        <w:bottom w:val="single" w:sz="8" w:space="0" w:color="374151" />
        <w:right w:val="none" w:sz="0" w:space="0" w:color="auto" />
        <w:insideH w:val="none" w:sz="0" w:space="0" w:color="auto" />
        <w:insideV w:val="none" w:sz="0" w:space="0" w:color="auto" />
      </w:tblBorders>
      <w:tblLayout w:type="autofit" />
      <w:tblCellMar>
        <w:top w:w="50" w:type="dxa" />
        <w:left w:w="80" w:type="dxa" />
        <w:bottom w:w="50" w:type="dxa" />
        <w:right w:w="80" w:type="dxa" />
      </w:tblCellMar>
    </w:tblPr>
    <w:tcPr>
      <w:vAlign w:val="center" />
    </w:tcPr>
    <w:tblStylePr w:type="firstRow">
      <w:pPr>
        <w:spacing w:before="20" w:after="20" />
      </w:pPr>
      <w:rPr>
        <w:b />
      </w:rPr>
      <w:tcPr>
        <w:tcBorders>
          <w:bottom w:val="single" w:sz="6" w:space="0" w:color="374151" />
        </w:tcBorders>
        <w:vAlign w:val="center" />
      </w:tcPr>
    </w:tblStylePr>
  </w:style>"#;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfMarginsPt {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfFontProfile {
    pub family: String,
    pub size_pt: f64,
    pub bold: bool,
    pub serif: bool,
    pub color_hex: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfImageRectPt {
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfVisualProfile {
    pub page_width_pt: f64,
    pub page_height_pt: f64,
    pub margins_pt: PdfMarginsPt,
    pub body_font: Option<PdfFontProfile>,
    pub heading_font: Option<PdfFontProfile>,
    pub title_font: Option<PdfFontProfile>,
    pub is_justified_body: bool,
    pub column_count: u8,
    pub header_image_rect_pt: Option<PdfImageRectPt>,
    #[serde(default)]
    pub line_spacing_multiple: Option<f64>,
    #[serde(default)]
    pub first_line_indent_pt: Option<f64>,
    #[serde(default)]
    pub paragraph_spacing_pt: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct DocxStyleConfig<'a> {
    pub accent_hex: Option<&'a str>,
    pub is_curve: bool,
    pub detected_language: &'a str,
    pub visual_profile: Option<&'a PdfVisualProfile>,
    pub source_body_font: Option<&'a str>,
    pub source_heading_font: Option<&'a str>,
    pub source_heading_is_sans: Option<bool>,
    pub header_contact_line_count: usize,
    pub source_justify: Option<bool>,
    pub source_line_spacing_multiple: Option<f64>,
    pub source_first_line_indent_pt: Option<f64>,
    pub source_paragraph_spacing_pt: Option<f64>,
}

#[derive(Debug, Clone, Copy)]
struct PageGeometryTwips {
    width: u32,
    height: u32,
    margin_top: u32,
    margin_right: u32,
    margin_bottom: u32,
    margin_left: u32,
    two_columns: bool,
}

struct RprPatch<'a> {
    font_family: Option<&'a str>,
    color_hex: Option<&'a str>,
    bold: bool,
    sz: Option<&'a str>,
    lang: Option<&'a str>,
}

static SYSTEM_FONT_FAMILIES: OnceLock<Vec<String>> = OnceLock::new();

fn system_font_families() -> &'static [String] {
    SYSTEM_FONT_FAMILIES
        .get_or_init(|| {
            let mut db = fontdb::Database::new();
            db.load_system_fonts();

            let mut seen = HashSet::new();
            let mut families = Vec::new();
            for face in db.faces() {
                let preferred = face
                    .families
                    .iter()
                    .find(|(name, lang)| {
                        *lang == fontdb::Language::English_UnitedStates && !name.trim().is_empty()
                    })
                    .or_else(|| face.families.iter().find(|(name, _)| !name.trim().is_empty()))
                    .map(|(name, _)| name.trim());

                let Some(family) = preferred else {
                    continue;
                };
                if family.is_empty()
                    || family.starts_with('.')
                    || family.chars().any(char::is_control)
                {
                    continue;
                }
                let lower = family.to_ascii_lowercase();
                if seen.insert(lower) {
                    families.push(family.to_string());
                }
            }
            families
        })
        .as_slice()
}

fn strip_pdf_subset_prefix(raw: &str) -> &str {
    let bytes = raw.as_bytes();
    if bytes.len() > 7
        && bytes[6] == b'+'
        && bytes[..6].iter().all(|b| b.is_ascii_uppercase())
    {
        &raw[7..]
    } else {
        raw
    }
}

fn is_raw_tex_font_name(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix('f') {
        if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
            return true;
        }
    }
    if !lower.contains(' ') && lower.len() <= 10 {
        for prefix in ["cm", "lm", "ec", "msam", "msbm"] {
            if let Some(rest) = lower.strip_prefix(prefix) {
                if !rest.is_empty()
                    && rest.bytes().all(|b| b.is_ascii_alphanumeric())
                    && rest.bytes().any(|b| b.is_ascii_digit())
                {
                    return true;
                }
                if matches!(
                    lower.as_str(),
                    "cmr" | "cmbx" | "cmti" | "cmss" | "cmtt" | "cmsy" | "cmmi" | "lmr" | "lmbx"
                        | "lmss" | "lmtt"
                ) {
                    return true;
                }
            }
        }
    }
    false
}

fn find_installed_font(candidate: &str) -> Option<&'static str> {
    let needle = candidate.trim();
    if needle.is_empty() || is_raw_tex_font_name(needle) {
        return None;
    }
    let needle_lower = needle.to_ascii_lowercase();
    system_font_families()
        .iter()
        .find(|installed| installed.to_ascii_lowercase() == needle_lower)
        .map(String::as_str)
}

fn is_generic_or_internal_pdf_font(name: &str) -> bool {
    let unprefixed = strip_pdf_subset_prefix(name.trim()).trim();
    if unprefixed.is_empty() {
        return true;
    }
    let lower = unprefixed.to_ascii_lowercase();
    matches!(lower.as_str(), "serif" | "sans-serif" | "monospace")
        || lower.starts_with("g_d")
        || is_raw_tex_font_name(unprefixed)
}

fn is_sans_font_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    [
        "cabin",
        "cmss",
        "lmss",
        "helvetica",
        "arial",
        "inter",
        "calibri",
        "carlito",
        "roboto",
        "noto sans",
        "fira sans",
        "fira",
        "lato",
        "open sans",
        "source sans",
        "cmu sans",
        "libertinus sans",
        "biolinum",
        "tgheros",
        "montserrat",
        "raleway",
        "ubuntu",
        "pt sans",
        "plex sans",
        "dejavu sans",
        "liberation sans",
        "sans",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

fn is_serif_font_name(name: &str) -> bool {
    if is_sans_font_name(name) {
        return false;
    }
    let lower = name.trim().to_ascii_lowercase();
    [
        "georgia",
        "times",
        "serif",
        "cambria",
        "garamond",
        "palatino",
        "cochineal",
        "libertin",
        "charter",
        "baskerville",
        "minion",
        "bookman",
        "century",
        "constantia",
        "pagella",
        "termes",
        "schola",
        "bonum",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

fn resolve_font_name_candidate(raw_name: &str) -> Option<String> {
    let without_subset = strip_pdf_subset_prefix(raw_name).trim();
    if without_subset.is_empty() {
        return None;
    }

    if let Some(exact) = find_installed_font(without_subset) {
        return Some(exact.to_string());
    }

    let cleaned_prefix = without_subset
        .split(['-', ',', '_'])
        .next()
        .unwrap_or(without_subset)
        .trim();
    if let Some(exact) = find_installed_font(cleaned_prefix) {
        return Some(exact.to_string());
    }

    let lower = without_subset.to_ascii_lowercase();
    if [
        "cabin",
        "cmss",
        "lmss",
        "helvetica",
        "arial",
        "inter",
        "calibri",
        "carlito",
        "roboto",
        "noto sans",
        "fira sans",
        "fira",
        "lato",
        "open sans",
        "source sans",
        "cmu sans",
        "libertinus sans",
        "biolinum",
        "tgheros",
        "montserrat",
        "raleway",
        "ubuntu",
        "pt sans",
        "plex sans",
        "dejavu sans",
        "liberation sans",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
    {
        return Some("Calibri".to_string());
    }

    if [
        "cochineal",
        "cmr",
        "lmr",
        "times",
        "libertin",
        "garamond",
        "palatino",
        "georgia",
        "cambria",
        "minion",
        "charter",
        "baskerville",
        "cmu serif",
        "ebgaramond",
        "eb garamond",
        "spectral",
        "crimson",
        "xcharter",
        "newtx",
        "mathptmx",
        "kpfonts",
        "tgtermes",
        "tgpagella",
        "tgschola",
        "tgbonum",
        "erewhon",
        "heuristica",
        "utopia",
        "lmodern",
        "computer modern",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
    {
        return Some("Georgia".to_string());
    }

    None
}

/// Resolves a target font family using both the PDF-extracted font profile and the
/// LaTeX source font declaration when PDF font metadata is missing, generic, or internal.
pub fn resolve_font_family_with_source(
    pdf_font: Option<&PdfFontProfile>,
    source_font: Option<&str>,
    force_sans: bool,
    fallback_serif: bool,
) -> String {
    let default_fallback = if force_sans || !fallback_serif {
        "Calibri"
    } else {
        "Georgia"
    };

    let pdf_is_missing_or_generic = pdf_font
        .map(|pf| is_generic_or_internal_pdf_font(&pf.family))
        .unwrap_or(true);

    let trimmed_source = source_font.map(str::trim).filter(|s| !s.is_empty());

    let (mut resolved, used_pdf_profile) = if let (Some(sf), true) =
        (trimmed_source, pdf_is_missing_or_generic)
    {
        let mapped = resolve_font_name_candidate(sf).unwrap_or_else(|| default_fallback.to_string());
        (mapped, false)
    } else if let Some(profile) = pdf_font {
        let mapped = resolve_font_name_candidate(&profile.family).unwrap_or_else(|| {
            if profile.serif {
                "Georgia".to_string()
            } else {
                "Calibri".to_string()
            }
        });
        (mapped, true)
    } else {
        (default_fallback.to_string(), false)
    };

    let resolved_is_serif = is_serif_font_name(&resolved)
        || (used_pdf_profile
            && pdf_font.map(|p| p.serif).unwrap_or(false)
            && !is_sans_font_name(&resolved));

    if force_sans && resolved_is_serif {
        if let Some(sf) = trimmed_source {
            if let Some(sf_resolved) = resolve_font_name_candidate(sf) {
                if !is_serif_font_name(&sf_resolved) {
                    resolved = sf_resolved;
                }
            }
        }
        if is_serif_font_name(&resolved) || (used_pdf_profile && !is_sans_font_name(&resolved)) {
            resolved = find_installed_font("Cabin")
                .map(str::to_string)
                .unwrap_or_else(|| "Calibri".to_string());
        }
    }

    resolved
}

/// Maps a PDF-extracted font profile to an installed system font family when available,
/// or falls back to standard cross-platform Office fonts (`Georgia` / `Calibri`).
pub fn resolve_font_family(font: Option<&PdfFontProfile>, fallback_serif: bool) -> String {
    resolve_font_family_with_source(font, None, false, fallback_serif)
}

/// Generates a styled Pandoc reference `.docx` inside `staging_dir` by running
/// `pandoc --print-default-data-file reference.docx` and patching its OOXML.
///
/// Returns `None` gracefully if Pandoc fails, times out, or produces invalid
/// archive bytes (for example with mock executables in unit tests).
pub async fn generate_default_reference_docx(
    pandoc_exe: &Path,
    staging_dir: &Path,
    config: &DocxStyleConfig<'_>,
) -> Option<PathBuf> {
    let mut cmd = tokio::process::Command::new(pandoc_exe);
    configure_background_command(&mut cmd);
    cmd.arg("--print-default-data-file")
        .arg("reference.docx")
        .current_dir(staging_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let output = tokio::time::timeout(REFERENCE_DOCX_TIMEOUT, cmd.output())
        .await
        .ok()?
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let patched = patch_reference_docx_bytes(&output.stdout, config).ok()?;
    let output_path = staging_dir.join(REFERENCE_DOCX_FILENAME);
    tokio::fs::write(&output_path, &patched).await.ok()?;
    Some(output_path)
}

/// Patches Pandoc's default `reference.docx` ZIP bytes in memory to apply PDF-guided
/// page geometry, fonts, language tagging, typographic hierarchy, custom `curve` CV styles,
/// and booktabs/borderless table styling.
pub fn patch_reference_docx_bytes(
    raw_docx_bytes: &[u8],
    config: &DocxStyleConfig<'_>,
) -> Result<Vec<u8>, String> {
    let accent = normalize_accent_hex(config.accent_hex);
    let language = normalize_language_tag(config.detected_language);
    let geometry = compute_page_geometry(config);

    let mut archive = ZipArchive::new(Cursor::new(raw_docx_bytes))
        .map_err(|e| format!("Failed to read reference.docx ZIP archive: {e}"))?;

    let mut out_buffer = Vec::with_capacity(raw_docx_bytes.len());
    let mut saw_document_xml = false;
    let mut saw_styles_xml = false;

    {
        let mut writer = ZipWriter::new(Cursor::new(&mut out_buffer));

        for idx in 0..archive.len() {
            let mut entry = archive
                .by_index(idx)
                .map_err(|e| format!("Failed to access ZIP entry at index {idx}: {e}"))?;
            let entry_name = entry.name().to_string();

            if entry.is_dir() {
                writer
                    .add_directory(&entry_name, SimpleFileOptions::default())
                    .map_err(|e| format!("Failed to write ZIP directory {entry_name}: {e}"))?;
                continue;
            }

            let compression = match entry.compression() {
                CompressionMethod::Stored => CompressionMethod::Stored,
                _ => CompressionMethod::Deflated,
            };

            let mut raw_bytes = Vec::new();
            entry
                .read_to_end(&mut raw_bytes)
                .map_err(|e| format!("Failed to read ZIP entry {entry_name}: {e}"))?;

            let patched_bytes = if entry_name == "word/document.xml" {
                saw_document_xml = true;
                let xml = String::from_utf8(raw_bytes)
                    .map_err(|e| format!("word/document.xml is not valid UTF-8: {e}"))?;
                patch_document_xml(&xml, geometry)?.into_bytes()
            } else if entry_name == "word/styles.xml" {
                saw_styles_xml = true;
                let xml = String::from_utf8(raw_bytes)
                    .map_err(|e| format!("word/styles.xml is not valid UTF-8: {e}"))?;
                patch_styles_xml(&xml, &accent, &language, geometry, config)?.into_bytes()
            } else {
                raw_bytes
            };

            let options = SimpleFileOptions::default().compression_method(compression);
            writer
                .start_file(&entry_name, options)
                .map_err(|e| format!("Failed to start ZIP entry {entry_name}: {e}"))?;
            writer
                .write_all(&patched_bytes)
                .map_err(|e| format!("Failed to write ZIP entry {entry_name}: {e}"))?;
        }

        writer
            .finish()
            .map_err(|e| format!("Failed to finalize patched reference.docx ZIP: {e}"))?;
    }

    if !saw_document_xml || !saw_styles_xml {
        return Err(
            "Invalid reference.docx archive: missing word/document.xml or word/styles.xml"
                .to_string(),
        );
    }

    Ok(out_buffer)
}

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_control() {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn normalize_accent_hex(accent_hex: Option<&str>) -> String {
    let Some(raw) = accent_hex else {
        return DEFAULT_ACCENT_HEX.to_string();
    };
    let trimmed = raw.trim();
    let candidate = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if candidate.len() == 6 && candidate.bytes().all(|b| b.is_ascii_hexdigit()) {
        candidate.to_ascii_uppercase()
    } else {
        DEFAULT_ACCENT_HEX.to_string()
    }
}

fn normalize_language_tag(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return DEFAULT_LANGUAGE_TAG.to_string();
    }
    let normalized = trimmed.replace('_', "-");
    let lower = normalized.to_ascii_lowercase();
    match lower.as_str() {
        "es" | "es-es" | "spanish" => return "es-ES".to_string(),
        "en" | "en-us" | "english" => return "en-US".to_string(),
        "en-gb" => return "en-GB".to_string(),
        "fr" | "fr-fr" | "french" => return "fr-FR".to_string(),
        "de" | "de-de" | "german" => return "de-DE".to_string(),
        "pt" | "pt-pt" | "portuguese" => return "pt-PT".to_string(),
        "pt-br" => return "pt-BR".to_string(),
        "it" | "it-it" | "italian" => return "it-IT".to_string(),
        "ca" | "ca-es" | "catalan" => return "ca-ES".to_string(),
        "nl" | "nl-nl" | "dutch" => return "nl-NL".to_string(),
        _ => {}
    }

    let parts: Vec<&str> = normalized.split('-').collect();
    if parts.is_empty()
        || parts.len() > 3
        || parts
            .iter()
            .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        return DEFAULT_LANGUAGE_TAG.to_string();
    }

    let mut formatted = Vec::with_capacity(parts.len());
    for (idx, part) in parts.iter().enumerate() {
        if idx == 0 {
            formatted.push(part.to_ascii_lowercase());
        } else if part.len() == 2 {
            formatted.push(part.to_ascii_uppercase());
        } else if part.len() == 4 {
            let mut chars = part.chars();
            let first = chars.next().map(|c| c.to_ascii_uppercase()).unwrap_or('A');
            let rest: String = chars.map(|c| c.to_ascii_lowercase()).collect();
            formatted.push(format!("{first}{rest}"));
        } else {
            formatted.push(part.to_ascii_lowercase());
        }
    }
    formatted.join("-")
}

fn pt_to_twips_clamped(pt: f64, min: u32, max: u32, default: u32) -> u32 {
    if !pt.is_finite() || pt <= 0.0 {
        return default;
    }
    (pt * 20.0).round().clamp(min as f64, max as f64) as u32
}

fn pt_to_half_points_clamped(pt: f64, min: u32, max: u32, default: u32) -> u32 {
    if !pt.is_finite() || pt <= 0.0 {
        return default;
    }
    (pt * 2.0).round().clamp(min as f64, max as f64) as u32
}

/// Computes the usable body content width in twips from an optional PDF visual profile,
/// clamped to at least 4320 twips (3 inches).
pub fn compute_content_width_twips(visual_profile: Option<&PdfVisualProfile>) -> u32 {
    let geometry = resolve_page_geometry(visual_profile);
    geometry
        .width
        .saturating_sub(geometry.margin_left.saturating_add(geometry.margin_right))
        .max(4320)
}

fn resolve_page_geometry(visual_profile: Option<&PdfVisualProfile>) -> PageGeometryTwips {
    if let Some(vp) = visual_profile {
        if vp.page_width_pt > 100.0
            && vp.page_height_pt > 100.0
            && vp.page_width_pt.is_finite()
            && vp.page_height_pt.is_finite()
        {
            return PageGeometryTwips {
                width: pt_to_twips_clamped(
                    vp.page_width_pt,
                    5000,
                    25000,
                    DEFAULT_A4_WIDTH_TWIPS,
                ),
                height: pt_to_twips_clamped(
                    vp.page_height_pt,
                    5000,
                    25000,
                    DEFAULT_A4_HEIGHT_TWIPS,
                ),
                margin_top: pt_to_twips_clamped(
                    vp.margins_pt.top,
                    480,
                    2160,
                    DEFAULT_MARGIN_TOP_TWIPS,
                ),
                margin_right: pt_to_twips_clamped(
                    vp.margins_pt.right,
                    480,
                    2160,
                    DEFAULT_MARGIN_RIGHT_TWIPS,
                ),
                margin_bottom: pt_to_twips_clamped(
                    vp.margins_pt.bottom,
                    480,
                    2160,
                    DEFAULT_MARGIN_BOTTOM_TWIPS,
                ),
                margin_left: pt_to_twips_clamped(
                    vp.margins_pt.left,
                    480,
                    2160,
                    DEFAULT_MARGIN_LEFT_TWIPS,
                ),
                two_columns: false,
            };
        }
    }

    PageGeometryTwips {
        width: DEFAULT_A4_WIDTH_TWIPS,
        height: DEFAULT_A4_HEIGHT_TWIPS,
        margin_top: DEFAULT_MARGIN_TOP_TWIPS,
        margin_right: DEFAULT_MARGIN_RIGHT_TWIPS,
        margin_bottom: DEFAULT_MARGIN_BOTTOM_TWIPS,
        margin_left: DEFAULT_MARGIN_LEFT_TWIPS,
        two_columns: false,
    }
}

fn compute_page_geometry(config: &DocxStyleConfig<'_>) -> PageGeometryTwips {
    let mut geometry = resolve_page_geometry(config.visual_profile);
    geometry.two_columns = !config.is_curve
        && config
            .visual_profile
            .map(|v| v.column_count == 2)
            .unwrap_or(false);
    geometry
}

fn compile_regex(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|e| format!("Internal XML regex compilation error: {e}"))
}

fn patch_document_xml(document_xml: &str, geometry: PageGeometryTwips) -> Result<String, String> {
    let cols_xml = if geometry.two_columns {
        r#"<w:cols w:num="2" w:space="360" />"#
    } else {
        ""
    };
    let page_layout_xml = format!(
        r#"<w:pgSz w:w="{}" w:h="{}" /><w:pgMar w:top="{}" w:right="{}" w:bottom="{}" w:left="{}" w:header="720" w:footer="720" w:gutter="0" />{cols_xml}"#,
        geometry.width,
        geometry.height,
        geometry.margin_top,
        geometry.margin_right,
        geometry.margin_bottom,
        geometry.margin_left
    );

    let sect_pr_re = compile_regex(r"(?s)<w:sectPr(?:\s[^>]*)?>.*?</w:sectPr>")?;
    let pg_sz_re = compile_regex(r"(?s)<w:pgSz\b[^>]*?(?:/>|>.*?</w:pgSz>)\s*")?;
    let pg_mar_re = compile_regex(r"(?s)<w:pgMar\b[^>]*?(?:/>|>.*?</w:pgMar>)\s*")?;
    let cols_re = compile_regex(r"(?s)<w:cols\b[^>]*?(?:/>|>.*?</w:cols>)\s*")?;

    if let Some(m) = sect_pr_re.find(document_xml) {
        let mut sect_pr = m.as_str().to_string();
        sect_pr = pg_sz_re.replace_all(&sect_pr, NoExpand("")).into_owned();
        sect_pr = pg_mar_re.replace_all(&sect_pr, NoExpand("")).into_owned();
        sect_pr = cols_re.replace_all(&sect_pr, NoExpand("")).into_owned();
        sect_pr = sect_pr.replacen(
            "</w:sectPr>",
            &format!("{page_layout_xml}</w:sectPr>"),
            1,
        );

        let mut updated = String::with_capacity(document_xml.len() + page_layout_xml.len());
        updated.push_str(&document_xml[..m.start()]);
        updated.push_str(&sect_pr);
        updated.push_str(&document_xml[m.end()..]);
        return Ok(updated);
    }

    let self_closing_sect_re = compile_regex(r"<w:sectPr(?:\s[^>]*)?/>")?;
    if self_closing_sect_re.is_match(document_xml) {
        let replacement = format!("<w:sectPr>{page_layout_xml}</w:sectPr>");
        return Ok(self_closing_sect_re
            .replace(document_xml, NoExpand(&replacement))
            .into_owned());
    }

    if document_xml.contains("</w:body>") {
        let replacement = format!("<w:sectPr>{page_layout_xml}</w:sectPr></w:body>");
        return Ok(document_xml.replacen("</w:body>", &replacement, 1));
    }

    Ok(document_xml.to_string())
}

fn patch_styles_xml(
    styles_xml: &str,
    accent_hex: &str,
    language: &str,
    geometry: PageGeometryTwips,
    config: &DocxStyleConfig<'_>,
) -> Result<String, String> {
    let vp = config.visual_profile;
    let heading_force_sans = config.source_heading_is_sans == Some(true) || config.is_curve;
    let body_font_raw = resolve_font_family_with_source(
        vp.and_then(|v| v.body_font.as_ref()),
        config.source_body_font,
        false,
        true,
    );
    let heading_font_raw = resolve_font_family_with_source(
        vp.and_then(|v| v.heading_font.as_ref()),
        config.source_heading_font,
        heading_force_sans,
        false,
    );
    let title_font_raw = resolve_font_family_with_source(
        vp.and_then(|v| v.title_font.as_ref().or(v.heading_font.as_ref())),
        config.source_heading_font,
        heading_force_sans,
        false,
    );

    let body_font = escape_xml(&body_font_raw);
    let heading_font = escape_xml(&heading_font_raw);
    let title_font = escape_xml(&title_font_raw);
    let escaped_lang = escape_xml(language);

    let body_sz = vp
        .and_then(|v| v.body_font.as_ref())
        .map(|f| pt_to_half_points_clamped(f.size_pt, 16, 28, 21))
        .unwrap_or(21)
        .to_string();

    let default_heading_sz = if config.is_curve { 28 } else { 27 };
    let heading_sz = vp
        .and_then(|v| v.heading_font.as_ref())
        .map(|f| pt_to_half_points_clamped(f.size_pt, 18, 44, default_heading_sz))
        .unwrap_or(default_heading_sz)
        .to_string();

    let title_sz_val = vp
        .and_then(|v| v.title_font.as_ref())
        .map(|f| pt_to_half_points_clamped(f.size_pt, 28, 48, 35))
        .unwrap_or(35);
    let title_sz = title_sz_val.to_string();

    let justified_body = !config.is_curve
        && config
            .source_justify
            .or_else(|| vp.map(|v| v.is_justified_body))
            .unwrap_or(false);

    let line_twips = config
        .source_line_spacing_multiple
        .or_else(|| vp.and_then(|v| v.line_spacing_multiple))
        .filter(|m| m.is_finite() && (0.9..=2.5).contains(m))
        .map(|m| ((m * 240.0).round() as u32).clamp(240, 480))
        .unwrap_or(252);

    let after_twips = config
        .source_paragraph_spacing_pt
        .or_else(|| vp.and_then(|v| v.paragraph_spacing_pt))
        .filter(|pt| pt.is_finite() && (0.0..=36.0).contains(pt))
        .map(|pt| ((pt * 20.0).round() as u32).clamp(40, 280))
        .unwrap_or(60);

    let first_line_twips = if config.is_curve {
        0
    } else {
        config
            .source_first_line_indent_pt
            .or_else(|| vp.and_then(|v| v.first_line_indent_pt))
            .filter(|pt| pt.is_finite() && (0.0..=72.0).contains(pt))
            .map(|pt| ((pt * 20.0).round() as u32).clamp(0, 720))
            .unwrap_or(0)
    };

    let mut updated = patch_doc_defaults_lang(styles_xml, &escaped_lang)?;

    updated = patch_style_block(&updated, "Heading1", |block| {
        patch_heading1_style(block, accent_hex, &heading_font, &heading_sz, config.is_curve)
    })?;

    updated = patch_style_block(&updated, "Heading2", |block| {
        patch_heading2_style(block, accent_hex, &heading_font, config.is_curve)
    })?;

    updated = patch_style_block(&updated, "Normal", |block| {
        patch_normal_style(
            block,
            &body_font,
            &body_sz,
            &escaped_lang,
            justified_body,
            after_twips,
            line_twips,
        )
    })?;

    if justified_body {
        updated = patch_style_block(&updated, "BodyText", patch_justified_ppr)?;
        updated = patch_style_block(&updated, "FirstParagraph", patch_justified_ppr)?;
    }

    if first_line_twips >= 120 {
        updated = patch_style_block(&updated, "BodyText", |block| {
            patch_ppr_first_line_indent(block, first_line_twips)
        })?;
        updated = patch_style_block(&updated, "FirstParagraph", |block| {
            patch_ppr_first_line_indent(block, 0)
        })?;
    }

    updated = patch_style_block(&updated, "Compact", patch_compact_style)?;

    let table_style = if config.is_curve {
        CURVE_BORDERLESS_TABLE_STYLE
    } else {
        BOOKTABS_TABLE_STYLE
    };
    updated = patch_style_block(&updated, "Table", |_| Ok(table_style.to_string()))?;

    let content_w = geometry
        .width
        .saturating_sub(geometry.margin_left.saturating_add(geometry.margin_right));
    let custom_styles = build_custom_cv_styles(&title_font, &title_sz, &body_font, content_w);

    for (style_id, style_xml) in custom_styles {
        updated = upsert_custom_style(&updated, style_id, &style_xml)?;
    }

    if config.is_curve {
        let clearance_twips = compute_cv_header_clearance_twips(config);
        let clear_xml = build_cv_header_clear_style(clearance_twips);
        updated = upsert_custom_style(&updated, "CVHeaderClear", &clear_xml)?;
    }

    for (style_id, style_xml) in build_general_academic_styles(
        &heading_font,
        &title_font,
        title_sz_val,
        &body_font,
        accent_hex,
        config.is_curve,
    ) {
        updated = upsert_custom_style(&updated, style_id, &style_xml)?;
    }

    Ok(updated)
}

fn patch_doc_defaults_lang(styles_xml: &str, lang: &str) -> Result<String, String> {
    let lang_tag = format!(r#"<w:lang w:val="{lang}" />"#);
    let doc_defaults_re = compile_regex(r"(?s)<w:docDefaults\b[^>]*>.*?</w:docDefaults>")?;

    if let Some(m) = doc_defaults_re.find(styles_xml) {
        let block = m.as_str();
        let rpr_def_re = compile_regex(r"(?s)<w:rPrDefault\b[^>]*>.*?</w:rPrDefault>")?;

        let patched_defaults = if let Some(rm) = rpr_def_re.find(block) {
            let rpr_def = rm.as_str();
            let rpr_re = compile_regex(r"(?s)<w:rPr\b[^>]*>.*?</w:rPr>")?;
            let rpr_self_re = compile_regex(r"<w:rPr\b[^>]*/>")?;

            let patched_rpr_def = if let Some(rpr_m) = rpr_re.find(rpr_def) {
                let lang_re = compile_regex(r"(?s)\s*<w:lang\b[^>]*?(?:/>|>.*?</w:lang>)")?;
                let mut rpr = lang_re.replace_all(rpr_m.as_str(), NoExpand("")).into_owned();
                rpr = rpr.replacen("</w:rPr>", &format!("\n        {lang_tag}\n      </w:rPr>"), 1);
                let mut out = String::with_capacity(rpr_def.len() + lang_tag.len());
                out.push_str(&rpr_def[..rpr_m.start()]);
                out.push_str(&rpr);
                out.push_str(&rpr_def[rpr_m.end()..]);
                out
            } else if rpr_self_re.is_match(rpr_def) {
                let fresh = format!("<w:rPr>\n        {lang_tag}\n      </w:rPr>");
                rpr_self_re.replace(rpr_def, NoExpand(&fresh)).into_owned()
            } else {
                rpr_def.replacen(
                    "</w:rPrDefault>",
                    &format!("  <w:rPr>\n        {lang_tag}\n      </w:rPr>\n    </w:rPrDefault>"),
                    1,
                )
            };

            let mut out = String::with_capacity(block.len() + lang_tag.len());
            out.push_str(&block[..rm.start()]);
            out.push_str(&patched_rpr_def);
            out.push_str(&block[rm.end()..]);
            out
        } else {
            let rpr_def_self_re = compile_regex(r"<w:rPrDefault\b[^>]*/>")?;
            let fresh_rpr_def = format!(
                "<w:rPrDefault>\n      <w:rPr>\n        {lang_tag}\n      </w:rPr>\n    </w:rPrDefault>"
            );
            if rpr_def_self_re.is_match(block) {
                rpr_def_self_re
                    .replace(block, NoExpand(&fresh_rpr_def))
                    .into_owned()
            } else {
                block.replacen("</w:docDefaults>", &format!("  {fresh_rpr_def}\n  </w:docDefaults>"), 1)
            }
        };

        let mut out = String::with_capacity(styles_xml.len() + lang_tag.len());
        out.push_str(&styles_xml[..m.start()]);
        out.push_str(&patched_defaults);
        out.push_str(&styles_xml[m.end()..]);
        return Ok(out);
    }

    let doc_defaults_self_re = compile_regex(r"<w:docDefaults\b[^>]*/>")?;
    let fresh_defaults = format!(
        "<w:docDefaults>\n    <w:rPrDefault>\n      <w:rPr>\n        {lang_tag}\n      </w:rPr>\n    </w:rPrDefault>\n  </w:docDefaults>"
    );
    if doc_defaults_self_re.is_match(styles_xml) {
        return Ok(doc_defaults_self_re
            .replace(styles_xml, NoExpand(&fresh_defaults))
            .into_owned());
    }

    let styles_open_re = compile_regex(r"<w:styles\b[^>]*>")?;
    if let Some(m) = styles_open_re.find(styles_xml) {
        let mut out = String::with_capacity(styles_xml.len() + fresh_defaults.len() + 4);
        out.push_str(&styles_xml[..m.end()]);
        out.push_str("\n  ");
        out.push_str(&fresh_defaults);
        out.push_str(&styles_xml[m.end()..]);
        return Ok(out);
    }

    Ok(styles_xml.to_string())
}

fn scale_twips(base: u32, content_w: u32) -> u32 {
    if (content_w as i32 - 9602).abs() <= 200 {
        return base;
    }
    let scale = (content_w as f64 / 9602.0).clamp(0.75, 1.25);
    (((base as f64 * scale) / 10.0).round() * 10.0) as u32
}

fn build_custom_cv_styles(
    title_font: &str,
    title_sz: &str,
    body_font: &str,
    content_w: u32,
) -> Vec<(&'static str, String)> {
    let contact_tab1 = scale_twips(3800, content_w);
    let contact_tab2 = scale_twips(7000, content_w);

    let entry_ind = scale_twips(2240, content_w);
    let entry_tab1 = scale_twips(1650, content_w);
    let entry_tab2 = scale_twips(1880, content_w);

    let wide_ind = scale_twips(3340, content_w);
    let wide_tab1 = scale_twips(2750, content_w);
    let wide_tab2 = scale_twips(2980, content_w);

    let noicon_ind = scale_twips(3050, content_w);
    let noicon_tab1 = scale_twips(2750, content_w);

    vec![
        (
            "CVName",
            format!(
                r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="CVName">
    <w:name w:val="CVName" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:spacing w:before="0" w:after="70" w:line="240" w:lineRule="auto" />
    </w:pPr>
    <w:rPr>
      <w:rFonts w:ascii="{title_font}" w:hAnsi="{title_font}" w:cs="{title_font}" />
      <w:b />
      <w:color w:val="000000" />
      <w:sz w:val="{title_sz}" />
      <w:szCs w:val="{title_sz}" />
    </w:rPr>
  </w:style>"#
            ),
        ),
        (
            "CVContact",
            format!(
                r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="CVContact">
    <w:name w:val="CVContact" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:tabs>
        <w:tab w:val="left" w:pos="{contact_tab1}" />
        <w:tab w:val="left" w:pos="{contact_tab2}" />
      </w:tabs>
      <w:spacing w:before="0" w:after="35" />
    </w:pPr>
    <w:rPr>
      <w:rFonts w:ascii="{body_font}" w:hAnsi="{body_font}" w:cs="{body_font}" />
      <w:color w:val="111827" />
      <w:sz w:val="20" />
      <w:szCs w:val="20" />
    </w:rPr>
  </w:style>"#
            ),
        ),
        (
            "CVJustified",
            r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="CVJustified">
    <w:name w:val="CVJustified" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:spacing w:before="140" w:after="140" />
      <w:jc w:val="both" />
    </w:pPr>
  </w:style>"#
                .to_string(),
        ),
        (
            "CVSwishBar",
            r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="CVSwishBar">
    <w:name w:val="CVSwishBar" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:keepNext />
      <w:spacing w:before="0" w:after="110" w:line="60" w:lineRule="exact" />
    </w:pPr>
  </w:style>"#
                .to_string(),
        ),
        (
            "CVEntry",
            format!(
                r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="CVEntry">
    <w:name w:val="CVEntry" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:tabs>
        <w:tab w:val="right" w:pos="{entry_tab1}" />
        <w:tab w:val="left" w:pos="{entry_tab2}" />
        <w:tab w:val="left" w:pos="{entry_ind}" />
      </w:tabs>
      <w:spacing w:before="0" w:after="105" w:line="252" w:lineRule="auto" />
      <w:ind w:left="{entry_ind}" w:hanging="{entry_ind}" />
    </w:pPr>
  </w:style>"#
            ),
        ),
        (
            "CVEntryWide",
            format!(
                r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="CVEntryWide">
    <w:name w:val="CVEntryWide" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:tabs>
        <w:tab w:val="right" w:pos="{wide_tab1}" />
        <w:tab w:val="left" w:pos="{wide_tab2}" />
        <w:tab w:val="left" w:pos="{wide_ind}" />
      </w:tabs>
      <w:spacing w:before="0" w:after="105" w:line="252" w:lineRule="auto" />
      <w:ind w:left="{wide_ind}" w:hanging="{wide_ind}" />
    </w:pPr>
  </w:style>"#
            ),
        ),
        (
            "CVEntryNoIcon",
            format!(
                r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="CVEntryNoIcon">
    <w:name w:val="CVEntryNoIcon" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:tabs>
        <w:tab w:val="right" w:pos="{noicon_tab1}" />
        <w:tab w:val="left" w:pos="{noicon_ind}" />
      </w:tabs>
      <w:spacing w:before="0" w:after="105" w:line="252" w:lineRule="auto" />
      <w:ind w:left="{noicon_ind}" w:hanging="{noicon_ind}" />
    </w:pPr>
  </w:style>"#
            ),
        ),
    ]
}

fn compute_cv_header_clearance_twips(config: &DocxStyleConfig<'_>) -> u32 {
    let photo_height_pt = config
        .visual_profile
        .and_then(|vp| vp.header_image_rect_pt.as_ref())
        .map(|r| r.height_pt)
        .filter(|h| h.is_finite() && *h >= 24.0 && *h <= 300.0)
        .unwrap_or(92.0);
    let header_text_height_pt = 18.0 + (config.header_contact_line_count as f64) * 14.5 + 8.0;
    let clearance_pt = if photo_height_pt > header_text_height_pt {
        (photo_height_pt - header_text_height_pt).max(0.0) + 6.0
    } else {
        4.0
    };
    ((clearance_pt * 20.0).round() as u32).clamp(0, 2600)
}

fn build_cv_header_clear_style(clearance_twips: u32) -> String {
    format!(
        r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="CVHeaderClear">
    <w:name w:val="CVHeaderClear" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:spacing w:before="0" w:after="{clearance_twips}" w:line="20" w:lineRule="exact" />
    </w:pPr>
    <w:rPr>
      <w:sz w:val="2" />
      <w:szCs w:val="2" />
    </w:rPr>
  </w:style>"#
    )
}

fn build_general_academic_styles(
    heading_font: &str,
    title_font: &str,
    title_sz: u32,
    body_font: &str,
    accent_hex: &str,
    is_curve: bool,
) -> Vec<(&'static str, String)> {
    let effective_title_sz = title_sz.max(32);
    let hyperlink_underline = if is_curve { "none" } else { "single" };
    let mut styles = vec![
        (
            "AbstractTitle",
            format!(
                r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="AbstractTitle">
    <w:name w:val="AbstractTitle" />
    <w:basedOn w:val="Normal" />
    <w:next w:val="Abstract" />
    <w:qFormat />
    <w:pPr>
      <w:keepNext />
      <w:spacing w:before="160" w:after="40" />
      <w:jc w:val="center" />
    </w:pPr>
    <w:rPr>
      <w:rFonts w:ascii="{heading_font}" w:hAnsi="{heading_font}" w:cs="{heading_font}" />
      <w:b />
      <w:sz w:val="22" />
      <w:szCs w:val="22" />
    </w:rPr>
  </w:style>"#
            ),
        ),
        (
            "Abstract",
            r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="Abstract">
    <w:name w:val="Abstract" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:spacing w:before="0" w:after="140" />
      <w:ind w:left="480" w:right="480" />
      <w:jc w:val="both" />
    </w:pPr>
    <w:rPr>
      <w:sz w:val="19" />
      <w:szCs w:val="19" />
    </w:rPr>
  </w:style>"#
                .to_string(),
        ),
        (
            "BlockText",
            format!(
                r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="BlockText">
    <w:name w:val="BlockText" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:pBdr>
        <w:left w:val="single" w:sz="18" w:space="8" w:color="{accent_hex}" />
      </w:pBdr>
      <w:shd w:val="clear" w:color="auto" w:fill="F8FAFC" />
      <w:spacing w:before="80" w:after="120" />
      <w:ind w:left="240" w:right="180" />
    </w:pPr>
  </w:style>"#
            ),
        ),
        (
            "Hyperlink",
            format!(
                r#"  <w:style w:type="character" w:styleId="Hyperlink">
    <w:name w:val="Hyperlink" />
    <w:rPr>
      <w:color w:val="{accent_hex}" />
      <w:u w:val="{hyperlink_underline}" />
    </w:rPr>
  </w:style>"#
            ),
        ),
    ];

    if !is_curve {
        styles.extend([
            (
                "Figure",
                r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="Figure">
    <w:name w:val="Figure" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:keepNext />
      <w:spacing w:before="140" w:after="60" />
      <w:jc w:val="center" />
    </w:pPr>
  </w:style>"#
                    .to_string(),
            ),
            (
                "CaptionedFigure",
                r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="CaptionedFigure">
    <w:name w:val="CaptionedFigure" />
    <w:basedOn w:val="Figure" />
    <w:qFormat />
    <w:pPr>
      <w:keepNext />
      <w:spacing w:before="140" w:after="60" />
      <w:jc w:val="center" />
    </w:pPr>
  </w:style>"#
                    .to_string(),
            ),
            (
                "Caption",
                r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="Caption">
    <w:name w:val="Caption" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:spacing w:before="40" w:after="140" />
      <w:jc w:val="center" />
    </w:pPr>
    <w:rPr>
      <w:i />
      <w:color w:val="374151" />
      <w:sz w:val="19" />
      <w:szCs w:val="19" />
    </w:rPr>
  </w:style>"#
                    .to_string(),
            ),
            (
                "ImageCaption",
                r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="ImageCaption">
    <w:name w:val="ImageCaption" />
    <w:basedOn w:val="Caption" />
    <w:qFormat />
    <w:pPr>
      <w:spacing w:before="40" w:after="160" />
      <w:jc w:val="center" />
    </w:pPr>
  </w:style>"#
                    .to_string(),
            ),
            (
                "TableCaption",
                r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="TableCaption">
    <w:name w:val="TableCaption" />
    <w:basedOn w:val="Caption" />
    <w:qFormat />
    <w:pPr>
      <w:keepNext />
      <w:spacing w:before="140" w:after="60" />
      <w:jc w:val="center" />
    </w:pPr>
  </w:style>"#
                    .to_string(),
            ),
            (
                "Title",
                format!(
                    r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="Title">
    <w:name w:val="Title" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:keepNext />
      <w:spacing w:before="120" w:after="80" />
      <w:jc w:val="center" />
    </w:pPr>
    <w:rPr>
      <w:rFonts w:ascii="{title_font}" w:hAnsi="{title_font}" w:cs="{title_font}" />
      <w:b />
      <w:color w:val="0F172A" />
      <w:sz w:val="{effective_title_sz}" />
      <w:szCs w:val="{effective_title_sz}" />
    </w:rPr>
  </w:style>"#
                ),
            ),
            (
                "Subtitle",
                format!(
                    r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="Subtitle">
    <w:name w:val="Subtitle" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:keepNext />
      <w:spacing w:before="0" w:after="60" />
      <w:jc w:val="center" />
    </w:pPr>
    <w:rPr>
      <w:rFonts w:ascii="{body_font}" w:hAnsi="{body_font}" w:cs="{body_font}" />
      <w:color w:val="{accent_hex}" />
      <w:sz w:val="24" />
      <w:szCs w:val="24" />
    </w:rPr>
  </w:style>"#
                ),
            ),
            (
                "Author",
                format!(
                    r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="Author">
    <w:name w:val="Author" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:spacing w:before="0" w:after="200" />
      <w:jc w:val="center" />
    </w:pPr>
    <w:rPr>
      <w:rFonts w:ascii="{body_font}" w:hAnsi="{body_font}" w:cs="{body_font}" />
      <w:i />
      <w:color w:val="475569" />
      <w:sz w:val="21" />
      <w:szCs w:val="21" />
    </w:rPr>
  </w:style>"#
                ),
            ),
            (
                "CenteredBlock",
                r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="CenteredBlock">
    <w:name w:val="CenteredBlock" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:spacing w:before="80" w:after="80" />
      <w:jc w:val="center" />
    </w:pPr>
  </w:style>"#
                    .to_string(),
            ),
            (
                "RightAlignedBlock",
                r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="RightAlignedBlock">
    <w:name w:val="RightAlignedBlock" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:spacing w:before="80" w:after="80" />
      <w:jc w:val="right" />
    </w:pPr>
  </w:style>"#
                    .to_string(),
            ),
            (
                "TypstCallout",
                r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="TypstCallout">
    <w:name w:val="TypstCallout" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:pBdr>
        <w:top w:val="single" w:sz="6" w:space="6" w:color="CBD5E1" />
        <w:left w:val="single" w:sz="6" w:space="6" w:color="CBD5E1" />
        <w:bottom w:val="single" w:sz="6" w:space="6" w:color="CBD5E1" />
        <w:right w:val="single" w:sz="6" w:space="6" w:color="CBD5E1" />
      </w:pBdr>
      <w:shd w:val="clear" w:color="auto" w:fill="F8FAFC" />
      <w:spacing w:before="120" w:after="120" />
      <w:ind w:left="180" w:right="180" />
      <w:contextualSpacing />
    </w:pPr>
  </w:style>"#
                    .to_string(),
            ),
            (
                "TypstCalloutAccent",
                format!(
                    r#"  <w:style w:type="paragraph" w:customStyle="1" w:styleId="TypstCalloutAccent">
    <w:name w:val="TypstCalloutAccent" />
    <w:basedOn w:val="Normal" />
    <w:qFormat />
    <w:pPr>
      <w:pBdr>
        <w:top w:val="single" w:sz="4" w:space="6" w:color="CBD5E1" />
        <w:left w:val="single" w:sz="18" w:space="8" w:color="{accent_hex}" />
        <w:bottom w:val="single" w:sz="4" w:space="6" w:color="CBD5E1" />
        <w:right w:val="single" w:sz="4" w:space="6" w:color="CBD5E1" />
      </w:pBdr>
      <w:shd w:val="clear" w:color="auto" w:fill="EFF6FF" />
      <w:spacing w:before="120" w:after="120" />
      <w:ind w:left="180" w:right="180" />
      <w:contextualSpacing />
    </w:pPr>
  </w:style>"#
                ),
            ),
        ]);
    }

    styles
}

fn upsert_custom_style(styles_xml: &str, style_id: &str, style_xml: &str) -> Result<String, String> {
    let pattern = format!(
        r#"(?s)[ \t]*<w:style\b[^>]*\bw:styleId="{}"[^>]*>.*?</w:style>"#,
        regex::escape(style_id)
    );
    let style_re = compile_regex(&pattern)?;

    if style_re.is_match(styles_xml) {
        return Ok(style_re.replace(styles_xml, NoExpand(style_xml)).into_owned());
    }

    if styles_xml.contains("</w:styles>") {
        return Ok(styles_xml.replacen("</w:styles>", &format!("{style_xml}\n</w:styles>"), 1));
    }

    Ok(styles_xml.to_string())
}

fn patch_style_block<F>(styles_xml: &str, style_id: &str, transform: F) -> Result<String, String>
where
    F: FnOnce(&str) -> Result<String, String>,
{
    let pattern = format!(
        r#"(?s)<w:style\b[^>]*\bw:styleId="{}"[^>]*>.*?</w:style>"#,
        regex::escape(style_id)
    );
    let style_re = compile_regex(&pattern)?;

    let Some(m) = style_re.find(styles_xml) else {
        return Ok(styles_xml.to_string());
    };

    let patched_block = transform(m.as_str())?;
    let mut result = String::with_capacity(styles_xml.len() + patched_block.len());
    result.push_str(&styles_xml[..m.start()]);
    result.push_str(&patched_block);
    result.push_str(&styles_xml[m.end()..]);
    Ok(result)
}

fn patch_heading1_style(
    block: &str,
    accent_hex: &str,
    heading_font: &str,
    heading_sz: &str,
    is_curve: bool,
) -> Result<String, String> {
    let (new_ppr, color_hex) = if is_curve {
        (
            r#"<w:pPr>
      <w:keepNext />
      <w:keepLines />
      <w:spacing w:before="220" w:after="0" />
      <w:outlineLvl w:val="0" />
    </w:pPr>"#
                .to_string(),
            "000000",
        )
    } else {
        (
            format!(
                r#"<w:pPr>
      <w:keepNext />
      <w:keepLines />
      <w:pBdr>
        <w:bottom w:val="single" w:sz="12" w:space="3" w:color="{accent_hex}" />
      </w:pBdr>
      <w:spacing w:before="220" w:after="80" />
      <w:outlineLvl w:val="0" />
    </w:pPr>"#
            ),
            accent_hex,
        )
    };

    let with_ppr = replace_or_insert_ppr(block, &new_ppr)?;
    patch_rpr(
        &with_ppr,
        &RprPatch {
            font_family: Some(heading_font),
            color_hex: Some(color_hex),
            bold: true,
            sz: Some(heading_sz),
            lang: None,
        },
    )
}

fn patch_heading2_style(
    block: &str,
    accent_hex: &str,
    heading_font: &str,
    is_curve: bool,
) -> Result<String, String> {
    let with_ppr = patch_ppr_spacing(block, r#"<w:spacing w:before="140" w:after="50" />"#)?;
    let with_keep = ensure_ppr_keep_next(&with_ppr)?;
    let color_hex = if is_curve { "000000" } else { accent_hex };
    patch_rpr(
        &with_keep,
        &RprPatch {
            font_family: Some(heading_font),
            color_hex: Some(color_hex),
            bold: true,
            sz: Some("23"),
            lang: None,
        },
    )
}

fn patch_normal_style(
    block: &str,
    body_font: &str,
    body_sz: &str,
    lang: &str,
    justified_body: bool,
    after_twips: u32,
    line_twips: u32,
) -> Result<String, String> {
    let spacing_xml = format!(
        r#"<w:spacing w:after="{after_twips}" w:line="{line_twips}" w:lineRule="auto" />"#
    );
    let with_spacing = patch_ppr_spacing(block, &spacing_xml)?;
    let with_ppr = if justified_body {
        patch_justified_ppr(&with_spacing)?
    } else {
        with_spacing
    };
    patch_rpr(
        &with_ppr,
        &RprPatch {
            font_family: Some(body_font),
            color_hex: Some("111827"),
            bold: false,
            sz: Some(body_sz),
            lang: Some(lang),
        },
    )
}

fn patch_ppr_first_line_indent(style_block: &str, first_line_twips: u32) -> Result<String, String> {
    let ppr_block_re = compile_regex(r"(?s)<w:pPr\b[^>]*>.*?</w:pPr>")?;
    let ind_re = compile_regex(r"(?s)<w:ind\b[^>]*?(?:/>|>.*?</w:ind>)")?;
    let ind_xml = format!(r#"<w:ind w:firstLine="{first_line_twips}" />"#);

    if let Some(m) = ppr_block_re.find(style_block) {
        let ppr = m.as_str();
        let patched_ppr = if ind_re.is_match(ppr) {
            ind_re.replace(ppr, NoExpand(&ind_xml)).into_owned()
        } else {
            let post_ind_re = compile_regex(
                r"<w:(?:contextualSpacing|mirrorIndents|suppressOverlap|jc|textDirection|textAlignment|textboxTightWrap|outlineLvl|divId|cnfStyle|rPr|sectPr|pPrChange)\b",
            )?;
            if let Some(pos) = post_ind_re.find(ppr) {
                let mut rebuilt = String::with_capacity(ppr.len() + ind_xml.len() + 8);
                rebuilt.push_str(&ppr[..pos.start()]);
                rebuilt.push_str(&ind_xml);
                rebuilt.push_str("\n      ");
                rebuilt.push_str(&ppr[pos.start()..]);
                rebuilt
            } else {
                ppr.replacen("</w:pPr>", &format!("\n      {ind_xml}\n    </w:pPr>"), 1)
            }
        };
        let mut out = String::with_capacity(style_block.len() + ind_xml.len() + 8);
        out.push_str(&style_block[..m.start()]);
        out.push_str(&patched_ppr);
        out.push_str(&style_block[m.end()..]);
        return Ok(out);
    }

    let ppr_self_re = compile_regex(r"<w:pPr\b[^>]*/>")?;
    let fresh_ppr = format!("<w:pPr>\n      {ind_xml}\n    </w:pPr>");
    if ppr_self_re.is_match(style_block) {
        return Ok(ppr_self_re
            .replace(style_block, NoExpand(&fresh_ppr))
            .into_owned());
    }

    insert_ppr_before_rpr_or_end(style_block, &fresh_ppr)
}

fn patch_compact_style(block: &str) -> Result<String, String> {
    patch_ppr_spacing(block, r#"<w:spacing w:before="20" w:after="30" />"#)
}

fn patch_justified_ppr(style_block: &str) -> Result<String, String> {
    let ppr_block_re = compile_regex(r"(?s)<w:pPr\b[^>]*>.*?</w:pPr>")?;
    let jc_re = compile_regex(r"(?s)\s*<w:jc\b[^>]*?(?:/>|>.*?</w:jc>)")?;

    if let Some(m) = ppr_block_re.find(style_block) {
        let mut ppr = jc_re.replace_all(m.as_str(), NoExpand("")).into_owned();
        ppr = ppr.replacen("</w:pPr>", "\n      <w:jc w:val=\"both\" />\n    </w:pPr>", 1);
        let mut out = String::with_capacity(style_block.len() + 32);
        out.push_str(&style_block[..m.start()]);
        out.push_str(&ppr);
        out.push_str(&style_block[m.end()..]);
        return Ok(out);
    }

    let ppr_self_re = compile_regex(r"<w:pPr\b[^>]*/>")?;
    let fresh_ppr = "<w:pPr>\n      <w:jc w:val=\"both\" />\n    </w:pPr>";
    if ppr_self_re.is_match(style_block) {
        return Ok(ppr_self_re
            .replace(style_block, NoExpand(fresh_ppr))
            .into_owned());
    }

    insert_ppr_before_rpr_or_end(style_block, fresh_ppr)
}

fn ensure_ppr_keep_next(style_block: &str) -> Result<String, String> {
    let ppr_block_re = compile_regex(r"(?s)<w:pPr\b[^>]*>.*?</w:pPr>")?;
    if let Some(m) = ppr_block_re.find(style_block) {
        if m.as_str().contains("<w:keepNext") {
            return Ok(style_block.to_string());
        }
        let patched_ppr = m.as_str().replacen("<w:pPr>", "<w:pPr>\n      <w:keepNext />", 1);
        let mut out = String::with_capacity(style_block.len() + 24);
        out.push_str(&style_block[..m.start()]);
        out.push_str(&patched_ppr);
        out.push_str(&style_block[m.end()..]);
        return Ok(out);
    }
    Ok(style_block.to_string())
}

fn replace_or_insert_ppr(style_block: &str, new_ppr: &str) -> Result<String, String> {
    let ppr_re = compile_regex(r"(?s)<w:pPr\b[^>]*>.*?</w:pPr>|<w:pPr\b[^>]*/>")?;
    if ppr_re.is_match(style_block) {
        return Ok(ppr_re.replace(style_block, NoExpand(new_ppr)).into_owned());
    }
    insert_ppr_before_rpr_or_end(style_block, new_ppr)
}

fn patch_ppr_spacing(style_block: &str, new_spacing: &str) -> Result<String, String> {
    let ppr_block_re = compile_regex(r"(?s)<w:pPr\b[^>]*>.*?</w:pPr>")?;
    let spacing_re = compile_regex(r"(?s)<w:spacing\b[^>]*?(?:/>|>.*?</w:spacing>)")?;

    if let Some(m) = ppr_block_re.find(style_block) {
        let ppr = m.as_str();
        let patched_ppr = if spacing_re.is_match(ppr) {
            spacing_re.replace(ppr, NoExpand(new_spacing)).into_owned()
        } else {
            ppr.replacen("</w:pPr>", &format!("{new_spacing}</w:pPr>"), 1)
        };
        let mut out = String::with_capacity(style_block.len() + new_spacing.len());
        out.push_str(&style_block[..m.start()]);
        out.push_str(&patched_ppr);
        out.push_str(&style_block[m.end()..]);
        return Ok(out);
    }

    let ppr_self_re = compile_regex(r"<w:pPr\b[^>]*/>")?;
    let fresh_ppr = format!("<w:pPr>\n      {new_spacing}\n    </w:pPr>");
    if ppr_self_re.is_match(style_block) {
        return Ok(ppr_self_re
            .replace(style_block, NoExpand(&fresh_ppr))
            .into_owned());
    }

    insert_ppr_before_rpr_or_end(style_block, &fresh_ppr)
}

fn insert_ppr_before_rpr_or_end(style_block: &str, ppr_xml: &str) -> Result<String, String> {
    let rpr_start_re = compile_regex(r"<w:rPr(?:\s|>|/)")?;
    if let Some(m) = rpr_start_re.find(style_block) {
        let mut out = String::with_capacity(style_block.len() + ppr_xml.len() + 6);
        out.push_str(&style_block[..m.start()]);
        out.push_str(ppr_xml);
        out.push_str("\n    ");
        out.push_str(&style_block[m.start()..]);
        return Ok(out);
    }

    if style_block.contains("</w:style>") {
        return Ok(style_block.replacen("</w:style>", &format!("  {ppr_xml}\n  </w:style>"), 1));
    }

    Ok(style_block.to_string())
}

fn patch_rpr(style_block: &str, patch: &RprPatch<'_>) -> Result<String, String> {
    let rpr_block_re = compile_regex(r"(?s)<w:rPr\b[^>]*>.*?</w:rPr>")?;
    let rpr_self_re = compile_regex(r"<w:rPr\b[^>]*/>")?;

    let mut additions = String::new();
    if let Some(font) = patch.font_family {
        additions.push_str(&format!(
            "\n      <w:rFonts w:ascii=\"{font}\" w:hAnsi=\"{font}\" w:cs=\"{font}\" />"
        ));
    }
    if patch.bold {
        additions.push_str("\n      <w:b />");
    }
    if let Some(hex) = patch.color_hex {
        additions.push_str(&format!("\n      <w:color w:val=\"{hex}\" />"));
    }
    if let Some(val) = patch.sz {
        additions.push_str(&format!(
            "\n      <w:sz w:val=\"{val}\" />\n      <w:szCs w:val=\"{val}\" />"
        ));
    }
    if let Some(lang) = patch.lang {
        additions.push_str(&format!("\n      <w:lang w:val=\"{lang}\" />"));
    }

    if let Some(m) = rpr_block_re.find(style_block) {
        let mut rpr = m.as_str().to_string();
        if patch.font_family.is_some() {
            let fonts_re = compile_regex(r"(?s)\s*<w:rFonts\b[^>]*?(?:/>|>.*?</w:rFonts>)")?;
            rpr = fonts_re.replace_all(&rpr, NoExpand("")).into_owned();
        }
        if patch.bold {
            let b_re = compile_regex(r"(?s)\s*<w:b\b[^>]*?(?:/>|>.*?</w:b>)")?;
            rpr = b_re.replace_all(&rpr, NoExpand("")).into_owned();
        }
        if patch.color_hex.is_some() {
            let color_re = compile_regex(r"(?s)\s*<w:color\b[^>]*?(?:/>|>.*?</w:color>)")?;
            rpr = color_re.replace_all(&rpr, NoExpand("")).into_owned();
        }
        if patch.sz.is_some() {
            let sz_re = compile_regex(r"(?s)\s*<w:sz\b[^>]*?(?:/>|>.*?</w:sz>)")?;
            let sz_cs_re = compile_regex(r"(?s)\s*<w:szCs\b[^>]*?(?:/>|>.*?</w:szCs>)")?;
            rpr = sz_re.replace_all(&rpr, NoExpand("")).into_owned();
            rpr = sz_cs_re.replace_all(&rpr, NoExpand("")).into_owned();
        }
        if patch.lang.is_some() {
            let lang_re = compile_regex(r"(?s)\s*<w:lang\b[^>]*?(?:/>|>.*?</w:lang>)")?;
            rpr = lang_re.replace_all(&rpr, NoExpand("")).into_owned();
        }

        let rpr_replacement = rpr.replacen("</w:rPr>", &format!("{additions}\n    </w:rPr>"), 1);
        let mut out = String::with_capacity(style_block.len() + additions.len());
        out.push_str(&style_block[..m.start()]);
        out.push_str(&rpr_replacement);
        out.push_str(&style_block[m.end()..]);
        return Ok(out);
    }

    let fresh_rpr = format!("<w:rPr>{additions}\n    </w:rPr>");
    if rpr_self_re.is_match(style_block) {
        return Ok(rpr_self_re
            .replace(style_block, NoExpand(&fresh_rpr))
            .into_owned());
    }

    if style_block.contains("</w:style>") {
        return Ok(style_block.replacen("</w:style>", &format!("  {fresh_rpr}\n  </w:style>"), 1));
    }

    Ok(style_block.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_synthetic_reference_docx(document_xml: &str, styles_xml: &str) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut writer = ZipWriter::new(Cursor::new(&mut buf));
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            writer
                .start_file("[Content_Types].xml", opts)
                .expect("start [Content_Types].xml");
            writer
                .write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Types/>"#)
                .expect("write [Content_Types].xml");

            writer
                .start_file("word/document.xml", opts)
                .expect("start word/document.xml");
            writer
                .write_all(document_xml.as_bytes())
                .expect("write word/document.xml");

            writer
                .start_file("word/styles.xml", opts)
                .expect("start word/styles.xml");
            writer
                .write_all(styles_xml.as_bytes())
                .expect("write word/styles.xml");

            writer.finish().expect("finish synthetic docx zip");
        }
        buf
    }

    fn read_zip_entry_string(zip_bytes: &[u8], name: &str) -> String {
        let mut archive = ZipArchive::new(Cursor::new(zip_bytes)).expect("open patched zip");
        let mut entry = archive.by_name(name).expect("find zip entry");
        let mut content = String::new();
        entry
            .read_to_string(&mut content)
            .expect("read zip entry as utf8");
        content
    }

    fn extract_style_block<'a>(styles_xml: &'a str, style_id: &str) -> &'a str {
        let marker = format!(r#"w:styleId="{style_id}""#);
        let id_pos = styles_xml.find(&marker).expect("styleId must exist");
        let start = styles_xml[..id_pos]
            .rfind("<w:style")
            .expect("style start tag");
        let end_rel = styles_xml[id_pos..]
            .find("</w:style>")
            .expect("style end tag");
        &styles_xml[start..id_pos + end_rel + "</w:style>".len()]
    }

    fn sample_document_xml() -> &'static str {
        r#"<?xml version="1.0" encoding="utf-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p>
      <w:pPr>
        <w:pStyle w:val="Heading1" />
      </w:pPr>
      <w:r>
        <w:t xml:space="preserve">Experience</w:t>
      </w:r>
    </w:p>
    <w:sectPr>
      <w:footnotePr>
        <w:numRestart w:val="eachSect" />
      </w:footnotePr>
    </w:sectPr>
  </w:body>
</w:document>"#
    }

    fn sample_styles_xml() -> &'static str {
        r#"<?xml version="1.0" encoding="UTF-8"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:rPrDefault>
      <w:rPr>
        <w:lang w:val="en-US" w:eastAsia="en-US" w:bidi="ar-SA" />
      </w:rPr>
    </w:rPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal">
    <w:name w:val="Normal" />
    <w:qFormat />
  </w:style>
  <w:style w:type="paragraph" w:customStyle="1" w:styleId="BodyText">
    <w:name w:val="Body Text" />
    <w:basedOn w:val="Normal" />
    <w:pPr>
      <w:spacing w:before="0" w:after="120" />
    </w:pPr>
  </w:style>
  <w:style w:type="paragraph" w:customStyle="1" w:styleId="FirstParagraph">
    <w:name w:val="First Paragraph" />
    <w:basedOn w:val="BodyText" />
    <w:pPr>
      <w:spacing w:before="0" w:after="120" />
    </w:pPr>
  </w:style>
  <w:style w:type="paragraph" w:customStyle="1" w:styleId="Compact">
    <w:name w:val="Compact" />
    <w:basedOn w:val="BodyText" />
    <w:qFormat />
    <w:pPr>
      <w:spacing w:before="36" w:after="36" />
    </w:pPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading1">
    <w:name w:val="heading 1" />
    <w:basedOn w:val="Normal" />
    <w:next w:val="BodyText" />
    <w:link w:val="Heading1Char" />
    <w:uiPriority w:val="9" />
    <w:qFormat />
    <w:rsid w:val="00A10FD9" />
    <w:pPr>
      <w:keepNext />
      <w:keepLines />
      <w:spacing w:before="360" w:after="80" />
      <w:outlineLvl w:val="0" />
    </w:pPr>
    <w:rPr>
      <w:rFonts w:asciiTheme="majorHAnsi"
      w:eastAsiaTheme="majorEastAsia" w:hAnsiTheme="majorHAnsi"
      w:cstheme="majorBidi" />
      <w:color w:val="0F4761" w:themeColor="accent1"
      w:themeShade="BF" />
      <w:sz w:val="40" />
      <w:szCs w:val="40" />
    </w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading2">
    <w:name w:val="heading 2" />
    <w:basedOn w:val="Normal" />
    <w:next w:val="BodyText" />
    <w:link w:val="Heading2Char" />
    <w:uiPriority w:val="9" />
    <w:semiHidden />
    <w:unhideWhenUsed />
    <w:qFormat />
    <w:rsid w:val="00A10FD9" />
    <w:pPr>
      <w:keepNext />
      <w:keepLines />
      <w:spacing w:before="160" w:after="80" />
      <w:outlineLvl w:val="1" />
    </w:pPr>
    <w:rPr>
      <w:rFonts w:asciiTheme="majorHAnsi"
      w:eastAsiaTheme="majorEastAsia" w:hAnsiTheme="majorHAnsi"
      w:cstheme="majorBidi" />
      <w:color w:val="0F4761" w:themeColor="accent1"
      w:themeShade="BF" />
      <w:sz w:val="32" />
      <w:szCs w:val="32" />
    </w:rPr>
  </w:style>
  <w:style w:type="table" w:default="1" w:styleId="Table">
    <w:name w:val="Table" />
    <w:basedOn w:val="TableNormal" />
    <w:qFormat />
    <w:tblPr>
      <w:tblInd w:w="0" w:type="dxa" />
      <w:tblCellMar>
        <w:top w:w="0" w:type="dxa" />
        <w:left w:w="108" w:type="dxa" />
        <w:bottom w:w="0" w:type="dxa" />
        <w:right w:w="108" w:type="dxa" />
      </w:tblCellMar>
    </w:tblPr>
    <w:tblStylePr w:type="firstRow">
      <w:tcPr>
        <w:tcBorders>
          <w:bottom w:val="single"/>
        </w:tcBorders>
        <w:vAlign w:val="bottom"/>
      </w:tcPr>
    </w:tblStylePr>
  </w:style>
</w:styles>"#
    }

    #[test]
    fn patch_reference_docx_applies_curve_styles_and_custom_cv_hierarchy() {
        let raw = build_synthetic_reference_docx(sample_document_xml(), sample_styles_xml());
        let config = DocxStyleConfig {
            accent_hex: Some("0a66c2"),
            is_curve: true,
            detected_language: "es",
            visual_profile: None,
            ..Default::default()
        };
        let patched = patch_reference_docx_bytes(&raw, &config).expect("patch reference docx bytes");

        let archive = ZipArchive::new(Cursor::new(&patched)).expect("valid patched ZIP");
        assert_eq!(archive.len(), 3);

        let doc_xml = read_zip_entry_string(&patched, "word/document.xml");
        assert!(doc_xml.contains(r#"<w:pgSz w:w="11906" w:h="16838""#));
        assert!(doc_xml.contains(r#"<w:pgMar w:top="1008""#));
        assert!(!doc_xml.contains("<w:cols"));
        assert_eq!(doc_xml.matches("<w:pgSz").count(), 1);
        assert_eq!(doc_xml.matches("<w:pgMar").count(), 1);

        let styles_xml = read_zip_entry_string(&patched, "word/styles.xml");
        assert!(styles_xml.contains(r#"<w:lang w:val="es-ES" />"#));
        assert!(!styles_xml.contains("w:themeColor"));
        assert!(!styles_xml.contains("w:themeShade"));
        assert!(!styles_xml.contains("w:asciiTheme"));

        let h1 = extract_style_block(&styles_xml, "Heading1");
        assert!(h1.contains(r#"<w:color w:val="000000" />"#));
        assert!(h1.contains(r#"<w:spacing w:before="220" w:after="0" />"#));
        assert!(h1.contains(r#"<w:sz w:val="28" />"#));
        assert!(!h1.contains("<w:pBdr"));

        let h2 = extract_style_block(&styles_xml, "Heading2");
        assert!(h2.contains(r#"<w:color w:val="000000" />"#));
        assert!(h2.contains(r#"<w:sz w:val="23" />"#));
        assert!(h2.contains(r#"<w:spacing w:before="140" w:after="50" />"#));

        let normal = extract_style_block(&styles_xml, "Normal");
        assert!(normal.contains(r#"<w:sz w:val="21" />"#));
        assert!(normal.contains(r#"<w:lang w:val="es-ES" />"#));
        assert!(!normal.contains(r#"<w:jc w:val="both" />"#));

        for custom_id in [
            "CVName",
            "CVContact",
            "CVJustified",
            "CVSwishBar",
            "CVEntry",
            "CVEntryWide",
            "CVEntryNoIcon",
        ] {
            assert!(
                styles_xml.contains(&format!(r#"w:styleId="{custom_id}""#)),
                "missing custom style {custom_id}"
            );
        }

        let cv_entry = extract_style_block(&styles_xml, "CVEntry");
        assert!(cv_entry.contains(r#"<w:ind w:left="2240" w:hanging="2240" />"#));
        assert!(cv_entry.contains(r#"<w:tab w:val="right" w:pos="1650" />"#));
        assert!(cv_entry.contains(r#"<w:tab w:val="left" w:pos="1880" />"#));
        assert!(cv_entry.contains(r#"<w:tab w:val="left" w:pos="2240" />"#));

        let cv_entry_wide = extract_style_block(&styles_xml, "CVEntryWide");
        assert!(cv_entry_wide.contains(r#"<w:ind w:left="3340" w:hanging="3340" />"#));
        assert!(cv_entry_wide.contains(r#"<w:tab w:val="right" w:pos="2750" />"#));

        let cv_entry_no_icon = extract_style_block(&styles_xml, "CVEntryNoIcon");
        assert!(cv_entry_no_icon.contains(r#"<w:ind w:left="3050" w:hanging="3050" />"#));
        assert!(cv_entry_no_icon.contains(r#"<w:tab w:val="right" w:pos="2750" />"#));

        let cv_contact = extract_style_block(&styles_xml, "CVContact");
        assert!(cv_contact.contains(r#"<w:tab w:val="left" w:pos="3800" />"#));
        assert!(cv_contact.contains(r#"<w:tab w:val="left" w:pos="7000" />"#));

        let cv_swish = extract_style_block(&styles_xml, "CVSwishBar");
        assert!(cv_swish.contains(r#"w:line="60" w:lineRule="exact""#));
        assert!(cv_swish.contains(r#"<w:keepNext />"#));

        let cv_justified = extract_style_block(&styles_xml, "CVJustified");
        assert!(cv_justified.contains(r#"<w:jc w:val="both" />"#));

        let table = extract_style_block(&styles_xml, "Table");
        assert!(table.contains(r#"w:val="none""#));
        assert!(!table.contains(r#"w:type="firstRow""#));
    }

    #[test]
    fn patch_reference_docx_applies_visual_profile_columns_language_and_booktabs() {
        let doc_with_existing_pg = r#"<?xml version="1.0" encoding="utf-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:sectPr>
      <w:pgSz w:w="12240" w:h="15840" />
      <w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" />
      <w:cols w:num="1" />
    </w:sectPr>
  </w:body>
</w:document>"#;

        let profile = PdfVisualProfile {
            page_width_pt: 612.0,
            page_height_pt: 792.0,
            margins_pt: PdfMarginsPt {
                top: 40.0,
                right: 36.0,
                bottom: 40.0,
                left: 36.0,
            },
            body_font: Some(PdfFontProfile {
                family: "ABCDEF+Times-Roman".to_string(),
                size_pt: 10.0,
                bold: false,
                serif: true,
                color_hex: None,
            }),
            heading_font: Some(PdfFontProfile {
                family: "Helvetica-Bold".to_string(),
                size_pt: 12.0,
                bold: true,
                serif: false,
                color_hex: None,
            }),
            title_font: Some(PdfFontProfile {
                family: "Helvetica-Bold".to_string(),
                size_pt: 18.0,
                bold: true,
                serif: false,
                color_hex: None,
            }),
            is_justified_body: true,
            column_count: 2,
            header_image_rect_pt: None,
            ..Default::default()
        };

        let raw = build_synthetic_reference_docx(doc_with_existing_pg, sample_styles_xml());

        for bad_accent in [None, Some("invalid"), Some("12345"), Some("GGGGGG")] {
            let config = DocxStyleConfig {
                accent_hex: bad_accent,
                is_curve: false,
                detected_language: "es-ES",
                visual_profile: Some(&profile),
                ..Default::default()
            };
            let patched = patch_reference_docx_bytes(&raw, &config)
                .expect("patch reference docx with visual profile");

            let doc_xml = read_zip_entry_string(&patched, "word/document.xml");
            assert!(doc_xml.contains(r#"<w:pgSz w:w="12240" w:h="15840" />"#));
            assert!(
                doc_xml.contains(
                    r#"<w:pgMar w:top="800" w:right="720" w:bottom="800" w:left="720""#
                )
            );
            assert!(doc_xml.contains(r#"<w:cols w:num="2" w:space="360" />"#));
            assert_eq!(doc_xml.matches("<w:pgSz").count(), 1);
            assert_eq!(doc_xml.matches("<w:pgMar").count(), 1);
            assert_eq!(doc_xml.matches("<w:cols").count(), 1);

            let styles_xml = read_zip_entry_string(&patched, "word/styles.xml");
            assert!(styles_xml.contains(r#"<w:lang w:val="es-ES" />"#));

            let h1 = extract_style_block(&styles_xml, "Heading1");
            assert!(h1.contains(r#"<w:color w:val="0F4761" />"#));
            assert!(
                h1.contains(r#"<w:bottom w:val="single" w:sz="12" w:space="3" w:color="0F4761" />"#)
            );
            assert!(h1.contains(r#"<w:sz w:val="24" />"#));

            let normal = extract_style_block(&styles_xml, "Normal");
            assert!(normal.contains(r#"<w:sz w:val="20" />"#));
            assert!(normal.contains(r#"<w:jc w:val="both" />"#));
            assert!(normal.contains(r#"w:ascii="Georgia""#));

            let body_text = extract_style_block(&styles_xml, "BodyText");
            assert!(body_text.contains(r#"<w:jc w:val="both" />"#));

            let table = extract_style_block(&styles_xml, "Table");
            assert!(table.contains(r#"<w:tblW w:w="5000" w:type="pct" />"#));
            assert!(table.contains(r#"<w:jc w:val="center" />"#));
            assert!(table.contains(r#"<w:tblLayout w:type="autofit" />"#));
            assert!(table.contains(r#"<w:top w:w="50" w:type="dxa" />"#));
            assert!(table.contains(r#"<w:left w:w="80" w:type="dxa" />"#));
            assert!(table.contains(r#"<w:sz w:val="19" />"#));
            assert!(table.contains(r#"<w:szCs w:val="19" />"#));
            assert!(table.contains(r#"<w:vAlign w:val="center" />"#));
            assert!(!table.contains(r#"<w:vAlign w:val="bottom" />"#));
            assert!(table.contains(r#"<w:top w:val="single" w:sz="8" w:space="0" w:color="374151" />"#));
            assert!(
                table.contains(r#"<w:bottom w:val="single" w:sz="8" w:space="0" w:color="374151" />"#)
            );
            assert!(
                table.contains(r#"<w:bottom w:val="single" w:sz="6" w:space="0" w:color="374151" />"#)
            );
            assert!(table.contains(r#"<w:insideV w:val="none""#));
            assert!(table.contains(r#"w:type="firstRow""#));
        }
    }

    #[test]
    fn resolve_font_family_maps_tex_and_office_fonts_cleanly() {
        let cmr = PdfFontProfile {
            family: "CMR10".to_string(),
            size_pt: 10.0,
            bold: false,
            serif: false,
            color_hex: None,
        };
        assert_eq!(resolve_font_family(Some(&cmr), false), "Georgia");

        let lmss = PdfFontProfile {
            family: "LMSS10".to_string(),
            size_pt: 11.0,
            bold: true,
            serif: false,
            color_hex: None,
        };
        assert_eq!(resolve_font_family(Some(&lmss), true), "Calibri");

        let f1 = PdfFontProfile {
            family: "F1".to_string(),
            size_pt: 10.0,
            bold: false,
            serif: true,
            color_hex: None,
        };
        assert_eq!(resolve_font_family(Some(&f1), false), "Georgia");

        assert_eq!(resolve_font_family(None, true), "Georgia");
        assert_eq!(resolve_font_family(None, false), "Calibri");
    }

    #[test]
    fn resolve_font_family_uses_installed_fontdb_family_when_present() {
        let installed = system_font_families();
        if let Some(first) = installed.iter().find(|name| !is_raw_tex_font_name(name)) {
            let suffixed = PdfFontProfile {
                family: format!("ABCDEF+{}-Bold", first.to_ascii_lowercase()),
                size_pt: 11.0,
                bold: true,
                serif: false,
                color_hex: None,
            };
            assert_eq!(resolve_font_family(Some(&suffixed), false), *first);
        }
    }

    #[test]
    fn patch_reference_docx_clamps_margins_skips_curve_cols_and_inserts_doc_defaults() {
        let minimal_styles = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal">
    <w:name w:val="Normal" />
  </w:style>
</w:styles>"#;
        let profile = PdfVisualProfile {
            page_width_pt: 400.0,
            page_height_pt: 600.0,
            margins_pt: PdfMarginsPt {
                top: 5.0,
                right: 200.0,
                bottom: 5.0,
                left: 200.0,
            },
            body_font: None,
            heading_font: None,
            title_font: None,
            is_justified_body: true,
            column_count: 2,
            header_image_rect_pt: None,
            ..Default::default()
        };
        let raw = build_synthetic_reference_docx(sample_document_xml(), minimal_styles);
        let config = DocxStyleConfig {
            accent_hex: None,
            is_curve: true,
            detected_language: "fr",
            visual_profile: Some(&profile),
            ..Default::default()
        };
        let patched = patch_reference_docx_bytes(&raw, &config).expect("patch minimal docx");

        let doc_xml = read_zip_entry_string(&patched, "word/document.xml");
        assert!(doc_xml.contains(r#"<w:pgSz w:w="8000" w:h="12000" />"#));
        assert!(
            doc_xml.contains(
                r#"<w:pgMar w:top="480" w:right="2160" w:bottom="480" w:left="2160""#
            )
        );
        // Curve CVs never enable 2-column <w:cols>
        assert!(!doc_xml.contains("<w:cols"));

        let styles_xml = read_zip_entry_string(&patched, "word/styles.xml");
        assert!(styles_xml.contains("<w:docDefaults>"));
        assert!(styles_xml.contains(r#"<w:lang w:val="fr-FR" />"#));
        // content_w = 8000 - 4320 = 3680 -> scale clamped to 0.75 -> 2240 * 0.75 = 1680
        let cv_entry = extract_style_block(&styles_xml, "CVEntry");
        assert!(cv_entry.contains(r#"<w:ind w:left="1680" w:hanging="1680" />"#));
    }

    #[tokio::test]
    async fn generate_default_reference_docx_returns_none_when_pandoc_missing() {
        let dir = tempfile::tempdir().expect("create temp dir");
        let missing_exe = dir.path().join("nonexistent-pandoc-binary");
        let config = DocxStyleConfig {
            accent_hex: Some("0a66c2"),
            is_curve: true,
            detected_language: "en-US",
            visual_profile: None,
            ..Default::default()
        };
        let result = generate_default_reference_docx(&missing_exe, dir.path(), &config).await;
        assert!(result.is_none());
    }

    #[test]
    fn resolve_font_family_with_source_prefers_source_for_generic_pdf_fonts() {
        let generic_serif = PdfFontProfile {
            family: "serif".to_string(),
            size_pt: 14.0,
            bold: true,
            serif: true,
            color_hex: None,
        };
        let expected_cabin = find_installed_font("Cabin")
            .map(str::to_string)
            .unwrap_or_else(|| "Calibri".to_string());
        assert_eq!(
            resolve_font_family_with_source(Some(&generic_serif), Some("Cabin"), true, false),
            expected_cabin
        );

        let pdfjs_synthetic = PdfFontProfile {
            family: "g_d0_f1".to_string(),
            size_pt: 10.5,
            bold: false,
            serif: true,
            color_hex: None,
        };
        let expected_cochineal = find_installed_font("Cochineal")
            .map(str::to_string)
            .unwrap_or_else(|| "Georgia".to_string());
        assert_eq!(
            resolve_font_family_with_source(
                Some(&pdfjs_synthetic),
                Some("Cochineal"),
                false,
                true
            ),
            expected_cochineal
        );

        let times = PdfFontProfile {
            family: "ABCDEF+Times-Roman".to_string(),
            size_pt: 14.0,
            bold: true,
            serif: true,
            color_hex: None,
        };
        assert_eq!(
            resolve_font_family_with_source(Some(&times), Some("Cabin"), true, false),
            expected_cabin
        );
        assert_eq!(
            resolve_font_family_with_source(Some(&times), None, true, false),
            expected_cabin
        );

        assert!(is_generic_or_internal_pdf_font(""));
        assert!(is_generic_or_internal_pdf_font("serif"));
        assert!(is_generic_or_internal_pdf_font("sans-serif"));
        assert!(is_generic_or_internal_pdf_font("monospace"));
        assert!(is_generic_or_internal_pdf_font("g_d0_f2"));
        assert!(is_generic_or_internal_pdf_font("CMR10"));
        assert!(is_generic_or_internal_pdf_font("LMSS10"));
        assert!(is_generic_or_internal_pdf_font("F1"));
        assert!(!is_generic_or_internal_pdf_font("Times-Roman"));
        assert!(!is_generic_or_internal_pdf_font("Cabin"));
    }

    #[test]
    fn patch_reference_docx_computes_dynamic_cv_header_clear_style() {
        let raw = build_synthetic_reference_docx(sample_document_xml(), sample_styles_xml());

        // Case 1: photo taller than header text -> (110.0 - 69.5) + 6.0 = 46.5pt = 930 twips
        let vp_tall = PdfVisualProfile {
            header_image_rect_pt: Some(PdfImageRectPt {
                x_pt: 40.0,
                y_pt: 40.0,
                width_pt: 85.0,
                height_pt: 110.0,
            }),
            ..Default::default()
        };
        let cfg_tall = DocxStyleConfig {
            is_curve: true,
            detected_language: "en-US",
            visual_profile: Some(&vp_tall),
            header_contact_line_count: 3,
            ..Default::default()
        };
        let patched_tall = patch_reference_docx_bytes(&raw, &cfg_tall).expect("patch tall header");
        let styles_tall = read_zip_entry_string(&patched_tall, "word/styles.xml");
        let clear_tall = extract_style_block(&styles_tall, "CVHeaderClear");
        assert!(clear_tall.contains(r#"w:after="930""#));
        assert!(clear_tall.contains(r#"w:line="20" w:lineRule="exact""#));
        assert!(clear_tall.contains(r#"<w:sz w:val="2" />"#));

        // Case 2: contact lines taller than photo -> 4.0pt = 80 twips
        let vp_short = PdfVisualProfile {
            header_image_rect_pt: Some(PdfImageRectPt {
                x_pt: 40.0,
                y_pt: 40.0,
                width_pt: 85.0,
                height_pt: 80.0,
            }),
            ..Default::default()
        };
        let cfg_short = DocxStyleConfig {
            is_curve: true,
            detected_language: "en-US",
            visual_profile: Some(&vp_short),
            header_contact_line_count: 5,
            ..Default::default()
        };
        let patched_short =
            patch_reference_docx_bytes(&raw, &cfg_short).expect("patch short header");
        let styles_short = read_zip_entry_string(&patched_short, "word/styles.xml");
        let clear_short = extract_style_block(&styles_short, "CVHeaderClear");
        assert!(clear_short.contains(r#"w:after="80""#));

        // Case 3: huge photo clamped at 2600 twips
        let vp_clamped = PdfVisualProfile {
            header_image_rect_pt: Some(PdfImageRectPt {
                x_pt: 40.0,
                y_pt: 40.0,
                width_pt: 200.0,
                height_pt: 260.0,
            }),
            ..Default::default()
        };
        let cfg_clamped = DocxStyleConfig {
            is_curve: true,
            detected_language: "en-US",
            visual_profile: Some(&vp_clamped),
            header_contact_line_count: 0,
            ..Default::default()
        };
        let patched_clamped =
            patch_reference_docx_bytes(&raw, &cfg_clamped).expect("patch clamped header");
        let styles_clamped = read_zip_entry_string(&patched_clamped, "word/styles.xml");
        let clear_clamped = extract_style_block(&styles_clamped, "CVHeaderClear");
        assert!(clear_clamped.contains(r#"w:after="2600""#));

        // Case 4: non-curve documents omit CVHeaderClear
        let cfg_article = DocxStyleConfig {
            is_curve: false,
            detected_language: "en-US",
            visual_profile: Some(&vp_tall),
            header_contact_line_count: 3,
            ..Default::default()
        };
        let patched_article =
            patch_reference_docx_bytes(&raw, &cfg_article).expect("patch non-curve");
        let styles_article = read_zip_entry_string(&patched_article, "word/styles.xml");
        assert!(!styles_article.contains(r#"w:styleId="CVHeaderClear""#));
    }

    #[test]
    fn patch_reference_docx_upserts_academic_and_hyperlink_styles_cleanly() {
        let styles_with_existing_hyperlink = sample_styles_xml().replacen(
            "</w:styles>",
            r#"  <w:style w:type="character" w:styleId="Hyperlink">
    <w:name w:val="Hyperlink" />
    <w:rPr>
      <w:color w:val="0563C1" />
      <w:u w:val="single" />
    </w:rPr>
  </w:style>
</w:styles>"#,
            1,
        );
        let raw =
            build_synthetic_reference_docx(sample_document_xml(), &styles_with_existing_hyperlink);

        // Article mode (!is_curve): Hyperlink is underlined
        let article_cfg = DocxStyleConfig {
            accent_hex: Some("#1d4ed8"),
            is_curve: false,
            detected_language: "en",
            source_heading_font: Some("Cabin"),
            source_heading_is_sans: Some(true),
            ..Default::default()
        };
        let patched_article =
            patch_reference_docx_bytes(&raw, &article_cfg).expect("patch article styles");
        let article_xml = read_zip_entry_string(&patched_article, "word/styles.xml");

        assert_eq!(article_xml.matches("<w:style ").count(), article_xml.matches("</w:style>").count());
        assert_eq!(article_xml.matches(r#"w:styleId="Hyperlink""#).count(), 1);
        assert_eq!(article_xml.matches(r#"w:styleId="AbstractTitle""#).count(), 1);
        assert_eq!(article_xml.matches(r#"w:styleId="Abstract""#).count(), 1);
        assert_eq!(article_xml.matches(r#"w:styleId="BlockText""#).count(), 1);

        let abstract_title = extract_style_block(&article_xml, "AbstractTitle");
        assert!(abstract_title.contains(r#"<w:jc w:val="center" />"#));
        assert!(abstract_title.contains("<w:b />"));
        assert!(abstract_title.contains(r#"<w:sz w:val="22" />"#));
        assert!(abstract_title.contains(r#"<w:spacing w:before="160" w:after="40" />"#));

        let abstract_body = extract_style_block(&article_xml, "Abstract");
        assert!(abstract_body.contains(r#"<w:basedOn w:val="Normal" />"#));
        assert!(abstract_body.contains(r#"<w:ind w:left="480" w:right="480" />"#));
        assert!(abstract_body.contains(r#"<w:jc w:val="both" />"#));
        assert!(abstract_body.contains(r#"<w:spacing w:before="0" w:after="140" />"#));
        assert!(abstract_body.contains(r#"<w:sz w:val="19" />"#));

        let block_text = extract_style_block(&article_xml, "BlockText");
        assert!(block_text.contains(r#"<w:basedOn w:val="Normal" />"#));
        assert!(block_text.contains(
            r#"<w:left w:val="single" w:sz="18" w:space="8" w:color="1D4ED8" />"#
        ));
        assert!(block_text.contains(r#"<w:shd w:val="clear" w:color="auto" w:fill="F8FAFC" />"#));
        assert!(block_text.contains(r#"<w:ind w:left="240" w:right="180" />"#));
        assert!(block_text.contains(r#"<w:spacing w:before="80" w:after="120" />"#));

        let article_hyperlink = extract_style_block(&article_xml, "Hyperlink");
        assert!(article_hyperlink.contains(r#"w:type="character""#));
        assert!(article_hyperlink.contains(r#"<w:color w:val="1D4ED8" />"#));
        assert!(article_hyperlink.contains(r#"<w:u w:val="single" />"#));

        for style_id in [
            "Figure",
            "CaptionedFigure",
            "Caption",
            "ImageCaption",
            "TableCaption",
        ] {
            let block = extract_style_block(&article_xml, style_id);
            assert!(
                block.contains(r#"<w:jc w:val="center" />"#),
                "{style_id} must center align"
            );
        }
        let caption = extract_style_block(&article_xml, "Caption");
        assert!(caption.contains("<w:i />"));
        assert!(caption.contains(r#"<w:sz w:val="19" />"#));

        for style_id in [
            "Title",
            "Subtitle",
            "Author",
            "CenteredBlock",
        ] {
            let block = extract_style_block(&article_xml, style_id);
            assert!(
                block.contains(r#"<w:jc w:val="center" />"#),
                "{style_id} must center align"
            );
        }

        let title_block = extract_style_block(&article_xml, "Title");
        assert!(title_block.contains(r#"<w:sz w:val="35" />"#));
        assert!(title_block.contains(r#"<w:b />"#));

        let subtitle_block = extract_style_block(&article_xml, "Subtitle");
        assert!(subtitle_block.contains(r#"<w:color w:val="1D4ED8" />"#));
        assert!(subtitle_block.contains(r#"<w:sz w:val="24" />"#));

        let author_block = extract_style_block(&article_xml, "Author");
        assert!(author_block.contains("<w:i />"));
        assert!(author_block.contains(r#"<w:color w:val="475569" />"#));

        let right_block = extract_style_block(&article_xml, "RightAlignedBlock");
        assert!(right_block.contains(r#"<w:jc w:val="right" />"#));

        let callout = extract_style_block(&article_xml, "TypstCallout");
        assert!(callout.contains(r#"w:color="CBD5E1""#));
        assert!(callout.contains(r#"w:fill="F8FAFC""#));
        assert!(callout.contains(r#"<w:contextualSpacing />"#));

        let callout_accent = extract_style_block(&article_xml, "TypstCalloutAccent");
        assert!(callout_accent.contains(r#"w:sz="18""#));
        assert!(callout_accent.contains(r#"w:color="1D4ED8""#));
        assert!(callout_accent.contains(r#"w:fill="EFF6FF""#));
        assert!(callout_accent.contains(r#"<w:contextualSpacing />"#));

        // Curve CV mode (is_curve): Hyperlink removes underline and figure/typst styles are omitted
        let curve_cfg = DocxStyleConfig {
            accent_hex: Some("0a66c2"),
            is_curve: true,
            detected_language: "es",
            ..Default::default()
        };
        let patched_curve =
            patch_reference_docx_bytes(&raw, &curve_cfg).expect("patch curve styles");
        let curve_xml = read_zip_entry_string(&patched_curve, "word/styles.xml");
        let curve_hyperlink = extract_style_block(&curve_xml, "Hyperlink");
        assert!(curve_hyperlink.contains(r#"<w:color w:val="0A66C2" />"#));
        assert!(curve_hyperlink.contains(r#"<w:u w:val="none" />"#));
        assert!(!curve_xml.contains(r#"w:styleId="Figure""#));
        assert!(!curve_xml.contains(r#"w:styleId="CaptionedFigure""#));
        assert!(!curve_xml.contains(r#"w:styleId="ImageCaption""#));
        assert!(!curve_xml.contains(r#"w:styleId="TableCaption""#));
        assert!(!curve_xml.contains(r#"w:styleId="TypstCallout""#));
        assert!(!curve_xml.contains(r#"w:styleId="TypstCalloutAccent""#));
        assert!(!curve_xml.contains(r#"w:styleId="CenteredBlock""#));
        assert!(!curve_xml.contains(r#"w:styleId="RightAlignedBlock""#));
    }

    #[test]
    fn compute_content_width_twips_uses_visual_profile_and_clamps_floor() {
        // Default A4: 11906 - (1152 + 1152) = 9602
        assert_eq!(compute_content_width_twips(None), 9602);

        let letter = PdfVisualProfile {
            page_width_pt: 612.0,
            page_height_pt: 792.0,
            margins_pt: PdfMarginsPt {
                top: 72.0,
                right: 72.0,
                bottom: 72.0,
                left: 72.0,
            },
            ..Default::default()
        };
        // 612*20 - (72*20 + 72*20) = 12240 - 2880 = 9360
        assert_eq!(compute_content_width_twips(Some(&letter)), 9360);

        let narrow = PdfVisualProfile {
            page_width_pt: 250.0,
            page_height_pt: 400.0,
            margins_pt: PdfMarginsPt {
                top: 36.0,
                right: 108.0,
                bottom: 36.0,
                left: 108.0,
            },
            ..Default::default()
        };
        // 5000 - (2160 + 2160) = 680 -> clamped to 4320
        assert_eq!(compute_content_width_twips(Some(&narrow)), 4320);
    }

    #[test]
    fn patch_reference_docx_applies_paragraph_spacing_leading_and_indent_rules() {
        let raw = build_synthetic_reference_docx(sample_document_xml(), sample_styles_xml());
        let vp = PdfVisualProfile {
            is_justified_body: true,
            line_spacing_multiple: Some(1.5),
            first_line_indent_pt: Some(12.0),
            paragraph_spacing_pt: Some(10.0),
            ..Default::default()
        };

        // Source overrides win over visual profile
        let cfg_source_override = DocxStyleConfig {
            is_curve: false,
            detected_language: "en-US",
            visual_profile: Some(&vp),
            source_justify: Some(false),
            source_line_spacing_multiple: Some(2.0),
            source_first_line_indent_pt: Some(18.0),
            source_paragraph_spacing_pt: Some(6.0),
            ..Default::default()
        };
        let patched =
            patch_reference_docx_bytes(&raw, &cfg_source_override).expect("patch source rules");
        let styles_xml = read_zip_entry_string(&patched, "word/styles.xml");

        let normal = extract_style_block(&styles_xml, "Normal");
        assert!(normal.contains(r#"<w:spacing w:after="120" w:line="480" w:lineRule="auto" />"#));
        assert!(!normal.contains(r#"<w:jc w:val="both" />"#));

        let body_text = extract_style_block(&styles_xml, "BodyText");
        assert!(body_text.contains(r#"<w:ind w:firstLine="360" />"#));
        assert!(!body_text.contains(r#"<w:jc w:val="both" />"#));

        let first_para = extract_style_block(&styles_xml, "FirstParagraph");
        assert!(first_para.contains(r#"<w:ind w:firstLine="0" />"#));

        // Visual profile applies when source overrides are None, and <w:ind> precedes <w:jc>
        let cfg_vp = DocxStyleConfig {
            is_curve: false,
            detected_language: "es-ES",
            visual_profile: Some(&vp),
            ..Default::default()
        };
        let patched_vp = patch_reference_docx_bytes(&raw, &cfg_vp).expect("patch vp rules");
        let styles_vp = read_zip_entry_string(&patched_vp, "word/styles.xml");

        let normal_vp = extract_style_block(&styles_vp, "Normal");
        assert!(normal_vp.contains(r#"<w:spacing w:after="200" w:line="360" w:lineRule="auto" />"#));
        assert!(normal_vp.contains(r#"<w:jc w:val="both" />"#));

        let body_vp = extract_style_block(&styles_vp, "BodyText");
        let ind_pos = body_vp.find(r#"<w:ind w:firstLine="240" />"#).expect("BodyText ind");
        let jc_pos = body_vp.find(r#"<w:jc w:val="both" />"#).expect("BodyText jc");
        assert!(ind_pos < jc_pos, "ECMA-376 CT_PPr requires ind before jc");

        let first_vp = extract_style_block(&styles_vp, "FirstParagraph");
        let fp_ind_pos = first_vp.find(r#"<w:ind w:firstLine="0" />"#).expect("FirstParagraph ind");
        let fp_jc_pos = first_vp.find(r#"<w:jc w:val="both" />"#).expect("FirstParagraph jc");
        assert!(fp_ind_pos < fp_jc_pos);

        // Curve mode suppresses first-line indent and justification
        let cfg_curve = DocxStyleConfig {
            is_curve: true,
            detected_language: "en-US",
            visual_profile: Some(&vp),
            source_justify: Some(true),
            source_first_line_indent_pt: Some(18.0),
            ..Default::default()
        };
        let patched_curve = patch_reference_docx_bytes(&raw, &cfg_curve).expect("patch curve");
        let styles_curve = read_zip_entry_string(&patched_curve, "word/styles.xml");
        let body_curve = extract_style_block(&styles_curve, "BodyText");
        assert!(!body_curve.contains("<w:ind"));
        assert!(!body_curve.contains(r#"<w:jc w:val="both" />"#));
    }
}
