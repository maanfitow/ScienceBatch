use std::collections::HashMap;
use std::sync::OnceLock;

const DEFAULT_ACCENT_HEX: &str = "0F4761";
const SIMPLE_ICONS_OTF: &[u8] =
    include_bytes!("../../embedded_packages/simpleicons/SimpleIcons.otf");
const SIMPLE_ICONS_TEX: &str =
    include_str!("../../embedded_packages/simpleicons/simpleiconsglyphs-xeluatex.tex");

static SIMPLE_ICON_CODEPOINTS: OnceLock<HashMap<String, char>> = OnceLock::new();

/// Normalizes an optional hex color (`#RRGGBB` or `RRGGBB`) to a 6-digit uppercase hex
/// string without a leading `#`, falling back to `fallback` (or `0F4761` if invalid).
pub fn normalize_hex_color(raw: Option<&str>, fallback: &str) -> String {
    if let Some(hex) = raw.and_then(parse_valid_hex6) {
        return hex;
    }
    parse_valid_hex6(fallback).unwrap_or_else(|| DEFAULT_ACCENT_HEX.to_string())
}

/// Maps common LaTeX icon macro expressions (FontAwesome5, Academicons, SimpleIcons)
/// to normalized icon keys consumed by [`render_icon_png`].
pub fn map_latex_icon_macro(icon_expr: &str) -> String {
    if let Some(slug) = extract_simpleicon_slug(icon_expr) {
        return format!("simpleicon:{slug}");
    }

    if icon_expr.contains("\\faEnvelope") {
        if icon_expr.to_ascii_lowercase().contains("regular") {
            return "envelope-regular".to_string();
        }
        return "envelope".to_string();
    }
    if icon_expr.contains("\\faLinkedin") {
        return "linkedin".to_string();
    }
    if icon_expr.contains("\\faPhone") {
        return "phone".to_string();
    }
    if icon_expr.contains("\\faBookmark") {
        return "bookmark".to_string();
    }
    if icon_expr.contains("\\faGithub") {
        return "github".to_string();
    }
    if icon_expr.contains("\\faGlobe") {
        return "globe".to_string();
    }
    if icon_expr.contains("\\faMapMarker") {
        return "map-marker".to_string();
    }
    if icon_expr.contains("\\faOrcid") || icon_expr.contains("\\orcid") {
        return "orcid".to_string();
    }
    if icon_expr.contains("\\faLink") {
        return "link".to_string();
    }
    if icon_expr.contains("\\faGraduationCap") {
        return "graduation-cap".to_string();
    }
    if icon_expr.contains("\\faBuilding") {
        return "building".to_string();
    }
    if icon_expr.contains("\\faCalendar") {
        return "calendar".to_string();
    }
    if icon_expr.contains("\\faFilePdf") {
        return "file-pdf".to_string();
    }
    if icon_expr.contains("\\faTwitter") || icon_expr.contains("\\faXTwitter") {
        return "x-twitter".to_string();
    }

    "bullet".to_string()
}

/// Renders an icon identified by `icon_key` in `color_hex` (`#RRGGBB` or `RRGGBB`)
/// at `size_px` (clamped to `16..=256`) and returns PNG-encoded bytes.
pub fn render_icon_png(icon_key: &str, color_hex: &str, size_px: u32) -> Option<Vec<u8>> {
    let size_px = size_px.clamp(16, 256);
    let (r, g, b, hex6) = parse_color_or_default(color_hex);

    if let Some(raw_slug) = icon_key.strip_prefix("simpleicon:") {
        let slug = raw_slug.trim().to_ascii_lowercase();
        if !slug.is_empty() {
            if let Some(png) = render_simpleicon_glyph_png(&slug, r, g, b, size_px) {
                return Some(png);
            }
        }
        let fallback_key = match slug.as_str() {
            "x" => "x-twitter",
            "github" => "github",
            "linkedin" => "linkedin",
            _ => return None,
        };
        return render_svg_icon_png(fallback_key, &hex6, size_px);
    }

    render_svg_icon_png(icon_key, &hex6, size_px)
}

