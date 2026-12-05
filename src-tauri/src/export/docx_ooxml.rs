use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use roxmltree::{Document, Node};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const EMU_PER_PT: f64 = 12_700.0;
const PHOTO_WIDTH_MIN_PT: f64 = 36.0;
const PHOTO_WIDTH_MAX_PT: f64 = 220.0;
const PHOTO_HEIGHT_MIN_PT: f64 = 36.0;
const PHOTO_HEIGHT_MAX_PT: f64 = 400.0;

const INLINE_ICON_MAX_CX_EMU: u64 = 400_000;
const INLINE_ICON_MAX_CY_EMU: u64 = 220_000;

const INLINE_ICON_POSITION_XML: &str = r#"<w:position w:val="-3"/>"#;
const INLINE_ICON_RPR_XML: &str = r#"<w:rPr><w:position w:val="-3"/></w:rPr>"#;

const BORDERLESS_TBL_BORDERS_XML: &str = concat!(
    "<w:tblBorders>",
    r#"<w:top w:val="none" w:sz="0" w:space="0" w:color="auto"/>"#,
    r#"<w:left w:val="none" w:sz="0" w:space="0" w:color="auto"/>"#,
    r#"<w:bottom w:val="none" w:sz="0" w:space="0" w:color="auto"/>"#,
    r#"<w:right w:val="none" w:sz="0" w:space="0" w:color="auto"/>"#,
    r#"<w:insideH w:val="none" w:sz="0" w:space="0" w:color="auto"/>"#,
    r#"<w:insideV w:val="none" w:sz="0" w:space="0" w:color="auto"/>"#,
    "</w:tblBorders>",
);

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Default)]
pub struct DocxPostProcessOptions {
    pub is_curve: bool,
    pub has_header_photo: bool,
    pub header_photo_width_pt: Option<f64>,
    pub header_photo_height_pt: Option<f64>,
}

#[derive(Debug, Clone)]
struct TextEdit {
    start: usize,
    end: usize,
    replacement: String,
}

struct TempFileGuard {
    path: PathBuf,
    armed: bool,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Post-processes a Pandoc-generated `.docx` archive in place by rewriting
/// `word/document.xml` and preserving all other ZIP entries verbatim.
///
/// The updated archive is validated with `roxmltree` and written atomically via
/// a sibling temporary file before renaming over `docx_path`.
pub fn post_process_docx(
    docx_path: &Path,
    options: &DocxPostProcessOptions,
) -> Result<(), String> {
    let parent_dir = docx_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp_path = parent_dir.join(format!(
        ".sciencebatch-ooxml-{}-{seq}.tmp",
        std::process::id()
    ));
    let mut temp_guard = TempFileGuard::new(temp_path.clone());

    let saw_document_xml = {
        let input_file = File::open(docx_path).map_err(|e| {
            format!(
                "export.io_failed: Failed to open DOCX file {}: {e}",
                docx_path.display()
            )
        })?;
        let mut archive = ZipArchive::new(BufReader::new(input_file)).map_err(|e| {
            format!(
                "export.ooxml_invalid: Failed to read DOCX ZIP archive {}: {e}",
                docx_path.display()
            )
        })?;

        let temp_file = File::create(&temp_path).map_err(|e| {
            format!(
                "export.io_failed: Failed to create temporary DOCX file {}: {e}",
                temp_path.display()
            )
        })?;
        let mut writer = ZipWriter::new(BufWriter::new(temp_file));
        let mut found_document_xml = false;

        for idx in 0..archive.len() {
            let mut entry = archive.by_index(idx).map_err(|e| {
                format!("export.ooxml_invalid: Failed to read DOCX ZIP entry #{idx}: {e}")
            })?;
            let entry_name = entry.name().to_string();

            if entry.is_dir() {
                writer
                    .add_directory(&entry_name, SimpleFileOptions::default())
                    .map_err(|e| {
                        format!(
                            "export.io_failed: Failed to write ZIP directory {entry_name}: {e}"
                        )
                    })?;
                continue;
            }

            if entry_name == "word/document.xml" {
                found_document_xml = true;
                let compression = match entry.compression() {
                    CompressionMethod::Stored => CompressionMethod::Stored,
                    _ => CompressionMethod::Deflated,
                };
                let mut raw_bytes = Vec::new();
                entry.read_to_end(&mut raw_bytes).map_err(|e| {
                    format!("export.ooxml_invalid: Failed reading word/document.xml: {e}")
                })?;
                let xml = String::from_utf8(raw_bytes).map_err(|e| {
                    format!("export.ooxml_invalid: word/document.xml is not valid UTF-8: {e}")
                })?;

                let updated_xml = post_process_document_xml(&xml, options)?;
                Document::parse(&updated_xml).map_err(|e| {
                    format!("export.ooxml_invalid: Post-processed word/document.xml is invalid: {e}")
                })?;

                let entry_options = SimpleFileOptions::default().compression_method(compression);
                writer
                    .start_file(&entry_name, entry_options)
                    .map_err(|e| {
                        format!("export.io_failed: Failed starting ZIP entry {entry_name}: {e}")
                    })?;
                writer.write_all(updated_xml.as_bytes()).map_err(|e| {
                    format!("export.io_failed: Failed writing ZIP entry {entry_name}: {e}")
                })?;
            } else {
                writer.raw_copy_file(entry).map_err(|e| {
                    format!(
                        "export.io_failed: Failed copying ZIP entry {entry_name} verbatim: {e}"
                    )
                })?;
            }
        }

        let buf_writer = writer.finish().map_err(|e| {
            format!("export.io_failed: Failed finalizing temporary DOCX archive: {e}")
        })?;
        let inner_file = buf_writer.into_inner().map_err(|e| {
            format!("export.io_failed: Failed flushing temporary DOCX archive: {e}")
        })?;
        let _ = inner_file.sync_all();

        found_document_xml
    };

    if !saw_document_xml {
        return Err(
            "export.ooxml_invalid: DOCX archive does not contain word/document.xml.".to_string(),
        );
    }

    match std::fs::rename(&temp_path, docx_path) {
        Ok(()) => {
            temp_guard.disarm();
            Ok(())
        }
        Err(rename_err) => {
            std::fs::copy(&temp_path, docx_path).map_err(|copy_err| {
                format!(
                    "export.io_failed: Failed replacing DOCX file {} (rename: {rename_err}; copy: {copy_err})",
                    docx_path.display()
                )
            })?;
            Ok(())
        }
    }
}

/// Applies OOXML post-processing transformations to `word/document.xml` content
/// and validates the resulting XML with `roxmltree`.
pub fn post_process_document_xml(
    doc_xml: &str,
    options: &DocxPostProcessOptions,
) -> Result<String, String> {
    Document::parse(doc_xml)
        .map_err(|e| format!("export.ooxml_invalid: Invalid word/document.xml input: {e}"))?;

    let mut current = doc_xml.to_string();

    if options.is_curve && options.has_header_photo {
        current = transform_header_photo_to_anchor(&current, options)?;
    }

    current = transform_inline_icon_vertical_alignment(&current)?;

    if options.is_curve {
        current = transform_borderless_tables(&current)?;
    }

    if current != doc_xml {
        Document::parse(&current).map_err(|e| {
            format!("export.ooxml_invalid: Post-processed word/document.xml is invalid: {e}")
        })?;
    }

    Ok(current)
}

fn is_elem(node: Node<'_, '_>, local_name: &str) -> bool {
    node.is_element() && node.tag_name().name() == local_name
}

fn attr_local<'a>(node: Node<'a, 'a>, local_name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|attr| attr.name() == local_name)
        .map(|attr| attr.value())
}

