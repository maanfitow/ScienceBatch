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

const BOOKTABS_TBL_BORDERS_XML: &str = concat!(
    "<w:tblBorders>",
    r#"<w:top w:val="single" w:sz="8" w:space="0" w:color="374151" />"#,
    r#"<w:left w:val="none" w:sz="0" w:space="0" w:color="auto" />"#,
    r#"<w:bottom w:val="single" w:sz="8" w:space="0" w:color="374151" />"#,
    r#"<w:right w:val="none" w:sz="0" w:space="0" w:color="auto" />"#,
    r#"<w:insideH w:val="none" w:sz="0" w:space="0" w:color="auto" />"#,
    r#"<w:insideV w:val="none" w:sz="0" w:space="0" w:color="auto" />"#,
    "</w:tblBorders>",
);

const BOOKTABS_TBL_CELL_MAR_XML: &str = concat!(
    "<w:tblCellMar>",
    r#"<w:top w:w="50" w:type="dxa" />"#,
    r#"<w:left w:w="80" w:type="dxa" />"#,
    r#"<w:bottom w:w="50" w:type="dxa" />"#,
    r#"<w:right w:w="80" w:type="dxa" />"#,
    "</w:tblCellMar>",
);

const BOOKTABS_HEADER_TC_BORDERS_XML: &str =
    r#"<w:tcBorders><w:bottom w:val="single" w:sz="6" w:space="0" w:color="374151" /></w:tcBorders>"#;

const TABLE_CELL_SPACING_XML: &str =
    r#"<w:spacing w:before="20" w:after="20" w:line="228" w:lineRule="auto" />"#;

const TABLE_CELL_FONT_SIZE_XML: &str = r#"<w:sz w:val="19" /><w:szCs w:val="19" />"#;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Default)]
pub struct DocxPostProcessOptions {
    pub is_curve: bool,
    pub has_header_photo: bool,
    pub header_photo_width_pt: Option<f64>,
    pub header_photo_height_pt: Option<f64>,
    pub center_figures: bool,
    pub polish_academic_tables: bool,
    pub apply_booktabs_borders: bool,
    pub content_width_twips: Option<u32>,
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

    if options.center_figures {
        current = transform_centered_figures(&current)?;
    }