/// Renders a horizontal swish gradient banner blending `color_hex` (65% color / 35% white)
/// on the left smoothly into solid `#FFFFFF` on the right.
pub fn render_swish_gradient_png(
    color_hex: &str,
    width_px: u32,
    height_px: u32,
) -> Result<Vec<u8>, String> {
    let width = width_px.clamp(64, 2400);
    let height = height_px.clamp(2, 64);
    let (r, g, b, _) = parse_color_or_default(color_hex);

    let mut pixmap = tiny_skia::Pixmap::new(width, height)
        .ok_or_else(|| format!("Failed to allocate {width}x{height} pixmap for swish gradient"))?;

    // Blend 65% accent color + 35% white on the left edge, interpolating linearly to #FFFFFF.
    let start_r = f32::from(r) * 0.65 + 255.0 * 0.35;
    let start_g = f32::from(g) * 0.65 + 255.0 * 0.35;
    let start_b = f32::from(b) * 0.65 + 255.0 * 0.35;

    let denom = (width - 1) as f32;
    let mut row = Vec::with_capacity(width as usize);
    for x in 0..width {
        let t = x as f32 / denom;
        let pr = (start_r * (1.0 - t) + 255.0 * t).round().clamp(0.0, 255.0) as u8;
        let pg = (start_g * (1.0 - t) + 255.0 * t).round().clamp(0.0, 255.0) as u8;
        let pb = (start_b * (1.0 - t) + 255.0 * t).round().clamp(0.0, 255.0) as u8;
        let px = tiny_skia::PremultipliedColorU8::from_rgba(pr, pg, pb, 255)
            .ok_or_else(|| "Failed to construct gradient pixel color".to_string())?;
        row.push(px);
    }

    let width_usize = width as usize;
    let pixels = pixmap.pixels_mut();
    for y in 0..height as usize {
        let offset = y * width_usize;
        pixels[offset..offset + width_usize].copy_from_slice(&row);
    }

    pixmap
        .encode_png()
        .map_err(|e| format!("Failed to encode swish gradient PNG: {e}"))
}

/// Rasterizes arbitrary SVG bytes onto an opaque white background and encodes the result as PNG.
///
/// `max_dim_px` is clamped to `64..=4096` (default caller uses `2000`).
pub fn render_svg_bytes_to_png(svg_bytes: &[u8], max_dim_px: u32) -> Result<Vec<u8>, String> {
    let max_dim_px = max_dim_px.clamp(64, 4096);
    let tree = usvg::Tree::from_data(svg_bytes, &usvg::Options::default())
        .map_err(|e| format!("Failed to parse SVG: {e}"))?;

    let svg_w = tree.size().width();
    let svg_h = tree.size().height();
    if !svg_w.is_finite() || !svg_h.is_finite() || svg_w <= 0.0 || svg_h <= 0.0 {
        return Err(format!("Invalid SVG dimensions: {svg_w}x{svg_h}"));
    }

    let max_dim_f = max_dim_px as f32;
    let mut scale = 3.0_f32;
    let min_side = svg_w.min(svg_h);
    if min_side * scale < 16.0 {
        scale = 16.0 / min_side;
    }
    let max_side = svg_w.max(svg_h);
    if max_side * scale > max_dim_f {
        scale = max_dim_f / max_side;
    }

    let w = (svg_w * scale).round().clamp(16.0, max_dim_f) as u32;
    let h = (svg_h * scale).round().clamp(16.0, max_dim_f) as u32;

    let mut pixmap = tiny_skia::Pixmap::new(w, h)
        .ok_or_else(|| format!("Failed to allocate {w}x{h} pixmap for SVG"))?;
    pixmap.fill(tiny_skia::Color::WHITE);

    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(w as f32 / svg_w, h as f32 / svg_h),
        &mut pixmap.as_mut(),
    );

    pixmap
        .encode_png()
        .map_err(|e| format!("Failed to encode SVG PNG: {e}"))
}