fn apply_edits(src: &str, mut edits: Vec<TextEdit>) -> Result<String, String> {
    if edits.is_empty() {
        return Ok(src.to_string());
    }

    edits.sort_by(|a, b| a.start.cmp(&b.start).then(a.end.cmp(&b.end)));

    let mut out = String::with_capacity(src.len());
    let mut cursor = 0usize;

    for edit in edits {
        if edit.start > edit.end || edit.end > src.len() {
            return Err("export.ooxml_invalid: Out-of-bounds XML edit range.".to_string());
        }
        if edit.start < cursor {
            // Skip overlapping inner edit if an enclosing edit already handled the span.
            continue;
        }
        let prefix = src.get(cursor..edit.start).ok_or_else(|| {
            "export.ooxml_invalid: Non-UTF-8 boundary while splicing XML.".to_string()
        })?;
        out.push_str(prefix);
        out.push_str(&edit.replacement);
        cursor = edit.end;
    }

    let tail = src.get(cursor..).ok_or_else(|| {
        "export.ooxml_invalid: Non-UTF-8 boundary at end of XML.".to_string()
    })?;
    out.push_str(tail);

    Ok(out)
}

fn find_opening_tag_end(tag_slice: &str) -> Option<usize> {
    let bytes = tag_slice.as_bytes();
    let mut quote: Option<u8> = None;
    for (idx, &b) in bytes.iter().enumerate() {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(idx),
            None => {}
        }
    }
    None
}