    if options.polish_academic_tables {
        current = transform_academic_tables(&current, options)?;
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

fn insert_after_opening_tag(
    doc_xml: &str,
    node: Node<'_, '_>,
    child_xml: &str,
    expand_self_closing: bool,
) -> Option<TextEdit> {
    let range = node.range();
    let slice = doc_xml.get(range.clone())?;
    let open_end = find_opening_tag_end(slice)?;
    let open_prefix = slice.get(..open_end)?;

    if open_prefix.trim_end().ends_with('/') {
        if !expand_self_closing {
            return None;
        }
        let qname = extract_tag_qname(slice)?;
        let slash_pos = open_prefix.rfind('/')?;
        let open_attrs = slice.get(..slash_pos)?.trim_end();
        return Some(TextEdit {
            start: range.start,
            end: range.end,
            replacement: format!("{open_attrs}>{child_xml}</{qname}>"),
        });
    }

    let insert_at = range.start + open_end + 1;
    Some(TextEdit {
        start: insert_at,
        end: insert_at,
        replacement: child_xml.to_string(),
    })
}

fn is_self_closing_element(doc_xml: &str, node: Node<'_, '_>) -> bool {
    let Some(slice) = doc_xml.get(node.range()) else {
        return false;
    };
    let Some(open_end) = find_opening_tag_end(slice) else {
        return false;
    };
    slice
        .get(..open_end)
        .map(|prefix| prefix.trim_end().ends_with('/'))
        .unwrap_or(false)
}

/// Transformation D: Ensures figure, caption, and Typst aligned paragraphs
/// outside tables have explicit alignment in `w:pPr`.
fn transform_centered_figures(doc_xml: &str) -> Result<String, String> {
    const AFTER_JC_IN_PPR: &[&str] = &[
        "textDirection",
        "textAlignment",
        "textboxTightWrap",
        "outlineLvl",
        "divId",
        "cnfStyle",
        "rPr",
        "sectPr",
        "pPrChange",
    ];

    let doc = Document::parse(doc_xml)
        .map_err(|e| format!("export.ooxml_invalid: Failed parsing XML for centered figures: {e}"))?;

    let mut edits = Vec::new();
    for p_node in doc.descendants().filter(|n| is_elem(*n, "p")) {
        if p_node
            .ancestors()
            .skip(1)
            .any(|a| is_elem(a, "tc") || is_elem(a, "p"))
        {
            continue;
        }
        let Some(ppr_node) = p_node.children().find(|c| is_elem(*c, "pPr")) else {
            continue;
        };
        let style_val = ppr_node
            .children()
            .find(|c| is_elem(*c, "pStyle"))
            .and_then(|ps| attr_local(ps, "val"));
        let target_jc = match style_val {
            Some(
                "CaptionedFigure"
                | "Figure"
                | "ImageCaption"
                | "TableCaption"
                | "Title"
                | "Subtitle"
                | "Author"
                | "CenteredBlock",
            ) => "center",
            Some("RightAlignedBlock") => "right",
            _ => continue,
        };

        let jc_nodes: Vec<_> = ppr_node.children().filter(|c| is_elem(*c, "jc")).collect();
        if let Some(first_jc) = jc_nodes.first() {
            if attr_local(*first_jc, "val") != Some(target_jc) {
                let range = first_jc.range();
                edits.push(TextEdit {
                    start: range.start,
                    end: range.end,
                    replacement: format!(r#"<w:jc w:val="{target_jc}" />"#),
                });
            }
            for extra_jc in jc_nodes.iter().skip(1) {
                let range = extra_jc.range();
                edits.push(TextEdit {
                    start: range.start,
                    end: range.end,
                    replacement: String::new(),
                });
            }
        } else if let Some(edit) = insert_child_into_container(
            doc_xml,
            ppr_node,
            &format!(r#"<w:jc w:val="{target_jc}" />"#),
            AFTER_JC_IN_PPR,
        ) {
            edits.push(edit);
        }
    }

    apply_edits(doc_xml, edits)
}

fn compute_academic_column_widths(
    tbl_node: Node<'_, '_>,
    cols: usize,
    content_width_twips: u32,
) -> Vec<u32> {
    let mut max_lens = vec![0usize; cols];

    for tr in tbl_node.children().filter(|c| is_elem(*c, "tr")) {
        let has_grid_span = tr.children().filter(|c| is_elem(*c, "tc")).any(|tc| {
            tc.children()
                .find(|c| is_elem(*c, "tcPr"))
                .and_then(|tc_pr| tc_pr.children().find(|c| is_elem(*c, "gridSpan")))
                .and_then(|gs| attr_local(gs, "val"))
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(1)
                > 1
        });
        if has_grid_span {
            continue;
        }

        for (col_idx, tc) in tr
            .children()
            .filter(|c| is_elem(*c, "tc"))
            .enumerate()
        {
            if col_idx >= cols {
                break;
            }
            let cell_len = tc
                .children()
                .filter(|c| is_elem(*c, "p"))
                .map(|p| {
                    p.descendants()
                        .filter(|d| is_elem(*d, "t"))
                        .filter_map(|d| d.text())
                        .collect::<String>()
                        .trim()
                        .chars()
                        .count()
                })
                .max()
                .unwrap_or(0);
            max_lens[col_idx] = max_lens[col_idx].max(cell_len);
        }
    }

    let weights: Vec<u32> = max_lens.iter().map(|&len| (len as u32).clamp(8, 42)).collect();
    let total_weight: u64 = weights.iter().map(|&w| w as u64).sum();

    let mut widths = vec![0u32; cols];
    if total_weight == 0 || cols == 0 {
        return widths;
    }

    let mut allocated = 0u32;
    for i in 0..cols.saturating_sub(1) {
        let w = ((content_width_twips as u64 * weights[i] as u64) / total_weight) as u32;
        widths[i] = w;
        allocated = allocated.saturating_add(w);
    }
    widths[cols - 1] = content_width_twips.saturating_sub(allocated);

    let enforce_floor = (cols as u32).saturating_mul(900) <= content_width_twips;
    if enforce_floor {
        let mut deficit = 0u32;
        for w in &mut widths {
            if *w < 900 {
                deficit = deficit.saturating_add(900 - *w);
                *w = 900;
            }
        }
        while deficit > 0 {
            let Some((max_idx, &max_w)) = widths.iter().enumerate().max_by_key(|&(_, w)| *w) else {
                break;
            };
            if max_w <= 900 {
                break;
            }
            let take = deficit.min(max_w - 900);
            widths[max_idx] -= take;
            deficit -= take;
        }
    }

    widths
}

fn transform_academic_tables_pass1(
    doc_xml: &str,
    options: &DocxPostProcessOptions,
) -> Result<String, String> {
    const AFTER_TBLW_IN_TBLPR: &[&str] = &[
        "jc",
        "tblCellSpacing",
        "tblInd",
        "tblBorders",
        "shd",
        "tblLayout",
        "tblCellMar",
        "tblLook",
        "tblCaption",
        "tblDescription",
        "tblPrChange",
    ];
    const AFTER_JC_IN_TBLPR: &[&str] = &[
        "tblCellSpacing",
        "tblInd",
        "tblBorders",
        "shd",
        "tblLayout",
        "tblCellMar",
        "tblLook",
        "tblCaption",
        "tblDescription",
        "tblPrChange",
    ];
    const AFTER_BORDERS_IN_TBLPR: &[&str] = &[
        "shd",
        "tblLayout",
        "tblCellMar",
        "tblLook",
        "tblCaption",
        "tblDescription",
        "tblPrChange",
    ];
    const AFTER_TBLLAYOUT_IN_TBLPR: &[&str] = &[
        "tblCellMar",
        "tblLook",
        "tblCaption",
        "tblDescription",
        "tblPrChange",
    ];
    const AFTER_TBLCELLMAR_IN_TBLPR: &[&str] = &["tblLook", "tblCaption", "tblDescription", "tblPrChange"];

    let doc = Document::parse(doc_xml)
        .map_err(|e| format!("export.ooxml_invalid: Failed parsing XML for academic tables pass 1: {e}"))?;

    let content_width_twips = options.content_width_twips.unwrap_or(9072).clamp(4320, 14400);
    let mut edits = Vec::new();

    for tbl in doc
        .descendants()
        .filter(|n| is_elem(*n, "tbl") && !n.ancestors().skip(1).any(|a| is_elem(a, "tc")))
    {
        if let Some(tbl_pr) = tbl.children().find(|c| is_elem(*c, "tblPr")) {
            if is_self_closing_element(doc_xml, tbl_pr) {
                let mut combined = String::from(r#"<w:tblW w:w="5000" w:type="pct" /><w:jc w:val="center" />"#);
                if options.apply_booktabs_borders {
                    combined.push_str(BOOKTABS_TBL_BORDERS_XML);
                }
                combined.push_str(r#"<w:tblLayout w:type="autofit" />"#);
                combined.push_str(BOOKTABS_TBL_CELL_MAR_XML);
                if let Some(edit) = insert_child_into_container(doc_xml, tbl_pr, &combined, &[]) {
                    edits.push(edit);
                }
            } else {
                if let Some(tbl_w) = tbl_pr.children().find(|c| is_elem(*c, "tblW")) {
                    if attr_local(tbl_w, "w") != Some("5000")
                        || attr_local(tbl_w, "type") != Some("pct")
                    {
                        let r = tbl_w.range();
                        edits.push(TextEdit {
                            start: r.start,
                            end: r.end,
                            replacement: r#"<w:tblW w:w="5000" w:type="pct" />"#.to_string(),
                        });
                    }
                } else if let Some(edit) = insert_child_into_container(
                    doc_xml,
                    tbl_pr,
                    r#"<w:tblW w:w="5000" w:type="pct" />"#,
                    AFTER_TBLW_IN_TBLPR,
                ) {
                    edits.push(edit);
                }

                if !tbl_pr.children().any(|c| is_elem(c, "jc")) {
                    if let Some(edit) = insert_child_into_container(
                        doc_xml,
                        tbl_pr,
                        r#"<w:jc w:val="center" />"#,
                        AFTER_JC_IN_TBLPR,
                    ) {
                        edits.push(edit);
                    }
                }

                if options.apply_booktabs_borders
                    && !tbl_pr.children().any(|c| is_elem(c, "tblBorders"))
                {
                    if let Some(edit) = insert_child_into_container(
                        doc_xml,
                        tbl_pr,
                        BOOKTABS_TBL_BORDERS_XML,
                        AFTER_BORDERS_IN_TBLPR,
                    ) {
                        edits.push(edit);
                    }
                }

                if !tbl_pr.children().any(|c| is_elem(c, "tblLayout")) {
                    if let Some(edit) = insert_child_into_container(
                        doc_xml,
                        tbl_pr,
                        r#"<w:tblLayout w:type="autofit" />"#,
                        AFTER_TBLLAYOUT_IN_TBLPR,
                    ) {
                        edits.push(edit);
                    }
                }

                if !tbl_pr.children().any(|c| is_elem(c, "tblCellMar")) {
                    if let Some(edit) = insert_child_into_container(
                        doc_xml,
                        tbl_pr,
                        BOOKTABS_TBL_CELL_MAR_XML,
                        AFTER_TBLCELLMAR_IN_TBLPR,
                    ) {
                        edits.push(edit);
                    }
                }
            }
        } else {
            let mut combined = String::from(r#"<w:tblPr><w:tblW w:w="5000" w:type="pct" /><w:jc w:val="center" />"#);
            if options.apply_booktabs_borders {
                combined.push_str(BOOKTABS_TBL_BORDERS_XML);
            }
            combined.push_str(r#"<w:tblLayout w:type="autofit" />"#);
            combined.push_str(BOOKTABS_TBL_CELL_MAR_XML);
            combined.push_str("</w:tblPr>");
            if let Some(edit) = insert_after_opening_tag(doc_xml, tbl, &combined, false) {
                edits.push(edit);
            }
        }

        if let Some(tbl_grid) = tbl.children().find(|c| is_elem(*c, "tblGrid")) {
            let existing_cols = tbl_grid.children().filter(|c| is_elem(*c, "gridCol")).count();
            let cols = if existing_cols > 0 {
                existing_cols
            } else {
                tbl.children()
                    .filter(|c| is_elem(*c, "tr"))
                    .map(|tr| tr.children().filter(|c| is_elem(*c, "tc")).count())
                    .max()
                    .unwrap_or(0)
            };

            if cols > 0 {
                let col_widths = compute_academic_column_widths(tbl, cols, content_width_twips);
                let mut grid_xml = String::from("<w:tblGrid>");
                for w in col_widths {
                    grid_xml.push_str(&format!(r#"<w:gridCol w:w="{w}" />"#));
                }
                grid_xml.push_str("</w:tblGrid>");
                let r = tbl_grid.range();
                edits.push(TextEdit {
                    start: r.start,
                    end: r.end,
                    replacement: grid_xml,
                });
            }
        }
    }

    apply_edits(doc_xml, edits)
}

fn transform_academic_tables_pass2(
    doc_xml: &str,
    options: &DocxPostProcessOptions,
) -> Result<String, String> {
    const AFTER_CANTSPLIT_IN_TRPR: &[&str] = &[
        "trHeight",
        "tblHeader",
        "tblCellSpacing",
        "jc",
        "hidden",
        "ins",
        "del",
        "trPrChange",
    ];
    const AFTER_TCBORDERS_IN_TCPR: &[&str] = &[
        "shd",
        "noWrap",
        "tcMar",
        "textDirection",
        "tcFitText",
        "vAlign",
        "hideMark",
        "headers",
        "tcPrChange",
    ];
    const AFTER_VALIGN_IN_TCPR: &[&str] = &["hideMark", "headers", "tcPrChange"];

    let doc = Document::parse(doc_xml)
        .map_err(|e| format!("export.ooxml_invalid: Failed parsing XML for academic tables pass 2: {e}"))?;

    let mut edits = Vec::new();

    for tbl in doc
        .descendants()
        .filter(|n| is_elem(*n, "tbl") && !n.ancestors().skip(1).any(|a| is_elem(a, "tc")))
    {
        let has_first_row_look = tbl
            .children()
            .find(|c| is_elem(*c, "tblPr"))
            .and_then(|p| p.children().find(|c| is_elem(*c, "tblLook")))
            .and_then(|l| attr_local(l, "firstRow"))
            == Some("1");

        for (row_idx, tr) in tbl.children().filter(|c| is_elem(*c, "tr")).enumerate() {
            let tr_pr_opt = tr.children().find(|c| is_elem(*c, "trPr"));
            if let Some(tr_pr) = tr_pr_opt {
                if !tr_pr.children().any(|c| is_elem(c, "cantSplit")) {
                    if let Some(edit) = insert_child_into_container(
                        doc_xml,
                        tr_pr,
                        "<w:cantSplit />",
                        AFTER_CANTSPLIT_IN_TRPR,
                    ) {
                        edits.push(edit);
                    }
                }
            } else if let Some(edit) =
                insert_after_opening_tag(doc_xml, tr, "<w:trPr><w:cantSplit /></w:trPr>", false)
            {
                edits.push(edit);
            }

            let has_tbl_header = tr_pr_opt
                .map(|p| p.children().any(|c| is_elem(c, "tblHeader")))
                .unwrap_or(false);
            let is_header_row = has_tbl_header || (has_first_row_look && row_idx == 0);

            for tc in tr.children().filter(|c| is_elem(*c, "tc")) {
                let tc_pr_opt = tc.children().find(|c| is_elem(*c, "tcPr"));
                let needs_header_border = options.apply_booktabs_borders
                    && is_header_row
                    && tc_pr_opt
                        .map(|p| !p.children().any(|c| is_elem(c, "tcBorders")))
                        .unwrap_or(true);
                let needs_valign = tc_pr_opt
                    .map(|p| !p.children().any(|c| is_elem(c, "vAlign")))
                    .unwrap_or(true);

                if !needs_header_border && !needs_valign {
                    continue;
                }

                let mut combined = String::new();
                if needs_header_border {
                    combined.push_str(BOOKTABS_HEADER_TC_BORDERS_XML);
                }
                if needs_valign {
                    combined.push_str(r#"<w:vAlign w:val="center" />"#);
                }

                if let Some(tc_pr) = tc_pr_opt {
                    if is_self_closing_element(doc_xml, tc_pr) {
                        if let Some(edit) = insert_child_into_container(doc_xml, tc_pr, &combined, &[])
                        {
                            edits.push(edit);
                        }
                    } else {
                        if needs_header_border {
                            if let Some(edit) = insert_child_into_container(
                                doc_xml,
                                tc_pr,
                                BOOKTABS_HEADER_TC_BORDERS_XML,
                                AFTER_TCBORDERS_IN_TCPR,
                            ) {
                                edits.push(edit);
                            }
                        }
                        if needs_valign {
                            if let Some(edit) = insert_child_into_container(
                                doc_xml,
                                tc_pr,
                                r#"<w:vAlign w:val="center" />"#,
                                AFTER_VALIGN_IN_TCPR,
                            ) {
                                edits.push(edit);
                            }
                        }
                    }
                } else if let Some(edit) = insert_after_opening_tag(
                    doc_xml,
                    tc,
                    &format!("<w:tcPr>{combined}</w:tcPr>"),
                    false,
                ) {
                    edits.push(edit);
                }
            }
        }
    }

    apply_edits(doc_xml, edits)
}

fn transform_academic_tables_pass3a(doc_xml: &str) -> Result<String, String> {
    const AFTER_SPACING_IN_PPR: &[&str] = &[
        "ind",
        "contextualSpacing",
        "mirrorIndents",
        "suppressOverlap",
        "jc",
        "textDirection",
        "textAlignment",
        "textboxTightWrap",
        "outlineLvl",
        "divId",
        "cnfStyle",
        "rPr",
        "sectPr",
        "pPrChange",
    ];

    let doc = Document::parse(doc_xml)
        .map_err(|e| format!("export.ooxml_invalid: Failed parsing XML for academic tables pass 3a: {e}"))?;

    let mut edits = Vec::new();
    for p_node in doc.descendants().filter(|n| is_elem(*n, "p")) {
        if !p_node.ancestors().skip(1).any(|a| is_elem(a, "tc"))
            || p_node.ancestors().skip(1).any(|a| is_elem(a, "p"))
        {
            continue;
        }

        if let Some(p_pr) = p_node.children().find(|c| is_elem(*c, "pPr")) {
            if !p_pr.children().any(|c| is_elem(c, "spacing")) {
                if let Some(edit) = insert_child_into_container(
                    doc_xml,
                    p_pr,
                    TABLE_CELL_SPACING_XML,
                    AFTER_SPACING_IN_PPR,
                ) {
                    edits.push(edit);
                }
            }
        } else if let Some(edit) = insert_after_opening_tag(
            doc_xml,
            p_node,
            &format!("<w:pPr>{TABLE_CELL_SPACING_XML}</w:pPr>"),
            true,
        ) {
            edits.push(edit);
        }
    }

    apply_edits(doc_xml, edits)
}

fn transform_academic_tables_pass3b(doc_xml: &str) -> Result<String, String> {
    const AFTER_SZ_IN_RPR: &[&str] = &[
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
        "rPrChange",
    ];

    let doc = Document::parse(doc_xml)
        .map_err(|e| format!("export.ooxml_invalid: Failed parsing XML for academic tables pass 3b: {e}"))?;

    let mut edits = Vec::new();
    for r_node in doc.descendants().filter(|n| is_elem(*n, "r")) {
        if !r_node.ancestors().skip(1).any(|a| is_elem(a, "tc"))
            || r_node.ancestors().skip(1).any(|a| is_elem(a, "r"))
        {
            continue;
        }

        if let Some(r_pr) = r_node.children().find(|c| is_elem(*c, "rPr")) {
            if !r_pr
                .children()
                .any(|c| is_elem(c, "sz") || is_elem(c, "szCs"))
            {
                if let Some(edit) = insert_child_into_container(
                    doc_xml,
                    r_pr,
                    TABLE_CELL_FONT_SIZE_XML,
                    AFTER_SZ_IN_RPR,
                ) {
                    edits.push(edit);
                }
            }
        } else if let Some(edit) = insert_after_opening_tag(
            doc_xml,
            r_node,
            &format!("<w:rPr>{TABLE_CELL_FONT_SIZE_XML}</w:rPr>"),
            false,
        ) {
            edits.push(edit);
        }
    }

    apply_edits(doc_xml, edits)
}

/// Transformation E: Polishes academic tables across disjoint sequential passes
/// (width/layout/margins/grid proportions, row split/cell vertical centering/header rule,
/// and compact cell paragraph spacing + 9.5pt cell typography).
fn transform_academic_tables(
    doc_xml: &str,
    options: &DocxPostProcessOptions,
) -> Result<String, String> {
    let after_pass1 = transform_academic_tables_pass1(doc_xml, options)?;
    let after_pass2 = transform_academic_tables_pass2(&after_pass1, options)?;
    let after_pass3a = transform_academic_tables_pass3a(&after_pass2)?;
    transform_academic_tables_pass3b(&after_pass3a)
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
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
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

    #[test]
    fn post_process_document_xml_centers_figures_and_polishes_academic_tables() {
        let input = r#"<?xml version="1.0" encoding="utf-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p>
      <w:pPr><w:pStyle w:val="CaptionedFigure" /><w:jc w:val="left" /></w:pPr>
      <w:r><w:t>[image]</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="ImageCaption" /></w:pPr>
      <w:r><w:t>Figure 1: Sample plot</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="TableCaption" /><w:rPr><w:i /></w:rPr></w:pPr>
      <w:r><w:t>Table 1: Benchmark metrics</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="BodyText" /></w:pPr>
      <w:r><w:t>Regular body paragraph stays untouched.</w:t></w:r>
    </w:p>
    <w:tbl>
      <w:tblPr>
        <w:tblStyle w:val="Table" />
        <w:tblW w:w="0" w:type="auto" />
        <w:tblLook w:val="04A0" w:firstRow="1" />
      </w:tblPr>
      <w:tblGrid>
        <w:gridCol w:w="4500" />
        <w:gridCol w:w="4500" />
      </w:tblGrid>
      <w:tr>
        <w:tc><w:p><w:pPr><w:pStyle w:val="Figure" /></w:pPr><w:r><w:t>Col A</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Much longer column header description</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:tcPr><w:gridSpan w:val="2" /></w:tcPr><w:p><w:r><w:t>Spanning banner row that should not skew col 0 width</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:p><w:r><w:t>12</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Detailed observation text for column two</w:t></w:r></w:p></w:tc>
      </w:tr>
    </w:tbl>
  </w:body>
</w:document>"#;

        let options = DocxPostProcessOptions {
            center_figures: true,
            polish_academic_tables: true,
            apply_booktabs_borders: true,
            content_width_twips: Some(9000),
            ..Default::default()
        };

        let output = post_process_document_xml(input, &options).expect("post-process academic XML");
        let parsed = Document::parse(&output).expect("output XML must be valid");

        let find_p_by_style = |style: &str| {
            parsed.descendants().find(|n| {
                is_elem(*n, "p")
                    && n.children()
                        .find(|c| is_elem(*c, "pPr"))
                        .and_then(|ppr| ppr.children().find(|c| is_elem(*c, "pStyle")))
                        .and_then(|ps| attr_local(ps, "val"))
                        == Some(style)
                    && !n.ancestors().skip(1).any(|a| is_elem(a, "tc"))
            })
        };

        for style in ["CaptionedFigure", "ImageCaption", "TableCaption"] {
            let p = find_p_by_style(style).expect("figure/caption paragraph exists");
            let jc = p
                .children()
                .find(|c| is_elem(*c, "pPr"))
                .and_then(|ppr| ppr.children().find(|c| is_elem(*c, "jc")))
                .and_then(|jc| attr_local(jc, "val"));
            assert_eq!(jc, Some("center"), "{style} must be centered");
        }

        let body_p = find_p_by_style("BodyText").expect("BodyText exists");
        assert!(
            body_p
                .children()
                .find(|c| is_elem(*c, "pPr"))
                .and_then(|ppr| ppr.children().find(|c| is_elem(*c, "jc")))
                .is_none(),
            "BodyText must not be centered"
        );

        let tbl = parsed
            .descendants()
            .find(|n| is_elem(*n, "tbl"))
            .expect("table exists");
        let tbl_pr = tbl
            .children()
            .find(|c| is_elem(*c, "tblPr"))
            .expect("tblPr exists");
        let tbl_w = tbl_pr
            .children()
            .find(|c| is_elem(*c, "tblW"))
            .expect("tblW exists");
        assert_eq!(attr_local(tbl_w, "w"), Some("5000"));
        assert_eq!(attr_local(tbl_w, "type"), Some("pct"));
        assert_eq!(
            tbl_pr
                .children()
                .find(|c| is_elem(*c, "jc"))
                .and_then(|jc| attr_local(jc, "val")),
            Some("center")
        );
        assert_eq!(
            tbl_pr
                .children()
                .find(|c| is_elem(*c, "tblLayout"))
                .and_then(|l| attr_local(l, "type")),
            Some("autofit")
        );
        assert!(tbl_pr.children().any(|c| is_elem(c, "tblCellMar")));
        assert!(tbl_pr.children().any(|c| is_elem(c, "tblBorders")));

        let grid_widths: Vec<u32> = tbl
            .children()
            .find(|c| is_elem(*c, "tblGrid"))
            .expect("tblGrid exists")
            .children()
            .filter(|c| is_elem(*c, "gridCol"))
            .filter_map(|gc| attr_local(gc, "w")?.parse::<u32>().ok())
            .collect();
        assert_eq!(grid_widths.len(), 2);
        assert_eq!(grid_widths.iter().sum::<u32>(), 9000);
        assert!(
            grid_widths[1] > grid_widths[0] * 3,
            "proportional weights [8, 41] should give col 1 much more width: {grid_widths:?}"
        );

        let rows: Vec<_> = tbl.children().filter(|c| is_elem(*c, "tr")).collect();
        assert_eq!(rows.len(), 3);
        for tr in &rows {
            let tr_pr = tr
                .children()
                .find(|c| is_elem(*c, "trPr"))
                .expect("trPr exists");
            assert!(tr_pr.children().any(|c| is_elem(c, "cantSplit")));
        }

        // Header row cells receive booktabs bottom border; body row cells do not.
        for tc in rows[0].children().filter(|c| is_elem(*c, "tc")) {
            let tc_pr = tc.children().find(|c| is_elem(*c, "tcPr")).expect("tcPr");
            assert!(tc_pr.children().any(|c| is_elem(c, "tcBorders")));
            assert_eq!(
                tc_pr
                    .children()
                    .find(|c| is_elem(*c, "vAlign"))
                    .and_then(|v| attr_local(v, "val")),
                Some("center")
            );
        }
        for tc in rows[2].children().filter(|c| is_elem(*c, "tc")) {
            let tc_pr = tc.children().find(|c| is_elem(*c, "tcPr")).expect("tcPr");
            assert!(!tc_pr.children().any(|c| is_elem(c, "tcBorders")));
            assert_eq!(
                tc_pr
                    .children()
                    .find(|c| is_elem(*c, "vAlign"))
                    .and_then(|v| attr_local(v, "val")),
                Some("center")
            );
        }

        // Cell paragraphs get compact spacing (and Figure inside tc is NOT centered).
        let cell_figure = rows[0]
            .descendants()
            .find(|n| is_elem(*n, "p"))
            .expect("cell p");
        let cell_figure_ppr = cell_figure
            .children()
            .find(|c| is_elem(*c, "pPr"))
            .expect("cell pPr");
        assert!(cell_figure_ppr.children().any(|c| is_elem(c, "spacing")));
        assert!(cell_figure_ppr.children().find(|c| is_elem(*c, "jc")).is_none());

        // Cell runs get 9.5pt (19 half-points).
        let first_run = rows[2]
            .descendants()
            .find(|n| is_elem(*n, "r"))
            .expect("cell run");
        let first_rpr = first_run
            .children()
            .find(|c| is_elem(*c, "rPr"))
            .expect("cell rPr");
        assert_eq!(
            first_rpr
                .children()
                .find(|c| is_elem(*c, "sz"))
                .and_then(|s| attr_local(s, "val")),
            Some("19")
        );
        assert_eq!(
            first_rpr
                .children()
                .find(|c| is_elem(*c, "szCs"))
                .and_then(|s| attr_local(s, "val")),
            Some("19")
        );
    }

    #[test]
    fn post_process_document_xml_respects_custom_reference_doc_borders() {
        let input = r#"<?xml version="1.0" encoding="utf-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:tbl>
      <w:tblPr>
        <w:tblStyle w:val="CustomUserTable" />
        <w:tblLook w:val="04A0" w:firstRow="1" />
      </w:tblPr>
      <w:tblGrid>
        <w:gridCol w:w="4000" />
        <w:gridCol w:w="4000" />
      </w:tblGrid>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Metric</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Score</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Accuracy</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>99.1%</w:t></w:r></w:p></w:tc>
      </w:tr>
    </w:tbl>
  </w:body>
</w:document>"#;

        let options = DocxPostProcessOptions {
            center_figures: true,
            polish_academic_tables: true,
            apply_booktabs_borders: false,
            content_width_twips: Some(8000),
            ..Default::default()
        };

        let output = post_process_document_xml(input, &options).expect("post-process custom ref XML");
        let parsed = Document::parse(&output).expect("valid XML");

        let tbl = parsed
            .descendants()
            .find(|n| is_elem(*n, "tbl"))
            .expect("table");
        let tbl_pr = tbl.children().find(|c| is_elem(*c, "tblPr")).expect("tblPr");

        assert!(
            !tbl_pr.children().any(|c| is_elem(c, "tblBorders")),
            "custom reference doc mode must not inject tblBorders"
        );
        assert!(
            !parsed.descendants().any(|n| is_elem(n, "tcBorders")),
            "custom reference doc mode must not inject header tcBorders"
        );
        assert!(tbl_pr.children().any(|c| is_elem(c, "tblW")));
        assert!(tbl_pr.children().any(|c| is_elem(c, "jc")));
        assert!(tbl_pr.children().any(|c| is_elem(c, "tblLayout")));
        assert!(tbl_pr.children().any(|c| is_elem(c, "tblCellMar")));
    }

    #[test]
    fn transform_centered_figures_enforces_typst_block_alignments_outside_tables() {
        let input = r#"<?xml version="1.0" encoding="utf-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p>
      <w:pPr><w:pStyle w:val="Title" /><w:jc w:val="left" /></w:pPr>
      <w:r><w:t>Paper Title</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="Subtitle" /></w:pPr>
      <w:r><w:t>Subtitle</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="Author" /><w:jc w:val="both" /></w:pPr>
      <w:r><w:t>Author Name</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="CenteredBlock" /></w:pPr>
      <w:r><w:t>Centered note</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="RightAlignedBlock" /><w:jc w:val="left" /></w:pPr>
      <w:r><w:t>Signed, Author</w:t></w:r>
    </w:p>
    <w:tbl>
      <w:tr>
        <w:tc>
          <w:p>
            <w:pPr><w:pStyle w:val="CenteredBlock" /></w:pPr>
            <w:r><w:t>Cell centered</w:t></w:r>
          </w:p>
        </w:tc>
        <w:tc>
          <w:p>
            <w:pPr><w:pStyle w:val="RightAlignedBlock" /></w:pPr>
            <w:r><w:t>Cell right</w:t></w:r>
          </w:p>
        </w:tc>
      </w:tr>
    </w:tbl>
  </w:body>
</w:document>"#;

        let output = transform_centered_figures(input).expect("transform alignments");
        let parsed = Document::parse(&output).expect("valid XML");

        let find_outside_tc = |style: &str| {
            parsed
                .descendants()
                .find(|n| {
                    is_elem(*n, "p")
                        && !n.ancestors().skip(1).any(|a| is_elem(a, "tc"))
                        && n.children()
                            .find(|c| is_elem(*c, "pPr"))
                            .and_then(|ppr| ppr.children().find(|c| is_elem(*c, "pStyle")))
                            .and_then(|ps| attr_local(ps, "val"))
                            == Some(style)
                })
                .expect("outside tc paragraph exists")
        };

        for style in ["Title", "Subtitle", "Author", "CenteredBlock"] {
            let p = find_outside_tc(style);
            let jc = p
                .children()
                .find(|c| is_elem(*c, "pPr"))
                .and_then(|ppr| ppr.children().find(|c| is_elem(*c, "jc")))
                .and_then(|jc| attr_local(jc, "val"));
            assert_eq!(jc, Some("center"), "{style} must be centered");
        }

        let right_p = find_outside_tc("RightAlignedBlock");
        let right_jc = right_p
            .children()
            .find(|c| is_elem(*c, "pPr"))
            .and_then(|ppr| ppr.children().find(|c| is_elem(*c, "jc")))
            .and_then(|jc| attr_local(jc, "val"));
        assert_eq!(right_jc, Some("right"));

        // Paragraphs inside table cells must remain untouched.
        for tc_p in parsed
            .descendants()
            .filter(|n| is_elem(*n, "p") && n.ancestors().skip(1).any(|a| is_elem(a, "tc")))
        {
            let jc = tc_p
                .children()
                .find(|c| is_elem(*c, "pPr"))
                .and_then(|ppr| ppr.children().find(|c| is_elem(*c, "jc")));
            assert!(jc.is_none(), "table cell paragraph jc must remain untouched");
        }
    }
}