/// Rasterizes the first page of a PDF document onto an opaque white background and encodes it as PNG.
///
/// `max_dim_px` is clamped to `64..=4096`.
pub fn render_pdf_first_page_to_png(pdf_bytes: &[u8], max_dim_px: u32) -> Result<Vec<u8>, String> {
    let max_dim_px = max_dim_px.clamp(64, 4096);
    let pdf = hayro::hayro_syntax::Pdf::new(std::sync::Arc::new(pdf_bytes.to_vec()))
        .map_err(|e| format!("Failed to parse PDF: {e:?}"))?;
    let page = pdf
        .pages()
        .first()
        .ok_or_else(|| "PDF contains no pages".to_string())?;

    let (w_pt, h_pt) = page.render_dimensions();
    if !w_pt.is_finite() || !h_pt.is_finite() || w_pt <= 0.0 || h_pt <= 0.0 {
        return Err(format!("Invalid PDF page dimensions: {w_pt}x{h_pt}pt"));
    }

    let max_pt = w_pt.max(h_pt);
    let max_dim_f = max_dim_px as f32;
    let scale = 3.0_f32.clamp(64.0 / max_pt, max_dim_f / max_pt);

    let cache = hayro::RenderCache::new();
    let interp_settings = hayro::hayro_interpret::InterpreterSettings::default();
    let render_settings = hayro::RenderSettings {
        x_scale: scale,
        y_scale: scale,
        bg_color: hayro::vello_cpu::color::palette::css::WHITE,
        ..Default::default()
    };
    let vello_pixmap = hayro::render(page, &cache, &interp_settings, &render_settings);

    let width = u32::from(vello_pixmap.width());
    let height = u32::from(vello_pixmap.height());
    let size = tiny_skia::IntSize::from_wh(width, height)
        .ok_or_else(|| format!("Invalid rendered PDF dimensions: {width}x{height}"))?;
    let pixmap = tiny_skia::Pixmap::from_vec(vello_pixmap.data_as_u8_slice().to_vec(), size)
        .ok_or_else(|| {
            format!("Failed to construct pixmap from rendered PDF buffer ({width}x{height})")
        })?;

    pixmap
        .encode_png()
        .map_err(|e| format!("Failed to encode PDF page PNG: {e}"))
}

fn parse_valid_hex6(input: &str) -> Option<String> {
    let trimmed = input.trim();
    let candidate = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if candidate.len() == 6 && candidate.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(candidate.to_ascii_uppercase())
    } else {
        None
    }
}

fn parse_color_or_default(color_hex: &str) -> (u8, u8, u8, String) {
    let hex6 = normalize_hex_color(Some(color_hex), DEFAULT_ACCENT_HEX);
    let r = u8::from_str_radix(&hex6[0..2], 16).unwrap_or(0x0F);
    let g = u8::from_str_radix(&hex6[2..4], 16).unwrap_or(0x47);
    let b = u8::from_str_radix(&hex6[4..6], 16).unwrap_or(0x61);
    (r, g, b, hex6)
}

fn extract_simpleicon_slug(expr: &str) -> Option<String> {
    let mut search_from = 0;
    while let Some(rel_idx) = expr[search_from..].find("\\simpleicon") {
        let cmd_start = search_from + rel_idx;
        let after_cmd = cmd_start + "\\simpleicon".len();
        let rest = &expr[after_cmd..];

        // Avoid matching `\simpleiconsmap` or other longer command names.
        if rest
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphabetic())
        {
            search_from = after_cmd;
            continue;
        }

        let mut trimmed = rest.trim_start();
        if let Some(after_opt) = trimmed.strip_prefix('[') {
            if let Some(close_bracket) = after_opt.find(']') {
                trimmed = after_opt[close_bracket + 1..].trim_start();
            }
        }

        if let Some(inner) = trimmed.strip_prefix('{') {
            if let Some(close_brace) = inner.find('}') {
                let slug = inner[..close_brace].trim().to_ascii_lowercase();
                if !slug.is_empty() {
                    return Some(slug);
                }
            }
        }

        search_from = after_cmd;
    }
    None
}