fn extract_tag_qname(element_slice: &str) -> Option<&str> {
    let after_lt = element_slice.strip_prefix('<')?;
    let end = after_lt
        .find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
        .unwrap_or(after_lt.len());
    let name = after_lt.get(..end)?;
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

fn escape_xml_attr(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

fn is_cv_name_paragraph(node: Node<'_, '_>) -> bool {
    if !is_elem(node, "p") {
        return false;
    }
    node.children()
        .find(|c| is_elem(*c, "pPr"))
        .and_then(|ppr| ppr.children().find(|c| is_elem(*c, "pStyle")))
        .and_then(|pstyle| attr_local(pstyle, "val"))
        == Some("CVName")
}

fn compute_target_emu(
    orig_cx: u64,
    orig_cy: u64,
    options: &DocxPostProcessOptions,
) -> (u64, u64, bool) {
    let width_pt = options
        .header_photo_width_pt
        .filter(|w| w.is_finite() && *w > 0.0)
        .map(|w| w.clamp(PHOTO_WIDTH_MIN_PT, PHOTO_WIDTH_MAX_PT));
    let height_pt = options
        .header_photo_height_pt
        .filter(|h| h.is_finite() && *h > 0.0)
        .map(|h| h.clamp(PHOTO_HEIGHT_MIN_PT, PHOTO_HEIGHT_MAX_PT));

    match (width_pt, height_pt) {
        (Some(w), Some(h)) => {
            let cx = (w * EMU_PER_PT).round().max(1.0) as u64;
            let cy = (h * EMU_PER_PT).round().max(1.0) as u64;
            (cx, cy, true)
        }
        (Some(w), None) => {
            let cx = (w * EMU_PER_PT).round().max(1.0) as u64;
            let cy = if orig_cx > 0 && orig_cy > 0 {
                ((cx as f64) * (orig_cy as f64) / (orig_cx as f64))
                    .round()
                    .max(1.0) as u64
            } else {
                cx
            };
            (cx, cy, true)
        }
        (None, Some(h)) => {
            let cy = (h * EMU_PER_PT).round().max(1.0) as u64;
            let cx = if orig_cx > 0 && orig_cy > 0 {
                ((cy as f64) * (orig_cx as f64) / (orig_cy as f64))
                    .round()
                    .max(1.0) as u64
            } else {
                cy
            };
            (cx, cy, true)
        }
        (None, None) => (orig_cx, orig_cy, false),
    }
}

fn rewrite_ext_element(ext_slice: &str, ext_node: Node<'_, '_>, cx: u64, cy: u64) -> Option<String> {
    let qname = extract_tag_qname(ext_slice)?;
    let open_end = find_opening_tag_end(ext_slice)?;
    let is_self_closing = ext_slice.get(..open_end)?.trim_end().ends_with('/');

    let mut attrs = String::new();
    for attr in ext_node.attributes() {
        if attr.name() == "cx" || attr.name() == "cy" {
            continue;
        }
        attrs.push(' ');
        attrs.push_str(attr.name());
        attrs.push_str("=\"");
        attrs.push_str(&escape_xml_attr(attr.value()));
        attrs.push('"');
    }

    if is_self_closing {
        Some(format!("<{qname}{attrs} cx=\"{cx}\" cy=\"{cy}\" />"))
    } else {
        let rest = ext_slice.get(open_end + 1..)?;
        Some(format!("<{qname}{attrs} cx=\"{cx}\" cy=\"{cy}\">{rest}"))
    }
}

fn update_graphic_xfrm_ext(
    doc_xml: &str,
    graphic_node: Node<'_, '_>,
    cx: u64,
    cy: u64,
) -> Result<String, String> {
    let graphic_range = graphic_node.range();
    let graphic_slice = doc_xml.get(graphic_range.clone()).ok_or_else(|| {
        "export.ooxml_invalid: Failed slicing <a:graphic> element.".to_string()
    })?;

    let mut edits = Vec::new();
    for xfrm in graphic_node.descendants().filter(|n| is_elem(*n, "xfrm")) {
        for ext in xfrm.children().filter(|n| is_elem(*n, "ext")) {
            let ext_range = ext.range();
            if ext_range.start < graphic_range.start || ext_range.end > graphic_range.end {
                continue;
            }
            let rel_start = ext_range.start - graphic_range.start;
            let rel_end = ext_range.end - graphic_range.start;
            let Some(ext_slice) = graphic_slice.get(rel_start..rel_end) else {
                continue;
            };
            if let Some(replacement) = rewrite_ext_element(ext_slice, ext, cx, cy) {
                edits.push(TextEdit {
                    start: rel_start,
                    end: rel_end,
                    replacement,
                });
            }
        }
    }

    apply_edits(graphic_slice, edits)
}

fn collect_inline_only_xmlns(inline_node: Node<'_, '_>, drawing_node: Node<'_, '_>) -> String {
    let parent_ns: Vec<(&str, &str)> = drawing_node
        .namespaces()
        .map(|ns| (ns.name().unwrap_or(""), ns.uri()))
        .collect();

    let mut extra = String::new();
    for ns in inline_node.namespaces() {
        let name = ns.name().unwrap_or("");
        let uri = ns.uri();
        if !parent_ns.iter().any(|&(pn, pu)| pn == name && pu == uri) {
            if name.is_empty() {
                extra.push_str(&format!(" xmlns=\"{}\"", escape_xml_attr(uri)));
            } else {
                extra.push_str(&format!(" xmlns:{name}=\"{}\"", escape_xml_attr(uri)));
            }
        }
    }
    extra
}

/// Transformation A: Converts the first inline header photo inside `CVName` into
/// a right-anchored `<wp:anchor>` with square text wrapping.
fn transform_header_photo_to_anchor(
    doc_xml: &str,
    options: &DocxPostProcessOptions,
) -> Result<String, String> {
    let doc = Document::parse(doc_xml)
        .map_err(|e| format!("export.ooxml_invalid: Failed parsing XML for header photo: {e}"))?;

    let Some(cv_name_p) = doc.descendants().find(|n| is_cv_name_paragraph(*n)) else {
        return Ok(doc_xml.to_string());
    };

    let target = cv_name_p.descendants().find_map(|n| {
        if !is_elem(n, "drawing") {
            return None;
        }
        let inline = n.children().find(|c| is_elem(*c, "inline"))?;
        Some((n, inline))
    });

    let Some((drawing_node, inline_node)) = target else {
        return Ok(doc_xml.to_string());
    };

    let Some(extent_node) = inline_node.children().find(|c| is_elem(*c, "extent")) else {
        return Ok(doc_xml.to_string());
    };
    let Some(graphic_node) = inline_node.children().find(|c| is_elem(*c, "graphic")) else {
        return Ok(doc_xml.to_string());
    };

    let orig_cx = attr_local(extent_node, "cx")
        .and_then(|v| v.parse::<u64>().ok())
        .ok_or_else(|| {
            "export.ooxml_invalid: Header photo <wp:extent> is missing valid cx attribute."
                .to_string()
        })?;
    let orig_cy = attr_local(extent_node, "cy")
        .and_then(|v| v.parse::<u64>().ok())
        .ok_or_else(|| {
            "export.ooxml_invalid: Header photo <wp:extent> is missing valid cy attribute."
                .to_string()
        })?;

    let (target_cx, target_cy, dims_overridden) = compute_target_emu(orig_cx, orig_cy, options);

    let doc_pr_xml = inline_node
        .children()
        .find(|c| is_elem(*c, "docPr"))
        .and_then(|n| doc_xml.get(n.range()))
        .unwrap_or(r#"<wp:docPr id="1" name="HeaderPhoto" />"#);

    let cnv_graphic_frame_pr_xml = inline_node
        .children()
        .find(|c| is_elem(*c, "cNvGraphicFramePr"))
        .and_then(|n| doc_xml.get(n.range()));

    let a_graphic_xml = if dims_overridden {
        update_graphic_xfrm_ext(doc_xml, graphic_node, target_cx, target_cy)?
    } else {
        doc_xml
            .get(graphic_node.range())
            .ok_or_else(|| {
                "export.ooxml_invalid: Failed slicing <a:graphic> element.".to_string()
            })?
            .to_string()
    };

    let extra_xmlns = collect_inline_only_xmlns(inline_node, drawing_node);
    let mut anchor_xml = String::with_capacity(a_graphic_xml.len() + 512);
    anchor_xml.push_str(&format!(
        "<wp:anchor{extra_xmlns} distT=\"0\" distB=\"91440\" distL=\"182880\" distR=\"0\" simplePos=\"0\" relativeHeight=\"251658240\" behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\">\n"
    ));
    anchor_xml.push_str("  <wp:simplePos x=\"0\" y=\"0\" />\n");
    anchor_xml.push_str("  <wp:positionH relativeFrom=\"margin\">\n");
    anchor_xml.push_str("    <wp:align>right</wp:align>\n");
    anchor_xml.push_str("  </wp:positionH>\n");
    anchor_xml.push_str("  <wp:positionV relativeFrom=\"paragraph\">\n");
    anchor_xml.push_str("    <wp:posOffset>0</wp:posOffset>\n");
    anchor_xml.push_str("  </wp:positionV>\n");
    anchor_xml.push_str(&format!(
        "  <wp:extent cx=\"{target_cx}\" cy=\"{target_cy}\" />\n"
    ));
    anchor_xml.push_str("  <wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\" />\n");
    anchor_xml.push_str("  <wp:wrapSquare wrapText=\"left\" />\n");
    anchor_xml.push_str("  ");
    anchor_xml.push_str(doc_pr_xml);
    anchor_xml.push('\n');
    if let Some(cnv) = cnv_graphic_frame_pr_xml {
        anchor_xml.push_str("  ");
        anchor_xml.push_str(cnv);
        anchor_xml.push('\n');
    }
    anchor_xml.push_str("  ");
    anchor_xml.push_str(&a_graphic_xml);
    anchor_xml.push_str("\n</wp:anchor>");

    let inline_range = inline_node.range();
    let drawing_parent_is_run = drawing_node
        .parent()
        .map(|p| is_elem(p, "r"))
        .unwrap_or(false);

    if drawing_parent_is_run {
        apply_edits(
            doc_xml,
            vec![TextEdit {
                start: inline_range.start,
                end: inline_range.end,
                replacement: anchor_xml,
            }],
        )
    } else {
        let drawing_range = drawing_node.range();
        let drawing_slice = doc_xml.get(drawing_range.clone()).ok_or_else(|| {
            "export.ooxml_invalid: Failed slicing <w:drawing> element.".to_string()
        })?;
        let rel_start = inline_range.start.saturating_sub(drawing_range.start);
        let rel_end = inline_range.end.saturating_sub(drawing_range.start);
        let updated_drawing = apply_edits(
            drawing_slice,
            vec![TextEdit {
                start: rel_start,
                end: rel_end,
                replacement: anchor_xml,
            }],
        )?;
        apply_edits(
            doc_xml,
            vec![TextEdit {
                start: drawing_range.start,
                end: drawing_range.end,
                replacement: format!("<w:r>{updated_drawing}</w:r>"),
            }],
        )
    }
}

fn drawing_has_small_inline_icon(drawing_node: Node<'_, '_>) -> bool {
    drawing_node
        .children()
        .filter(|c| is_elem(*c, "inline"))
        .any(|inline| {
            let Some(extent) = inline.children().find(|c| is_elem(*c, "extent")) else {
                return false;
            };
            let Some(cx) = attr_local(extent, "cx").and_then(|v| v.parse::<u64>().ok()) else {
                return false;
            };
            let Some(cy) = attr_local(extent, "cy").and_then(|v| v.parse::<u64>().ok()) else {
                return false;
            };
            cx <= INLINE_ICON_MAX_CX_EMU && cy <= INLINE_ICON_MAX_CY_EMU
        })
}

fn insert_child_into_container(
    doc_xml: &str,
    container_node: Node<'_, '_>,
    child_xml: &str,
    insert_before_names: &[&str],
) -> Option<TextEdit> {
    let range = container_node.range();
    let slice = doc_xml.get(range.clone())?;
    let open_end = find_opening_tag_end(slice)?;
    let open_prefix = slice.get(..open_end)?;

    if open_prefix.trim_end().ends_with('/') {
        let qname = extract_tag_qname(slice)?;
        let slash_pos = open_prefix.rfind('/')?;
        let open_attrs = slice.get(..slash_pos)?.trim_end();
        return Some(TextEdit {
            start: range.start,
            end: range.end,
            replacement: format!("{open_attrs}>{child_xml}</{qname}>"),
        });
    }

    let insert_at = container_node
        .children()
        .find(|c| {
            c.is_element()
                && insert_before_names
                    .iter()
                    .any(|name| c.tag_name().name() == *name)
        })
        .map(|c| c.range().start)
        .or_else(|| {
            let rel_close = slice.rfind("</")?;
            Some(range.start + rel_close)
        })?;

    Some(TextEdit {
        start: insert_at,
        end: insert_at,
        replacement: child_xml.to_string(),
    })
}

fn build_rpr_position_edit(doc_xml: &str, run_node: Node<'_, '_>) -> Option<TextEdit> {
    if let Some(rpr_node) = run_node.children().find(|c| is_elem(*c, "rPr")) {
        if rpr_node.children().any(|c| is_elem(c, "position")) {
            return None;
        }
        // Insert before sz/szCs/etc. to follow ECMA-376 CT_RPr sequence when possible.
        const AFTER_POSITION_IN_RPR: &[&str] = &[
            "sz",
            "szCs",
            "highlight",
            "u",
            "effect",
            "bdr",
            "shd",
            "fitText",
            "vertAlign",
            "rtl",
            "cs",
            "em",
            "lang",
            "eastAsianLayout",
            "specVanish",
            "oMath",
        ];
        return insert_child_into_container(
            doc_xml,
            rpr_node,
            INLINE_ICON_POSITION_XML,
            AFTER_POSITION_IN_RPR,
        );
    }

    let run_range = run_node.range();
    let run_slice = doc_xml.get(run_range.clone())?;
    let open_end = find_opening_tag_end(run_slice)?;
    if run_slice.get(..open_end)?.trim_end().ends_with('/') {
        return None;
    }
    let insert_at = run_range.start + open_end + 1;
    Some(TextEdit {
        start: insert_at,
        end: insert_at,
        replacement: INLINE_ICON_RPR_XML.to_string(),
    })
}

/// Transformation B: Lowers small inline icon drawings (e.g. contact/bookmark icons)
/// by `-3` half-points so they align cleanly with surrounding text x-height,
/// while leaving wide graphics such as the swish bar untouched.
fn transform_inline_icon_vertical_alignment(doc_xml: &str) -> Result<String, String> {
    let doc = Document::parse(doc_xml)
        .map_err(|e| format!("export.ooxml_invalid: Failed parsing XML for inline icons: {e}"))?;

    let mut edits = Vec::new();
    for run in doc.descendants().filter(|n| is_elem(*n, "r")) {
        let has_small_icon = run
            .descendants()
            .filter(|n| is_elem(*n, "drawing"))
            .any(drawing_has_small_inline_icon);
        if !has_small_icon {
            continue;
        }
        if let Some(edit) = build_rpr_position_edit(doc_xml, run) {
            edits.push(edit);
        }
    }

    apply_edits(doc_xml, edits)
}

fn build_tbl_borders_edit(doc_xml: &str, tbl_pr_node: Node<'_, '_>) -> Option<TextEdit> {
    if tbl_pr_node.children().any(|c| is_elem(c, "tblBorders")) {
        return None;
    }

    // Insert before elements that follow tblBorders in ECMA-376 CT_TblPrBase.
    const AFTER_BORDERS_IN_TBLPR: &[&str] = &[
        "shd",
        "tblLayout",
        "tblCellMar",
        "tblLook",
        "tblCaption",
        "tblDescription",
        "tblPrChange",
    ];
    insert_child_into_container(
        doc_xml,
        tbl_pr_node,
        BORDERLESS_TBL_BORDERS_XML,
        AFTER_BORDERS_IN_TBLPR,
    )
}

/// Transformation C: Injects explicit borderless `<w:tblBorders>` into any
/// `<w:tblPr>` element that does not already define table borders.
fn transform_borderless_tables(doc_xml: &str) -> Result<String, String> {
    let doc = Document::parse(doc_xml)
        .map_err(|e| format!("export.ooxml_invalid: Failed parsing XML for table borders: {e}"))?;

    let mut edits = Vec::new();
    for tbl_pr in doc.descendants().filter(|n| is_elem(*n, "tblPr")) {
        if let Some(edit) = build_tbl_borders_edit(doc_xml, tbl_pr) {
            edits.push(edit);
        }
    }

    apply_edits(doc_xml, edits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    struct TestTempDir {
        path: PathBuf,
    }

    impl TestTempDir {
        fn new(label: &str) -> Self {
            let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "sciencebatch-docx-ooxml-{label}-{}-{seq}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("create test temp dir");
            Self { path }
        }
    }

    impl Drop for TestTempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn synthetic_curve_document_xml() -> String {
        r#"<?xml version="1.0" encoding="utf-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
            xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"
            xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
    <w:p>
      <w:pPr>
        <w:pStyle w:val="CVName" />
      </w:pPr>
      <w:r>
        <w:t xml:space="preserve">Ada Lovelace</w:t>
      </w:r>
      <w:r>
        <w:drawing>
          <wp:inline distT="0" distB="0" distL="0" distR="0">
            <wp:extent cx="1270000" cy="1905000" />
            <wp:effectExtent l="0" t="0" r="0" b="0" />
            <wp:docPr id="1" name="Picture 1" descr="headshot.jpg" />
            <wp:cNvGraphicFramePr>
              <a:graphicFrameLocks noChangeAspect="1" />
            </wp:cNvGraphicFramePr>
            <a:graphic>
              <a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">
                <pic:pic>
                  <pic:nvPicPr>
                    <pic:cNvPr id="1" name="headshot.jpg" />
                    <pic:cNvPicPr />
                  </pic:nvPicPr>
                  <pic:blipFill>
                    <a:blip r:embed="rId4" />
                    <a:stretch><a:fillRect /></a:stretch>
                  </pic:blipFill>
                  <pic:spPr>
                    <a:xfrm>
                      <a:off x="0" y="0" />
                      <a:ext cx="1270000" cy="1905000" />
                    </a:xfrm>
                    <a:prstGeom prst="rect"><a:avLst /></a:prstGeom>
                  </pic:spPr>
                </pic:pic>
              </a:graphicData>
            </a:graphic>
          </wp:inline>
        </w:drawing>
      </w:r>
    </w:p>
    <w:p>
      <w:pPr>
        <w:pStyle w:val="CVContact" />
      </w:pPr>
      <w:r>
        <w:drawing>
          <wp:inline distT="0" distB="0" distL="0" distR="0">
            <wp:extent cx="120000" cy="120000" />
            <wp:docPr id="2" name="Picture 2" descr="envelope.svg" />
            <a:graphic>
              <a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">
                <pic:pic>
                  <pic:nvPicPr><pic:cNvPr id="2" name="envelope.svg" /><pic:cNvPicPr /></pic:nvPicPr>
                  <pic:blipFill><a:blip r:embed="rId5" /></pic:blipFill>
                  <pic:spPr>
                    <a:xfrm><a:off x="0" y="0" /><a:ext cx="120000" cy="120000" /></a:xfrm>
                  </pic:spPr>
                </pic:pic>
              </a:graphicData>
            </a:graphic>
          </wp:inline>
        </w:drawing>
      </w:r>
      <w:r>
        <w:rPr><w:sz w:val="20" /></w:rPr>
        <w:drawing>
          <wp:inline distT="0" distB="0" distL="0" distR="0">
            <wp:extent cx="110000" cy="110000" />
            <wp:docPr id="3" name="Picture 3" descr="github.svg" />
            <a:graphic>
              <a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">
                <pic:pic>
                  <pic:nvPicPr><pic:cNvPr id="3" name="github.svg" /><pic:cNvPicPr /></pic:nvPicPr>
                  <pic:blipFill><a:blip r:embed="rId6" /></pic:blipFill>
                  <pic:spPr>
                    <a:xfrm><a:off x="0" y="0" /><a:ext cx="110000" cy="110000" /></a:xfrm>
                  </pic:spPr>
                </pic:pic>
              </a:graphicData>
            </a:graphic>
          </wp:inline>
        </w:drawing>
      </w:r>
      <w:r>
        <w:t xml:space="preserve"> ada@analytical-engine.org</w:t>
      </w:r>
    </w:p>
    <w:p>
      <w:pPr>
        <w:pStyle w:val="CVSwishBar" />
      </w:pPr>
      <w:r>
        <w:drawing>
          <wp:inline distT="0" distB="0" distL="0" distR="0">
            <wp:extent cx="6000000" cy="32000" />
            <wp:docPr id="4" name="Picture 4" descr="swish.png" />
            <a:graphic>
              <a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">
                <pic:pic>
                  <pic:nvPicPr><pic:cNvPr id="4" name="swish.png" /><pic:cNvPicPr /></pic:nvPicPr>
                  <pic:blipFill><a:blip r:embed="rId7" /></pic:blipFill>
                  <pic:spPr>
                    <a:xfrm><a:off x="0" y="0" /><a:ext cx="6000000" cy="32000" /></a:xfrm>
                  </pic:spPr>
                </pic:pic>
              </a:graphicData>
            </a:graphic>
          </wp:inline>
        </w:drawing>
      </w:r>
    </w:p>
    <w:p>
      <w:pPr>
        <w:pStyle w:val="CVEntry" />
      </w:pPr>
      <w:r><w:t>2020–2026</w:t></w:r>
      <w:r><w:tab /></w:r>
      <w:r><w:t>Principal Mathematician</w:t></w:r>
    </w:p>
    <w:tbl>
      <w:tblPr>
        <w:tblStyle w:val="Table" />
        <w:tblW w:w="5000" w:type="pct" />
        <w:tblLook w:val="04A0" />
      </w:tblPr>
      <w:tr><w:tc><w:p><w:r><w:t>Cell</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
  </w:body>
</w:document>"#
            .to_string()
    }

    fn create_synthetic_docx(path: &Path, doc_xml: &str) {
        let file = File::create(path).expect("create synthetic docx");
        let mut writer = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        writer
            .start_file("[Content_Types].xml", opts)
            .expect("start content types");
        writer
            .write_all(br#"<?xml version="1.0" encoding="utf-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#)
            .expect("write content types");

        writer
            .start_file("word/styles.xml", opts)
            .expect("start styles");
        writer
            .write_all(br#"<?xml version="1.0" encoding="utf-8"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#)
            .expect("write styles");

        writer
            .start_file("word/media/image1.png", opts)
            .expect("start media");
        writer
            .write_all(b"\x89PNG\r\n\x1a\nFAKEPNGDATA")
            .expect("write media");

        writer
            .start_file("word/document.xml", opts)
            .expect("start document.xml");
        writer
            .write_all(doc_xml.as_bytes())
            .expect("write document.xml");

        writer.finish().expect("finish synthetic docx");
    }

    #[test]
    fn post_process_document_xml_transforms_header_photo_icons_and_tables() {
        let input = synthetic_curve_document_xml();
        let options = DocxPostProcessOptions {
            is_curve: true,
            has_header_photo: true,
            header_photo_width_pt: Some(80.0),
            header_photo_height_pt: None,
        };

        let output = post_process_document_xml(&input, &options).expect("post-process XML");
        let parsed = Document::parse(&output).expect("output XML must be valid");

        // Header photo: converted to wp:anchor with right alignment, square wrap, and scaled EMU dimensions.
        let expected_cx = (80.0_f64 * 12_700.0).round() as u64; // 1_016_000
        let expected_cy = ((expected_cx as f64) * 1_905_000.0 / 1_270_000.0).round() as u64; // 1_524_000

        let cv_name_p = parsed
            .descendants()
            .find(|n| is_cv_name_paragraph(*n))
            .expect("CVName paragraph exists");
        assert!(
            cv_name_p.descendants().any(|n| is_elem(n, "anchor")),
            "CVName drawing must use wp:anchor"
        );
        assert!(
            !cv_name_p.descendants().any(|n| is_elem(n, "inline")),
            "CVName drawing must no longer contain wp:inline"
        );
        let name_text: String = cv_name_p
            .descendants()
            .filter(|n| is_elem(*n, "t"))
            .filter_map(|n| n.text())
            .collect();
        assert_eq!(name_text, "Ada Lovelace");

        assert!(output.contains("<wp:align>right</wp:align>"));
        assert!(output.contains(r#"<wp:wrapSquare wrapText="left" />"#));
        assert!(output.contains(&format!(
            r#"<wp:extent cx="{expected_cx}" cy="{expected_cy}" />"#
        )));
        assert!(output.contains(&format!(
            r#"<a:ext cx="{expected_cx}" cy="{expected_cy}" />"#
        )));

        // Contact icons get <w:position w:val="-3"/>, while swish bar does not.
        let contact_p = parsed
            .descendants()
            .find(|n| {
                is_elem(*n, "p")
                    && n.children()
                        .find(|c| is_elem(*c, "pPr"))
                        .and_then(|ppr| ppr.children().find(|c| is_elem(*c, "pStyle")))
                        .and_then(|ps| attr_local(ps, "val"))
                        == Some("CVContact")
            })
            .expect("CVContact paragraph exists");
        let contact_positions: Vec<_> = contact_p
            .descendants()
            .filter(|n| is_elem(*n, "position"))
            .collect();
        assert_eq!(contact_positions.len(), 2);
        for pos in contact_positions {
            assert_eq!(attr_local(pos, "val"), Some("-3"));
        }
        assert!(output.contains(r#"<w:position w:val="-3"/>"#));

        let swish_p = parsed
            .descendants()
            .find(|n| {
                is_elem(*n, "p")
                    && n.children()
                        .find(|c| is_elem(*c, "pPr"))
                        .and_then(|ppr| ppr.children().find(|c| is_elem(*c, "pStyle")))
                        .and_then(|ps| attr_local(ps, "val"))
                        == Some("CVSwishBar")
            })
            .expect("CVSwishBar paragraph exists");
        assert!(
            !swish_p.descendants().any(|n| is_elem(n, "position")),
            "Swish bar must NOT get <w:position w:val=\"-3\"/>"
        );

        // CVEntry tabs preserved.
        let entry_p = parsed
            .descendants()
            .find(|n| {
                is_elem(*n, "p")
                    && n.children()
                        .find(|c| is_elem(*c, "pPr"))
                        .and_then(|ppr| ppr.children().find(|c| is_elem(*c, "pStyle")))
                        .and_then(|ps| attr_local(ps, "val"))
                        == Some("CVEntry")
            })
            .expect("CVEntry paragraph exists");
        assert!(entry_p.descendants().any(|n| is_elem(n, "tab")));

        // Borderless fallback injected on w:tblPr.
        let tbl_pr = parsed
            .descendants()
            .find(|n| is_elem(*n, "tblPr"))
            .expect("w:tblPr exists");
        let tbl_borders = tbl_pr
            .children()
            .find(|c| is_elem(*c, "tblBorders"))
            .expect("w:tblBorders injected");
        assert_eq!(
            tbl_borders
                .children()
                .filter(|c| c.is_element() && attr_local(*c, "val") == Some("none"))
                .count(),
            6
        );
    }

    #[test]
    fn post_process_document_xml_clamps_width_and_uses_explicit_height() {
        let input = synthetic_curve_document_xml();
        let options = DocxPostProcessOptions {
            is_curve: true,
            has_header_photo: true,
            header_photo_width_pt: Some(500.0),
            header_photo_height_pt: Some(110.0),
        };

        let output = post_process_document_xml(&input, &options).expect("post-process XML");
        let expected_cx = (220.0_f64 * 12_700.0).round() as u64;
        let expected_cy = (110.0_f64 * 12_700.0).round() as u64;

        assert!(output.contains(&format!(
            r#"<wp:extent cx="{expected_cx}" cy="{expected_cy}" />"#
        )));
        assert!(output.contains(&format!(
            r#"<a:ext cx="{expected_cx}" cy="{expected_cy}" />"#
        )));
    }

    #[test]
    fn post_process_document_xml_noop_when_not_curve_and_no_inline_icons() {
        let input = r#"<?xml version="1.0" encoding="utf-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <w:body>
    <w:p>
      <w:r>
        <w:drawing>
          <wp:inline>
            <wp:extent cx="3000000" cy="2000000" />
            <wp:docPr id="1" name="Figure 1" />
            <a:graphic />
          </wp:inline>
        </w:drawing>
      </w:r>
    </w:p>
    <w:tbl>
      <w:tblPr>
        <w:tblStyle w:val="Table" />
        <w:tblW w:w="5000" w:type="pct" />
      </w:tblPr>
      <w:tr><w:tc><w:p><w:r><w:t>Cell</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
  </w:body>
</w:document>"#;
        let options = DocxPostProcessOptions {
            is_curve: false,
            has_header_photo: true,
            header_photo_width_pt: Some(80.0),
            header_photo_height_pt: None,
        };

        let output =
            post_process_document_xml(input, &options).expect("noop for non-curve without icons");
        assert_eq!(output, input);
    }

    #[test]
    fn post_process_document_xml_aligns_inline_icons_for_non_curve_without_touching_tables() {
        let input = r#"<?xml version="1.0" encoding="utf-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <w:body>
    <w:p>
      <w:r>
        <w:drawing>
          <wp:inline>
            <wp:extent cx="120000" cy="120000" />
            <wp:docPr id="1" name="Icon 1" />
            <a:graphic />
          </wp:inline>
        </w:drawing>
      </w:r>
      <w:r>
        <w:t xml:space="preserve"> ORCID</w:t>
      </w:r>
    </w:p>
    <w:p>
      <w:r>
        <w:drawing>
          <wp:inline>
            <wp:extent cx="3000000" cy="2000000" />
            <wp:docPr id="2" name="Figure 1" />
            <a:graphic />
          </wp:inline>
        </w:drawing>
      </w:r>
    </w:p>
    <w:tbl>
      <w:tblPr>
        <w:tblStyle w:val="Table" />
        <w:tblW w:w="5000" w:type="pct" />
      </w:tblPr>
      <w:tr><w:tc><w:p><w:r><w:t>Cell</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
  </w:body>
</w:document>"#;
        let options = DocxPostProcessOptions {
            is_curve: false,
            has_header_photo: false,
            header_photo_width_pt: None,
            header_photo_height_pt: None,
        };

        let output =
            post_process_document_xml(input, &options).expect("align inline icon for non-curve");
        let parsed = Document::parse(&output).expect("output XML must be valid");

        let positions: Vec<_> = parsed
            .descendants()
            .filter(|n| is_elem(*n, "position"))
            .filter_map(|n| attr_local(n, "val"))
            .collect();
        assert_eq!(positions, vec!["-3"]);
        assert!(output.contains(r#"<w:position w:val="-3"/>"#));

        assert!(
            !parsed.descendants().any(|n| is_elem(n, "tblBorders")),
            "non-curve table must keep its existing borders untouched"
        );
        assert!(
            !parsed.descendants().any(|n| is_elem(n, "anchor")),
            "non-curve figures must remain wp:inline"
        );
    }

    #[test]
    fn post_process_docx_round_trips_zip_and_preserves_other_entries() {
        let temp_dir = TestTempDir::new("roundtrip");
        let docx_path = temp_dir.path.join("cv.docx");
        let input_xml = synthetic_curve_document_xml();
        create_synthetic_docx(&docx_path, &input_xml);

        let options = DocxPostProcessOptions {
            is_curve: true,
            has_header_photo: true,
            header_photo_width_pt: Some(90.0),
            header_photo_height_pt: None,
        };

        post_process_docx(&docx_path, &options).expect("post_process_docx succeeds");

        let bytes = std::fs::read(&docx_path).expect("read updated docx");
        let mut archive = ZipArchive::new(Cursor::new(bytes)).expect("valid docx zip");
        assert_eq!(archive.len(), 4);

        {
            let mut media = archive
                .by_name("word/media/image1.png")
                .expect("media entry preserved");
            let mut media_bytes = Vec::new();
            media.read_to_end(&mut media_bytes).expect("read media");
            assert_eq!(media_bytes, b"\x89PNG\r\n\x1a\nFAKEPNGDATA");
        }
        {
            let mut styles = archive
                .by_name("word/styles.xml")
                .expect("styles entry preserved");
            let mut styles_str = String::new();
            styles.read_to_string(&mut styles_str).expect("read styles");
            assert!(styles_str.contains("<w:styles"));
        }
        {
            let mut doc_entry = archive
                .by_name("word/document.xml")
                .expect("document.xml entry exists");
            let mut updated_xml = String::new();
            doc_entry
                .read_to_string(&mut updated_xml)
                .expect("read document.xml");
            Document::parse(&updated_xml).expect("updated document.xml is valid XML");
            assert!(updated_xml.contains("<wp:anchor"));
            assert!(updated_xml.contains(r#"<w:position w:val="-3"/>"#));
            assert!(updated_xml.contains("<w:tblBorders>"));
        }
    }

    #[test]
    fn post_process_docx_rejects_invalid_xml() {
        let err = post_process_document_xml("<w:document><w:body></w:document>", &DocxPostProcessOptions::default())
            .expect_err("invalid XML must fail");
        assert!(err.starts_with("export.ooxml_invalid:"), "err={err}");
    }

    #[test]
    fn post_process_document_xml_handles_self_closing_and_existing_tags() {
        let input = r#"<?xml version="1.0" encoding="utf-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <w:body>
    <w:p>
      <w:pPr><w:pStyle w:val="CVName"/></w:pPr>
      <w:r><w:t>Grace Hopper</w:t></w:r>
      <w:r>
        <w:drawing>
          <wp:inline>
            <wp:extent cx="1270000" cy="1270000"/>
            <wp:docPr id="1" name="Photo"/>
            <a:graphic><a:graphicData><a:xfrm><a:ext cx="1270000" cy="1270000"/></a:xfrm></a:graphicData></a:graphic>
          </wp:inline>
        </w:drawing>
      </w:r>
    </w:p>
    <w:p>
      <w:r>
        <w:rPr/>
        <w:drawing><wp:inline><wp:extent cx="100000" cy="100000"/><wp:docPr id="2" name="I1"/><a:graphic/></wp:inline></w:drawing>
      </w:r>
      <w:r>
        <w:rPr><w:position w:val="-2"/></w:rPr>
        <w:drawing><wp:inline><wp:extent cx="100000" cy="100000"/><wp:docPr id="3" name="I2"/><a:graphic/></wp:inline></w:drawing>
      </w:r>
    </w:p>
    <w:tbl><w:tblPr/><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>
    <w:tbl><w:tblPr><w:tblBorders><w:top w:val="single"/></w:tblBorders></w:tblPr><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>
  </w:body>
</w:document>"#;

        let options = DocxPostProcessOptions {
            is_curve: true,
            has_header_photo: true,
            header_photo_width_pt: Some(10.0), // clamps to 36.0 pt
            header_photo_height_pt: None,
        };

        let output = post_process_document_xml(input, &options).expect("post-process XML");
        let parsed = Document::parse(&output).expect("valid XML");

        let min_emu = (36.0_f64 * 12_700.0).round() as u64;
        assert!(output.contains(&format!(r#"<wp:extent cx="{min_emu}" cy="{min_emu}" />"#)));
        assert!(output.contains(&format!(r#"<a:ext cx="{min_emu}" cy="{min_emu}" />"#)));

        let positions: Vec<_> = parsed
            .descendants()
            .filter(|n| is_elem(*n, "position"))
            .filter_map(|n| attr_local(n, "val"))
            .collect();
        assert_eq!(positions, vec!["-3", "-2"]);

        let tbl_borders_count = parsed
            .descendants()
            .filter(|n| is_elem(*n, "tblBorders"))
            .count();
        assert_eq!(tbl_borders_count, 2);
        assert!(output.contains(r#"<w:top w:val="single"/>"#));
    }

    #[test]
    fn post_process_docx_errors_when_document_xml_missing() {
        let temp_dir = TestTempDir::new("missing-doc");
        let docx_path = temp_dir.path.join("broken.docx");
        {
            let file = File::create(&docx_path).expect("create zip");
            let mut writer = ZipWriter::new(file);
            writer
                .start_file("word/styles.xml", SimpleFileOptions::default())
                .expect("start styles");
            writer.write_all(b"<w:styles/>").expect("write styles");
            writer.finish().expect("finish zip");
        }

        let err = post_process_docx(&docx_path, &DocxPostProcessOptions::default())
            .expect_err("missing word/document.xml must fail");
        assert!(err.starts_with("export.ooxml_invalid:"), "err={err}");
    }
}