fn simpleicon_codepoints() -> &'static HashMap<String, char> {
    SIMPLE_ICON_CODEPOINTS.get_or_init(|| {
        let mut map = HashMap::with_capacity(3500);
        for line in SIMPLE_ICONS_TEX.lines() {
            let Some((_, after_prefix)) = line.split_once("simpleicon@") else {
                continue;
            };
            let Some((raw_name, after_csname)) = after_prefix.split_once("\\endcsname") else {
                continue;
            };
            let Some(slug) = raw_name.strip_suffix("icon") else {
                continue;
            };
            let Some((_, after_symbol)) = after_csname.split_once("\\symbol{\"") else {
                continue;
            };
            let Some((hex_str, _)) = after_symbol.split_once('}') else {
                continue;
            };
            if let Ok(cp) = u32::from_str_radix(hex_str.trim(), 16) {
                if let Some(ch) = char::from_u32(cp) {
                    map.insert(slug.to_ascii_lowercase(), ch);
                }
            }
        }
        map
    })
}

struct FontOutlineSink(tiny_skia::PathBuilder);

impl ttf_parser::OutlineBuilder for FontOutlineSink {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(x1, y1, x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to(x1, y1, x2, y2, x, y);
    }

    fn close(&mut self) {
        self.0.close();
    }
}

fn render_simpleicon_glyph_png(
    slug: &str,
    r: u8,
    g: u8,
    b: u8,
    size_px: u32,
) -> Option<Vec<u8>> {
    let codepoint = *simpleicon_codepoints().get(slug)?;
    let face = ttf_parser::Face::parse(SIMPLE_ICONS_OTF, 0).ok()?;
    let glyph_id = face.glyph_index(codepoint)?;

    let mut sink = FontOutlineSink(tiny_skia::PathBuilder::new());
    let bbox = face.outline_glyph(glyph_id, &mut sink)?;
    let path = sink.0.finish()?;

    let gw = f32::from(bbox.x_max) - f32::from(bbox.x_min);
    let gh = f32::from(bbox.y_max) - f32::from(bbox.y_min);
    if gw <= 0.0 || gh <= 0.0 {
        return None;
    }

    let size_f = size_px as f32;
    // Leave 10% padding on each side so glyphs sit centered without clipping.
    let target_extent = size_f * 0.80;
    let scale = target_extent / gw.max(gh);
    let center = size_f * 0.5;
    let font_mid_x = (f32::from(bbox.x_min) + f32::from(bbox.x_max)) * 0.5;
    let font_mid_y = (f32::from(bbox.y_min) + f32::from(bbox.y_max)) * 0.5;

    // Flip Y from font space (+Y up) to pixmap space (+Y down).
    let transform = tiny_skia::Transform::from_row(
        scale,
        0.0,
        0.0,
        -scale,
        center - font_mid_x * scale,
        center + font_mid_y * scale,
    );

    let mut pixmap = tiny_skia::Pixmap::new(size_px, size_px)?;
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(r, g, b, 255);
    paint.anti_alias = true;

    pixmap.fill_path(
        &path,
        &paint,
        tiny_skia::FillRule::Winding,
        transform,
        None,
    );

    pixmap.encode_png().ok()
}

fn render_svg_icon_png(icon_key: &str, hex6: &str, size_px: u32) -> Option<Vec<u8>> {
    let svg = build_icon_svg(icon_key, hex6)?;
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).ok()?;
    let tree_size = tree.size();
    if tree_size.width() <= 0.0 || tree_size.height() <= 0.0 {
        return None;
    }

    let sx = size_px as f32 / tree_size.width();
    let sy = size_px as f32 / tree_size.height();
    let mut pixmap = tiny_skia::Pixmap::new(size_px, size_px)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(sx, sy),
        &mut pixmap.as_mut(),
    );

    pixmap.encode_png().ok()
}

fn build_icon_svg(icon_key: &str, hex6: &str) -> Option<String> {
    let color = format!("#{hex6}");
    let body = match icon_key {
        "envelope-regular" => format!(
            r#"<rect x="2" y="4.5" width="20" height="15" rx="2" fill="none" stroke="{color}" stroke-width="1.9" stroke-linejoin="round" /><path d="M2.5 6.5L12 13l9.5-6.5" fill="none" stroke="{color}" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" />"#
        ),
        "envelope" => format!(
            r#"<path fill="{color}" d="M4 4h16c1.1 0 2 .9 2 2v1.2l-10 6.25L2 7.2V6c0-1.1.9-2 2-2zm-2 5.45l9.47 5.92c.33.2.73.2 1.06 0L22 9.45V18c0 1.1-.9 2-2 2H4c-1.1 0-2-.9-2-2V9.45z" />"#
        ),
        "linkedin" => format!(
            r#"<path fill="{color}" fill-rule="evenodd" d="M19 3a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h14zm-.5 15.5v-5.3a3.26 3.26 0 0 0-3.26-3.26c-.85 0-1.84.52-2.28 1.3v-1.11h-2.79v8.37h2.79v-4.93c0-.77.62-1.4 1.39-1.4a1.4 1.4 0 0 1 1.4 1.4v4.93h2.75zM6.88 8.56a1.68 1.68 0 0 0 1.68-1.68c0-.93-.75-1.69-1.68-1.69a1.69 1.69 0 0 0-1.69 1.69c0 .93.76 1.68 1.69 1.68zm1.39 9.94v-8.37H5.5v8.37h2.77z" />"#
        ),
        "phone" => format!(
            r#"<path fill="{color}" d="M6.62 10.79a15.05 15.05 0 0 0 6.59 6.59l2.2-2.2a1 1 0 0 1 1.01-.24c1.12.37 2.33.57 3.58.57a1 1 0 0 1 1 1V20a1 1 0 0 1-1 1C10.61 21 3 13.39 3 4a1 1 0 0 1 1-1h3.5a1 1 0 0 1 1 1c0 1.25.2 2.46.57 3.58a1 1 0 0 1-.25 1.01l-2.2 2.2z" />"#
        ),
        "bookmark" => format!(
            r#"<path fill="{color}" d="M6 2h12a2 2 0 0 1 2 2v18l-8-4-8 4V4a2 2 0 0 1 2-2z" />"#
        ),
        "github" => format!(
            r#"<path fill="{color}" d="M12 2C6.477 2 2 6.484 2 12.017c0 4.425 2.865 8.18 6.839 9.504.5.092.682-.217.682-.483 0-.237-.008-.868-.013-1.703-2.782.605-3.369-1.343-3.369-1.343-.454-1.158-1.11-1.466-1.11-1.466-.908-.62.069-.608.069-.608 1.003.07 1.53 1.032 1.53 1.032.892 1.53 2.341 1.088 2.91.832.092-.647.35-1.088.636-1.338-2.22-.253-4.555-1.113-4.555-4.951 0-1.093.39-1.988 1.029-2.688-.103-.253-.446-1.272.098-2.65 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0 1 12 6.844a9.59 9.59 0 0 1 2.504.337c1.909-1.296 2.747-1.027 2.747-1.027.546 1.379.202 2.398.1 2.651.64.7 1.028 1.595 1.028 2.688 0 3.848-2.339 4.695-4.566 4.943.359.309.678.92.678 1.855 0 1.338-.012 2.419-.012 2.747 0 .268.18.58.688.482A10.019 10.019 0 0 0 22 12.017C22 6.484 17.522 2 12 2z" />"#
        ),
        "globe" => format!(
            r#"<circle cx="12" cy="12" r="9.5" fill="none" stroke="{color}" stroke-width="1.8" /><ellipse cx="12" cy="12" rx="4.2" ry="9.5" fill="none" stroke="{color}" stroke-width="1.6" /><line x1="2.5" y1="12" x2="21.5" y2="12" stroke="{color}" stroke-width="1.6" />"#
        ),
        "map-marker" => format!(
            r#"<path fill="{color}" fill-rule="evenodd" d="M12 2C8.13 2 5 5.13 5 9c0 5.25 7 13 7 13s7-7.75 7-13c0-3.87-3.13-7-7-7zm0 9.5A2.5 2.5 0 1 1 12 6.5a2.5 2.5 0 0 1 0 5z" />"#
        ),
        "orcid" => format!(
            r#"<path fill="{color}" fill-rule="evenodd" d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm-4.15 5.2a.95.95 0 1 1 0 1.9.95.95 0 0 1 0-1.9zm-.72 3.15h1.44v6.95H7.13v-6.95zm3.42 0h2.95c2.75 0 4.05 1.55 4.05 3.48 0 1.98-1.36 3.47-4.05 3.47h-2.95v-6.95zm1.44 1.25v4.45h1.42c1.82 0 2.66-1 2.66-2.23 0-1.26-.84-2.22-2.66-2.22h-1.42z" />"#
        ),
        "link" => format!(
            r#"<path fill="none" stroke="{color}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" /><path fill="none" stroke="{color}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />"#
        ),
        "x-twitter" => format!(
            r#"<path fill="{color}" fill-rule="evenodd" d="M18.244 2.25h3.308l-7.227 8.26 8.502 11.24H16.17l-5.214-6.817L4.99 21.75H1.68l7.73-8.835L1.254 2.25H8.08l4.713 6.231zm-1.161 17.52h1.833L7.084 4.126H5.117z" />"#
        ),
        "graduation-cap" => format!(
            r#"<path fill="{color}" d="M12 3L1 9l11 6 9-4.91V17h2V9L12 3zm-7 9.18V16c0 2.21 3.13 4 7 4s7-1.79 7-4v-3.82l-7 3.82-7-3.82z" />"#
        ),
        "building" => format!(
            r#"<path fill="{color}" fill-rule="evenodd" d="M4 21V5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v4h2a2 2 0 0 1 2 2v10h-6v-4h-2v4H4zm4-14v2h2V7H8zm4 0v2h2V7h-2zm-4 4v2h2v-2H8zm4 0v2h2v-2h-2zm-4 4v2h2v-2H8zm8-2v2h2v-2h-2zm0 4v2h2v-2h-2z" />"#
        ),
        "calendar" => format!(
            r#"<path fill="{color}" fill-rule="evenodd" d="M7 2a1 1 0 0 1 1 1v1h8V3a1 1 0 1 1 2 0v1h1a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h1V3a1 1 0 0 1 1-1zM5 9v11h14V9H5z" />"#
        ),
        "file-pdf" => format!(
            r#"<path fill="{color}" fill-rule="evenodd" d="M6 2a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8l-6-6H6zm7 1.5L18.5 9H13V3.5zM7 13h2.2a1.8 1.8 0 0 1 0 3.6H8.3V18H7v-5zm1.3 1.2v1.2h.9a.6.6 0 1 0 0-1.2h-.9zm3.2-1.2h1.9a2.5 2.5 0 0 1 0 5h-1.9v-5zm1.3 1.2v2.6h.6a1.3 1.3 0 0 0 0-2.6h-.6zm3.7-1.2H19v1.2h-1.2v.8h1v1.2h-1V18h-1.3v-5z" />"#
        ),
        "bullet" => format!(r#"<circle cx="12" cy="12" r="4.5" fill="{color}" />"#),
        _ => return None,
    };

    Some(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24">{body}</svg>"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

    #[test]
    fn normalize_hex_color_handles_prefixes_case_and_fallbacks() {
        assert_eq!(normalize_hex_color(Some("#0a66c2"), "0F4761"), "0A66C2");
        assert_eq!(normalize_hex_color(Some(" 0a66c2 "), "0F4761"), "0A66C2");
        assert_eq!(normalize_hex_color(Some("invalid"), "#1a2b3c"), "1A2B3C");
        assert_eq!(normalize_hex_color(None, "abcdef"), "ABCDEF");
        assert_eq!(normalize_hex_color(Some("#123"), "bad"), "0F4761");
    }

    #[test]
    fn map_latex_icon_macro_covers_standard_and_simpleicon_macros() {
        assert_eq!(
            map_latex_icon_macro(r"\faEnvelope[regular]"),
            "envelope-regular"
        );
        assert_eq!(map_latex_icon_macro(r"\faEnvelope"), "envelope");
        assert_eq!(map_latex_icon_macro(r"\faLinkedin"), "linkedin");
        assert_eq!(map_latex_icon_macro(r"\faPhone*"), "phone");
        assert_eq!(map_latex_icon_macro(r"\faBookmark"), "bookmark");
        assert_eq!(map_latex_icon_macro(r"\faGithub"), "github");
        assert_eq!(map_latex_icon_macro(r"\faGlobe"), "globe");
        assert_eq!(map_latex_icon_macro(r"\faMapMarker*"), "map-marker");
        assert_eq!(map_latex_icon_macro(r"\faOrcid"), "orcid");
        assert_eq!(map_latex_icon_macro(r"\orcidlink{0000}"), "orcid");
        assert_eq!(map_latex_icon_macro(r"\faLink"), "link");
        assert_eq!(map_latex_icon_macro(r"\faGraduationCap"), "graduation-cap");
        assert_eq!(map_latex_icon_macro(r"\faBuilding"), "building");
        assert_eq!(map_latex_icon_macro(r"\faCalendar"), "calendar");
        assert_eq!(map_latex_icon_macro(r"\faFilePdf"), "file-pdf");
        assert_eq!(map_latex_icon_macro(r"\faTwitter"), "x-twitter");
        assert_eq!(map_latex_icon_macro(r"\simpleicon{X}"), "simpleicon:x");
        assert_eq!(
            map_latex_icon_macro(r"\simpleicon{ github }"),
            "simpleicon:github"
        );
        assert_eq!(map_latex_icon_macro(r"\unknownMacro"), "bullet");
    }

    #[test]
    fn simpleicon_tex_table_resolves_x_and_github_codepoints() {
        let codepoints = simpleicon_codepoints();
        assert!(codepoints.contains_key("x"), "missing simpleicon:x");
        assert!(codepoints.contains_key("github"), "missing simpleicon:github");
    }

    #[test]
    fn render_icon_png_produces_valid_colored_pngs_for_svg_and_simpleicons() {
        let keys = [
            "envelope-regular",
            "linkedin",
            "phone",
            "bookmark",
            "simpleicon:x",
            "simpleicon:github",
            "envelope",
            "github",
            "globe",
            "map-marker",
            "orcid",
            "link",
            "x-twitter",
            "graduation-cap",
            "building",
            "calendar",
            "file-pdf",
            "bullet",
        ];

        for key in keys {
            let png = render_icon_png(key, "#0A66C2", 64)
                .unwrap_or_else(|| panic!("expected PNG bytes for icon key '{key}'"));
            assert!(
                png.starts_with(PNG_SIGNATURE),
                "invalid PNG header for icon key '{key}'"
            );

            let pixmap = tiny_skia::Pixmap::decode_png(&png)
                .unwrap_or_else(|e| panic!("failed to decode PNG for '{key}': {e}"));
            assert_eq!(pixmap.width(), 64);
            assert_eq!(pixmap.height(), 64);

            let colored_pixels = pixmap
                .pixels()
                .iter()
                .filter(|px| px.alpha() > 0 && px.blue() > px.red())
                .count();
            assert!(
                colored_pixels > 0,
                "expected non-zero #0A66C2-tinted pixels for icon key '{key}'"
            );
        }

        // Clamping lower and upper bounds
        let small = render_icon_png("bullet", "0A66C2", 4).expect("clamped min size PNG");
        let small_px = tiny_skia::Pixmap::decode_png(&small).expect("decode small");
        assert_eq!((small_px.width(), small_px.height()), (16, 16));

        let large = render_icon_png("bullet", "0A66C2", 1024).expect("clamped max size PNG");
        let large_px = tiny_skia::Pixmap::decode_png(&large).expect("decode large");
        assert_eq!((large_px.width(), large_px.height()), (256, 256));
    }

    #[test]
    fn render_swish_gradient_png_has_expected_dimensions_and_endpoint_colors() {
        let png = render_swish_gradient_png("#0A66C2", 1200, 12)
            .expect("swish gradient should render cleanly");
        assert!(png.starts_with(PNG_SIGNATURE));

        let pixmap = tiny_skia::Pixmap::decode_png(&png).expect("decode swish gradient PNG");
        assert_eq!(pixmap.width(), 1200);
        assert_eq!(pixmap.height(), 12);

        let left = pixmap.pixel(0, 0).expect("left pixel");
        assert_eq!(left.alpha(), 255);
        // 65% of #0A66C2 (10, 102, 194) + 35% of #FFFFFF (255, 255, 255) ~= (96, 156, 215)
        assert!(left.blue() > left.green() && left.green() > left.red());
        assert!((i16::from(left.red()) - 96).abs() <= 1);
        assert!((i16::from(left.green()) - 156).abs() <= 1);
        assert!((i16::from(left.blue()) - 215).abs() <= 1);

        let right = pixmap.pixel(1199, 11).expect("right pixel");
        assert_eq!(
            (right.red(), right.green(), right.blue(), right.alpha()),
            (255, 255, 255, 255)
        );
    }

    #[test]
    fn render_svg_bytes_to_png_rasterizes_with_bounded_dimensions_and_colors() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 80"><rect width="120" height="80" fill="#2563eb"/></svg>"##;
        let max_dim = 2000;
        let png = render_svg_bytes_to_png(svg, max_dim).expect("SVG should rasterize cleanly");
        assert!(png.starts_with(PNG_SIGNATURE));

        let pixmap = tiny_skia::Pixmap::decode_png(&png).expect("decode SVG PNG");
        assert_eq!((pixmap.width(), pixmap.height()), (360, 240));
        assert!(pixmap.width() <= max_dim && pixmap.height() <= max_dim);

        let center = pixmap
            .pixel(pixmap.width() / 2, pixmap.height() / 2)
            .expect("center pixel");
        assert_eq!(center.alpha(), 255);
        assert!(
            center.blue() > center.green() && center.green() > center.red(),
            "expected #2563eb blue pixel, got rgba=({}, {}, {}, {})",
            center.red(),
            center.green(),
            center.blue(),
            center.alpha()
        );
        assert_eq!((center.red(), center.green(), center.blue()), (0x25, 0x63, 0xeb));

        // Verify upper bound clamping when max_dim_px is smaller than 3x natural size
        let clamped_png = render_svg_bytes_to_png(svg, 120).expect("clamped SVG should rasterize");
        let clamped_px = tiny_skia::Pixmap::decode_png(&clamped_png).expect("decode clamped SVG");
        assert!(clamped_px.width() <= 120 && clamped_px.height() <= 120);
        assert_eq!((clamped_px.width(), clamped_px.height()), (120, 80));
    }

    #[test]
    fn render_pdf_first_page_to_png_rasterizes_valid_pdf_fixture() {
        let pdf_bytes = include_bytes!("../../vendor/tectonic/tests/tex-outputs/the_letter_a.pdf");
        let max_dim = 2000;
        let png = render_pdf_first_page_to_png(pdf_bytes, max_dim)
            .expect("PDF first page should rasterize cleanly");
        assert!(png.starts_with(PNG_SIGNATURE));

        let pixmap = tiny_skia::Pixmap::decode_png(&png).expect("decode PDF PNG");
        assert!(pixmap.width() > 0 && pixmap.height() > 0);
        assert!(pixmap.width() <= max_dim && pixmap.height() <= max_dim);
    }
}
