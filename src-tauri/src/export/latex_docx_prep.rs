use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use crate::export::docx_assets;

const LUA_FILTER_FILENAME: &str = "__sciencebatch_curve_filter.lua";
pub const TYPST_LUA_FILTER_FILENAME: &str = "__sciencebatch_typst_filter.lua";
const PHOTO_EXTENSIONS: &[&str] = &[".jpg", ".jpeg", ".png", ".webp", ".gif"];
const ACCENT_COLOR_PRIORITY: &[&str] = &["TitleColour", "SwishLineColour", "MarkerColour"];
const SWISH_COLOR_PRIORITY: &[&str] = &["SwishLineColour", "TitleColour"];
const MARKER_COLOR_PRIORITY: &[&str] = &["MarkerColour", "TitleColour"];

const CURVE_LUA_FILTER: &str = r#"local function strip_prefix_inlines(content, prefix)
  local out = pandoc.List()
  local prefix_left = prefix
  local skip_leading_space = false
  for _, inline in ipairs(content) do
    if #prefix_left > 0 and inline.t == "Str" then
      if inline.text == prefix_left then
        prefix_left = ""
        skip_leading_space = true
      elseif inline.text:sub(1, #prefix_left) == prefix_left then
        local rest = inline.text:sub(#prefix_left + 1)
        prefix_left = ""
        if #rest > 0 then
          out:insert(pandoc.Str(rest))
        else
          skip_leading_space = true
        end
      else
        out:insert(inline)
      end
    elseif (#prefix_left > 0 or skip_leading_space) and (inline.t == "Space" or inline.t == "SoftBreak") then
      skip_leading_space = false
    else
      skip_leading_space = false
      out:insert(inline)
    end
  end
  return out
end

local function replace_marker_with_tab(inlines, marker)
  local out = pandoc.List()
  local drop_next_space = false
  for _, inline in ipairs(inlines) do
    if drop_next_space and (inline.t == "Space" or inline.t == "SoftBreak") then
      drop_next_space = false
    else
      drop_next_space = false
      if inline.t == "Str" and inline.text == marker then
        if #out > 0 and (out[#out].t == "Space" or out[#out].t == "SoftBreak") then
          out:remove(#out)
        end
        out:insert(pandoc.RawInline("openxml", "<w:r><w:tab/></w:r>"))
        drop_next_space = true
      else
        out:insert(inline)
      end
    end
  end
  return out
end

local function transform_cv_block(el)
  local txt = pandoc.utils.stringify(el)
  if txt == "SCIENCEBATCHREFSPLACEHOLDER" then
    return pandoc.Div({}, pandoc.Attr("refs"))
  end
  if txt == "SCIENCEBATCHSWISHBAR" then
    return pandoc.Div(
      {pandoc.Para({pandoc.Image({}, "__sb_swish_bar.png", "", pandoc.Attr("", {}, {{"width", "100%"}, {"height", "2.5pt"}}))})},
      pandoc.Attr("", {}, {{"custom-style", "CVSwishBar"}})
    )
  end
  if txt == "SCIENCEBATCHHEADERCLEAR" then
    return pandoc.RawBlock("openxml", "<w:p><w:pPr><w:pStyle w:val=\"CVHeaderClear\"/></w:pPr></w:p>")
  end
  if txt:sub(1, 19) == "SCIENCEBATCHCVNAME:" then
    local inlines = strip_prefix_inlines(el.content, "SCIENCEBATCHCVNAME:")
    while #inlines > 0 and (inlines[#inlines].t == "Space" or inlines[#inlines].t == "SoftBreak") do
      inlines:remove(#inlines)
    end
    return pandoc.Div({pandoc.Para(inlines)}, pandoc.Attr("", {}, {{"custom-style", "CVName"}}))
  end
  if txt:sub(1, 22) == "SCIENCEBATCHCVCONTACT:" then
    local inlines = strip_prefix_inlines(el.content, "SCIENCEBATCHCVCONTACT:")
    inlines = replace_marker_with_tab(inlines, "SCIENCEBATCHHSPACE")
    return pandoc.Div({pandoc.Para(inlines)}, pandoc.Attr("", {}, {{"custom-style", "CVContact"}}))
  end
  if txt:sub(1, 22) == "SCIENCEBATCHJUSTIFIED:" then
    local inlines = strip_prefix_inlines(el.content, "SCIENCEBATCHJUSTIFIED:")
    return pandoc.Div({pandoc.Para(inlines)}, pandoc.Attr("", {}, {{"custom-style", "CVJustified"}}))
  end
  local entry_styles = {
    {"SCIENCEBATCHCVENTRYNOICON:", "CVEntryNoIcon"},
    {"SCIENCEBATCHCVENTRYWIDE:", "CVEntryWide"},
    {"SCIENCEBATCHCVENTRY:", "CVEntry"},
  }
  for _, spec in ipairs(entry_styles) do
    local prefix = spec[1]
    local style_name = spec[2]
    if txt:sub(1, #prefix) == prefix then
      local inlines = strip_prefix_inlines(el.content, prefix)
      inlines = replace_marker_with_tab(inlines, "SCIENCEBATCHTAB")
      inlines:insert(1, pandoc.RawInline("openxml", "<w:r><w:tab/></w:r>"))
      return pandoc.Div({pandoc.Para(inlines)}, pandoc.Attr("", {}, {{"custom-style", style_name}}))
    end
  end
  return nil
end

function Para(el)
  return transform_cv_block(el)
end

function Plain(el)
  return transform_cv_block(el)
end

function Table(tbl)
  if #tbl.colspecs == 2 then
    local is_header = false
    for _, body in ipairs(tbl.bodies) do
      if #body.body > 0 and #body.body[1].cells >= 2 then
        local c2 = body.body[1].cells[2]
        pandoc.walk_block(pandoc.Div(c2.contents), {
          Image = function(_) is_header = true end
        })
      end
    end
    if tbl.head and tbl.head.rows and #tbl.head.rows > 0 then
      local has_header_text = false
      for _, row in ipairs(tbl.head.rows) do
        local row_txt = ""
        if row.cells then
          for _, cell in ipairs(row.cells) do
            row_txt = row_txt .. pandoc.utils.stringify(cell.contents)
          end
        else
          row_txt = pandoc.utils.stringify(row)
        end
        if row_txt:match("%S") then
          has_header_text = true
          break
        end
      end
      if not has_header_text then
        tbl.head.rows = {}
      end
    end
    if is_header then
      tbl.colspecs = { {pandoc.AlignLeft, 0.75}, {pandoc.AlignRight, 0.25} }
    else
      tbl.colspecs = { {pandoc.AlignRight, 0.24}, {pandoc.AlignLeft, 0.76} }
    end
  end
  return tbl
end
"#;

const TYPST_LUA_FILTER: &str = r#"local function trim_inlines(inlines, trim_breaks)
  local out = pandoc.List()
  for _, inl in ipairs(inlines) do
    out:insert(inl)
  end
  local function is_trimmable(inl)
    if inl.t == "Space" or inl.t == "SoftBreak" then
      return true
    end
    if trim_breaks and inl.t == "LineBreak" then
      return true
    end
    return false
  end
  while #out > 0 and is_trimmable(out[1]) do
    out:remove(1)
  end
  while #out > 0 and is_trimmable(out[#out]) do
    out:remove(#out)
  end
  return out
end

local function split_lines_on_breaks(inlines)
  local lines = pandoc.List()
  local current = pandoc.List()
  for _, inl in ipairs(inlines) do
    if inl.t == "LineBreak" or inl.t == "SoftBreak" then
      local trimmed = trim_inlines(current, false)
      if #trimmed > 0 then
        lines:insert(trimmed)
      end
      current = pandoc.List()
    else
      current:insert(inl)
    end
  end
  local trimmed = trim_inlines(current, false)
  if #trimmed > 0 then
    lines:insert(trimmed)
  end
  return lines
end

local function normalize_callout_title(text)
  local folded = text
  local utf8_map = {
    ["Á"] = "a", ["á"] = "a", ["À"] = "a", ["à"] = "a", ["Â"] = "a", ["â"] = "a", ["Ä"] = "a", ["ä"] = "a",
    ["É"] = "e", ["é"] = "e", ["È"] = "e", ["è"] = "e", ["Ê"] = "e", ["ê"] = "e", ["Ë"] = "e", ["ë"] = "e",
    ["Í"] = "i", ["í"] = "i", ["Ì"] = "i", ["ì"] = "i", ["Î"] = "i", ["î"] = "i", ["Ï"] = "i", ["ï"] = "i",
    ["Ó"] = "o", ["ó"] = "o", ["Ò"] = "o", ["ò"] = "o", ["Ô"] = "o", ["ô"] = "o", ["Ö"] = "o", ["ö"] = "o",
    ["Ú"] = "u", ["ú"] = "u", ["Ù"] = "u", ["ù"] = "u", ["Û"] = "u", ["û"] = "u", ["Ü"] = "u", ["ü"] = "u",
    ["Ñ"] = "n", ["ñ"] = "n"
  }
  for k, v in pairs(utf8_map) do
    folded = folded:gsub(k, v)
  end
  folded = string.lower(folded)
  folded = folded:gsub("^%s+", ""):gsub("%s+$", "")
  return folded
end

local ACCENT_CALLOUT_KEYWORDS = {
  "theorem", "teorema",
  "lemma", "lema",
  "proposition", "proposicion",
  "corollary", "corolario",
  "definition", "definicion",
  "proof", "demostracion",
  "remark", "observacion",
  "note", "nota",
  "warning", "advertencia",
  "example", "ejemplo",
  "axiom", "axioma",
  "claim", "afirmacion",
}

local function is_accent_callout_title(text)
  local norm = normalize_callout_title(text)
  for _, kw in ipairs(ACCENT_CALLOUT_KEYWORDS) do
    if norm == kw or norm:match("^" .. kw .. "[%s%p%d]") ~= nil then
      return true
    end
  end
  return false
end

local function is_empty_block(blk)
  if blk.t == "Null" then
    return true
  end
  if blk.t == "Para" or blk.t == "Plain" then
    return #trim_inlines(blk.content, true) == 0
  end
  return false
end

local function transform_aligned_para(el)
  local trimmed = trim_inlines(el.content, false)
  if #trimmed == 1 and trimmed[1].t == "Span" then
    local span = trimmed[1]
    local align = span.attributes and span.attributes["align"]
    if align == "center" or align == "right" then
      local style_name = (align == "center") and "CenteredBlock" or "RightAlignedBlock"
      local inner = trim_inlines(span.content, false)
      return pandoc.Div({pandoc.Para(inner)}, pandoc.Attr("", {}, {["custom-style"] = style_name}))
    end
  end
  return nil
end

local function transform_rect_div(el)
  if not el.classes or not el.classes:includes("rect") then
    return nil
  end
  local blocks = el.content
  local style_name = "TypstCallout"
  if #blocks > 0 and blocks[1].t == "Para" then
    local inlines = blocks[1].content
    local k = 1
    while k <= #inlines and (inlines[k].t == "SoftBreak" or inlines[k].t == "Space") do
      k = k + 1
    end
    if k <= #inlines and inlines[k].t == "Strong" then
      local next_idx = k + 1
      while next_idx <= #inlines and inlines[next_idx].t == "Space" do
        next_idx = next_idx + 1
      end
      local has_break = next_idx <= #inlines and (inlines[next_idx].t == "SoftBreak" or inlines[next_idx].t == "LineBreak")
      local only_strong = next_idx > #inlines and #blocks > 1
      if has_break or only_strong then
        local title_inlines = inlines[k].content
        local title_text = pandoc.utils.stringify(inlines[k])
        if is_accent_callout_title(title_text) then
          style_name = "TypstCalloutAccent"
        end
        local new_blocks = pandoc.List()
        new_blocks:insert(pandoc.Para({pandoc.Strong(title_inlines)}))
        if has_break then
          local rest = pandoc.List()
          for j = next_idx + 1, #inlines do
            rest:insert(inlines[j])
          end
          rest = trim_inlines(rest, true)
          if #rest > 0 then
            new_blocks:insert(pandoc.Para(rest))
          end
        end
        for j = 2, #blocks do
          new_blocks:insert(blocks[j])
        end
        el.content = new_blocks
      end
    end
  end
  el.attributes["custom-style"] = style_name
  return el
end

function Pandoc(doc)
  local out_blocks = pandoc.List()
  local handled_opening = false
  for _, blk in ipairs(doc.blocks) do
    if not handled_opening and not is_empty_block(blk) then
      handled_opening = true
      local replaced = false
      if blk.t == "Para" then
        local trimmed = trim_inlines(blk.content, false)
        if #trimmed == 1 and trimmed[1].t == "Span" and trimmed[1].attributes and trimmed[1].attributes["align"] == "center" then
          local lines = split_lines_on_breaks(trimmed[1].content)
          if #lines >= 2 then
            local line1 = lines[1]
            if #line1 == 1 and line1[1].t == "Strong" then
              line1 = line1[1].content
            end
            out_blocks:insert(pandoc.Div({pandoc.Para(line1)}, pandoc.Attr("", {}, {["custom-style"] = "Title"})))
            out_blocks:insert(pandoc.Div({pandoc.Para(lines[2])}, pandoc.Attr("", {}, {["custom-style"] = "Subtitle"})))
            if #lines >= 3 then
              local authors = pandoc.List()
              for j = 3, #lines do
                if j > 3 then
                  authors:insert(pandoc.LineBreak())
                end
                for _, inl in ipairs(lines[j]) do
                  authors:insert(inl)
                end
              end
              out_blocks:insert(pandoc.Div({pandoc.Para(authors)}, pandoc.Attr("", {}, {["custom-style"] = "Author"})))
            end
            replaced = true
          end
        end
      end
      if not replaced then
        out_blocks:insert(blk)
      end
    else
      out_blocks:insert(blk)
    end
  end
  local walked = pandoc.walk_block(pandoc.Div(out_blocks), {
    Div = transform_rect_div,
    Para = transform_aligned_para,
  })
  doc.blocks = walked.content
  return doc
end
"#;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StagedLatexPrepInfo {
    pub is_curve: bool,
    pub accent_color: Option<String>,
    pub swish_color: Option<String>,
    pub marker_color: Option<String>,
    pub detected_language: String,
    pub photo_rel_path: Option<String>,
    pub lua_filter_path: Option<PathBuf>,
    pub use_numbered_sections: bool,
    pub has_inline_icons: bool,
    pub source_body_font: Option<String>,
    pub source_heading_font: Option<String>,
    pub source_heading_is_sans: Option<bool>,
    pub header_contact_line_count: usize,
    pub source_justify: Option<bool>,
    pub source_line_spacing_multiple: Option<f64>,
    pub source_first_line_indent_pt: Option<f64>,
    pub source_paragraph_spacing_pt: Option<f64>,
    pub has_explicit_references_heading: bool,
}

/// Strips unescaped `%` comments to the end of each line while preserving `\n` and escaped `\%`.
///
/// Comment-only lines (spaces/tabs before an unescaped `%`) are dropped completely including their
/// trailing newline so they never create synthetic blank-line paragraph breaks.
fn strip_tex_comments(src: &str) -> String {
    let normalized = src.replace("\r\n", "\n");
    let mut out = String::with_capacity(normalized.len());

    for line in normalized.split_inclusive('\n') {
        let has_newline = line.ends_with('\n');
        let body = line.strip_suffix('\n').unwrap_or(line);

        let mut backslashes = 0usize;
        let mut comment_idx: Option<usize> = None;
        for (idx, ch) in body.char_indices() {
            match ch {
                '\\' => backslashes += 1,
                '%' => {
                    if backslashes % 2 == 0 {
                        comment_idx = Some(idx);
                        break;
                    }
                    backslashes = 0;
                }
                _ => backslashes = 0,
            }
        }

        if let Some(pct_idx) = comment_idx {
            let before = &body[..pct_idx];
            if before.chars().all(|c| c == ' ' || c == '\t') {
                // Comment-only line: drop entire line including trailing newline.
                continue;
            }
            out.push_str(before);
            if has_newline {
                out.push('\n');
            }
        } else {
            out.push_str(line);
        }
    }

    out
}

fn skip_ascii_whitespace(src: &str, mut idx: usize) -> usize {
    if idx > src.len() || !src.is_char_boundary(idx) {
        return src.len();
    }
    for (offset, ch) in src[idx..].char_indices() {
        if !ch.is_ascii_whitespace() {
            return idx + offset;
        }
    }
    idx = src.len();
    idx
}

/// Extracts a balanced `{...}` argument starting at `start` (skipping leading ASCII whitespace).
/// Returns `(inner_content, index_after_closing_brace)`.
fn extract_braced_arg(src: &str, start: usize) -> Option<(String, usize)> {
    if start > src.len() || !src.is_char_boundary(start) {
        return None;
    }
    let open_idx = skip_ascii_whitespace(src, start);
    if !src.get(open_idx..)?.starts_with('{') {
        return None;
    }

    let content_start = open_idx + 1;
    let mut depth = 1usize;
    let mut backslashes = 0usize;

    for (offset, ch) in src[content_start..].char_indices() {
        if ch == '\\' {
            backslashes += 1;
            continue;
        }
        let escaped = backslashes % 2 == 1;
        backslashes = 0;
        if escaped {
            continue;
        }
        if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
            if depth == 0 {
                let end_inner = content_start + offset;
                return Some((src[content_start..end_inner].to_string(), end_inner + 1));
            }
        }
    }

    None
}

fn extract_braced_arg_outside_comments(src: &str, start: usize) -> Option<(String, usize)> {
    if start > src.len() || !src.is_char_boundary(start) {
        return None;
    }
    let open_idx = skip_ascii_whitespace(src, start);
    if !src.get(open_idx..)?.starts_with('{') {
        return None;
    }

    let content_start = open_idx + 1;
    let mut depth = 1usize;
    let mut i = content_start;

    while i < src.len() {
        let rest = &src[i..];
        if rest.starts_with("\\\\")
            || rest.starts_with("\\%")
            || rest.starts_with("\\{")
            || rest.starts_with("\\}")
        {
            i += 2;
            continue;
        }
        if rest.starts_with('%') {
            i = rest.find('\n').map_or(src.len(), |off| i + off + 1);
            continue;
        }
        let ch = rest.chars().next()?;
        if ch == '\\' {
            if let Some(next_ch) = rest[1..].chars().next() {
                if !next_ch.is_ascii_alphabetic() {
                    i += 1 + next_ch.len_utf8();
                    continue;
                }
            }
            i += 1;
            continue;
        }
        if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
            if depth == 0 {
                return Some((src[content_start..i].to_string(), i + 1));
            }
        }
        i += ch.len_utf8();
    }

    None
}

/// Extracts a balanced `[...]` optional argument starting at `start` (skipping leading ASCII whitespace).
/// Returns `(inner_content, index_after_closing_bracket)`.
fn extract_optional_bracket_arg(src: &str, start: usize) -> Option<(String, usize)> {
    if start > src.len() || !src.is_char_boundary(start) {
        return None;
    }
    let open_idx = skip_ascii_whitespace(src, start);
    if !src.get(open_idx..)?.starts_with('[') {
        return None;
    }

    let content_start = open_idx + 1;
    let mut bracket_depth = 1usize;
    let mut brace_depth = 0usize;
    let mut backslashes = 0usize;

    for (offset, ch) in src[content_start..].char_indices() {
        if ch == '\\' {
            backslashes += 1;
            continue;
        }
        let escaped = backslashes % 2 == 1;
        backslashes = 0;
        if escaped {
            continue;
        }
        match ch {
            '{' => brace_depth += 1,
            '}' if brace_depth > 0 => brace_depth -= 1,
            '[' if brace_depth == 0 => bracket_depth += 1,
            ']' if brace_depth == 0 => {
                bracket_depth -= 1;
                if bracket_depth == 0 {
                    let end_inner = content_start + offset;
                    return Some((src[content_start..end_inner].to_string(), end_inner + 1));
                }
            }
            _ => {}
        }
    }

    None
}

fn count_preceding_backslashes(src: &str, idx: usize) -> usize {
    let bytes = src.as_bytes();
    let mut count = 0usize;
    let mut pos = idx;
    while pos > 0 {
        pos -= 1;
        if bytes[pos] == b'\\' {
            count += 1;
        } else {
            break;
        }
    }
    count
}

fn is_command_boundary(src: &str, after_cmd: usize) -> bool {
    match src.get(after_cmd..).and_then(|s| s.chars().next()) {
        Some(ch) => !ch.is_ascii_alphabetic(),
        None => true,
    }
}

/// Finds the next occurrence of a TeX command `cmd` (e.g. `"\\definecolor"`) at or after `from`,
/// ensuring it is not preceded by an odd number of backslashes and is not followed by an ASCII letter.
fn find_tex_command(src: &str, from: usize, cmd: &str) -> Option<usize> {
    if from > src.len() || !src.is_char_boundary(from) || cmd.is_empty() {
        return None;
    }
    let mut search_from = from;
    while let Some(rel) = src.get(search_from..)?.find(cmd) {
        let abs = search_from + rel;
        let after = abs + cmd.len();
        if count_preceding_backslashes(src, abs) % 2 == 0 && is_command_boundary(src, after) {
            return Some(abs);
        }
        let step = src[abs..].chars().next().map_or(1, char::len_utf8);
        search_from = abs + step;
    }
    None
}

fn validate_safe_rel_str(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return None;
    }
    let normalized = trimmed.replace('\\', "/");
    let rel = Path::new(&normalized);
    let mut clean = PathBuf::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if clean.as_os_str().is_empty() {
        return None;
    }
    Some(clean)
}

fn resolve_confined_existing_file(staging_dir: &Path, rel: &Path) -> Option<PathBuf> {
    if rel.as_os_str().is_empty() {
        return None;
    }
    for comp in rel.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }

    let candidate = staging_dir.join(rel);
    if !candidate.is_file() {
        return None;
    }

    if let (Ok(canon_root), Ok(canon_file)) = (staging_dir.canonicalize(), candidate.canonicalize()) {
        if !canon_file.starts_with(&canon_root) {
            return None;
        }
        return Some(canon_file);
    }

    Some(candidate)
}

fn collect_html_definecolors(stripped_src: &str, out: &mut HashMap<String, String>) {
    let mut cursor = 0usize;
    while let Some(cmd_idx) = find_tex_command(stripped_src, cursor, "\\definecolor") {
        let after_cmd = cmd_idx + "\\definecolor".len();
        if let Some((name, after_name)) = extract_braced_arg(stripped_src, after_cmd) {
            if let Some((model, after_model)) = extract_braced_arg(stripped_src, after_name) {
                if let Some((hex_val, after_hex)) = extract_braced_arg(stripped_src, after_model) {
                    let name_trimmed = name.trim();
                    let hex_trimmed = hex_val.trim();
                    if !name_trimmed.is_empty()
                        && model.trim() == "HTML"
                        && hex_trimmed.len() == 6
                        && hex_trimmed.chars().all(|c| c.is_ascii_hexdigit())
                    {
                        out.insert(name_trimmed.to_string(), hex_trimmed.to_ascii_uppercase());
                    }
                    cursor = after_hex;
                    continue;
                }
            }
        }
        cursor = after_cmd;
    }
}

fn pick_priority_color(
    colors: &HashMap<String, String>,
    priority_names: &[&str],
) -> Option<String> {
    for &key in priority_names {
        if let Some(hex) = colors.get(key) {
            return Some(hex.clone());
        }
    }
    None
}

fn collect_referenced_packages(stripped_src: &str) -> Vec<String> {
    let mut pkgs = Vec::new();
    for cmd in ["\\usepackage", "\\RequirePackage"] {
        let mut cursor = 0usize;
        while let Some(cmd_idx) = find_tex_command(stripped_src, cursor, cmd) {
            let mut after = cmd_idx + cmd.len();
            if let Some((_, after_opt)) = extract_optional_bracket_arg(stripped_src, after) {
                after = after_opt;
            }
            if let Some((arg, after_arg)) = extract_braced_arg(stripped_src, after) {
                for item in arg.split(',') {
                    let trimmed = item.trim();
                    if !trimmed.is_empty() {
                        pkgs.push(trimmed.to_string());
                    }
                }
                cursor = after_arg;
            } else {
                cursor = after;
            }
        }
    }
    pkgs
}

/// Extracts a named HTML color (6-digit uppercase hex without `#`) according to `priority_names`
/// from `main_source` or local `.sty` packages referenced by `main_source` inside `staging_dir`.
pub fn extract_named_latex_color(
    staging_dir: &Path,
    main_source: &str,
    priority_names: &[&str],
) -> Option<String> {
    let stripped_main = strip_tex_comments(main_source);
    let mut main_colors = HashMap::new();
    collect_html_definecolors(&stripped_main, &mut main_colors);
    if let Some(found) = pick_priority_color(&main_colors, priority_names) {
        return Some(found);
    }

    let mut sty_colors = HashMap::new();
    for pkg in collect_referenced_packages(&stripped_main) {
        let pkg_rel_str = if pkg.ends_with(".sty") {
            pkg
        } else {
            format!("{pkg}.sty")
        };
        let Some(rel_path) = validate_safe_rel_str(&pkg_rel_str) else {
            continue;
        };
        let Some(sty_path) = resolve_confined_existing_file(staging_dir, &rel_path) else {
            continue;
        };
        if let Ok(sty_content) = std::fs::read_to_string(sty_path) {
            let stripped_sty = strip_tex_comments(&sty_content);
            collect_html_definecolors(&stripped_sty, &mut sty_colors);
        }
    }

    pick_priority_color(&sty_colors, priority_names)
}

/// Extracts the primary CV accent color (6-digit uppercase hex without `#`) from `main_source`
/// or local `.sty` packages referenced by `main_source` inside `staging_dir`.
pub fn extract_latex_accent_color(staging_dir: &Path, main_source: &str) -> Option<String> {
    extract_named_latex_color(staging_dir, main_source, ACCENT_COLOR_PRIORITY)
}

/// Returns `true` if `main_source` uses the `curve` document class (ignoring TeX comments).
pub fn is_curve_document(main_source: &str) -> bool {
    let stripped = strip_tex_comments(main_source);
    let mut cursor = 0usize;
    while let Some(cmd_idx) = find_tex_command(&stripped, cursor, "\\documentclass") {
        let mut after = cmd_idx + "\\documentclass".len();
        if let Some((_, after_opt)) = extract_optional_bracket_arg(&stripped, after) {
            after = after_opt;
        }
        if let Some((class_name, _)) = extract_braced_arg(&stripped, after) {
            return class_name.trim() == "curve";
        }
        cursor = after;
    }
    false
}

fn collect_confined_sty_contents(staging_dir: &Path, stripped_main: &str) -> Vec<String> {
    let mut visited: HashSet<PathBuf> = HashSet::new();
    let mut queue: Vec<String> = vec![stripped_main.to_string()];
    let mut sty_contents = Vec::new();

    while let Some(src) = queue.pop() {
        for pkg in collect_referenced_packages(&src) {
            let pkg_rel_str = if pkg.ends_with(".sty") {
                pkg
            } else {
                format!("{pkg}.sty")
            };
            let Some(rel_path) = validate_safe_rel_str(&pkg_rel_str) else {
                continue;
            };
            let Some(sty_path) = resolve_confined_existing_file(staging_dir, &rel_path) else {
                continue;
            };
            if !visited.insert(sty_path.clone()) {
                continue;
            }
            if let Ok(raw_sty) = std::fs::read_to_string(&sty_path) {
                let stripped_sty = strip_tex_comments(&raw_sty);
                queue.push(stripped_sty.clone());
                sty_contents.push(stripped_sty);
            }
        }
    }

    sty_contents
}

fn extract_font_command_arg(stripped_src: &str, cmd: &str) -> Option<String> {
    let mut cursor = 0usize;
    while let Some(cmd_idx) = find_tex_command(stripped_src, cursor, cmd) {
        let mut after = cmd_idx + cmd.len();
        if let Some((_, after_opt)) = extract_optional_bracket_arg(stripped_src, after) {
            after = after_opt;
        }
        if let Some((font_name, after_arg)) = extract_braced_arg(stripped_src, after) {
            let trimmed = font_name.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
            cursor = after_arg;
        } else {
            cursor = after;
        }
    }
    None
}

fn map_serif_font_package(pkg: &str) -> Option<&'static str> {
    match pkg.trim().to_ascii_lowercase().as_str() {
        "cochineal" => Some("Cochineal"),
        "libertinus" => Some("Libertinus Serif"),
        "palatino" | "mathpazo" => Some("Palatino"),
        "garamond" | "ebgaramond" => Some("Garamond"),
        "charter" | "xcharter" => Some("Charter"),
        "times" | "newtxtext" => Some("Times New Roman"),
        _ => None,
    }
}

fn map_sans_font_package(pkg: &str) -> Option<&'static str> {
    match pkg.trim().to_ascii_lowercase().as_str() {
        "cabin" => Some("Cabin"),
        "helvet" | "helvetica" => Some("Helvetica"),
        "inter" => Some("Inter"),
        "lato" => Some("Lato"),
        "roboto" => Some("Roboto"),
        "opensans" => Some("Open Sans"),
        "firasans" => Some("Fira Sans"),
        _ => None,
    }
}

fn has_sffamily_in_heading_commands(stripped_src: &str) -> bool {
    for cmd in ["\\rubricfont", "\\leftheader"] {
        let mut cursor = 0usize;
        while let Some(cmd_idx) = find_tex_command(stripped_src, cursor, cmd) {
            let mut after = cmd_idx + cmd.len();
            if let Some((_, after_opt)) = extract_optional_bracket_arg(stripped_src, after) {
                after = after_opt;
            }
            if let Some((arg, after_arg)) = extract_braced_arg(stripped_src, after) {
                if find_tex_command(&arg, 0, "\\sffamily").is_some() {
                    return true;
                }
                cursor = after_arg;
            } else {
                cursor = after;
            }
        }
    }

    let mut cursor = 0usize;
    while let Some(cmd_idx) = find_tex_command(stripped_src, cursor, "\\titleformat") {
        let mut after = cmd_idx + "\\titleformat".len();
        if stripped_src.get(after..).is_some_and(|s| s.starts_with('*')) {
            after += 1;
        }
        for _ in 0..5 {
            if let Some((_, after_opt)) = extract_optional_bracket_arg(stripped_src, after) {
                after = after_opt;
                continue;
            }
            if let Some((arg, after_arg)) = extract_braced_arg(stripped_src, after) {
                if find_tex_command(&arg, 0, "\\sffamily").is_some() {
                    return true;
                }
                after = after_arg;
            } else {
                break;
            }
        }
        cursor = after.max(cmd_idx + "\\titleformat".len());
    }

    false
}

/// Extracts `(source_body_font, source_heading_font, source_heading_is_sans)` from comment-stripped
/// `main_source` and any confined local `.sty` files referenced via `\usepackage`/`\RequirePackage`.
pub fn extract_latex_source_fonts(
    staging_dir: &Path,
    main_source: &str,
) -> (Option<String>, Option<String>, Option<bool>) {
    let stripped_main = strip_tex_comments(main_source);
    let sty_contents = collect_confined_sty_contents(staging_dir, &stripped_main);

    let mut all_sources = Vec::with_capacity(1 + sty_contents.len());
    all_sources.push(stripped_main);
    all_sources.extend(sty_contents);

    let mut all_packages = Vec::new();
    for src in &all_sources {
        all_packages.extend(collect_referenced_packages(src));
    }

    let source_body_font = all_sources
        .iter()
        .find_map(|src| extract_font_command_arg(src, "\\setmainfont"))
        .or_else(|| {
            all_packages
                .iter()
                .find_map(|pkg| map_serif_font_package(pkg).map(str::to_string))
        });

    let source_heading_font = all_sources
        .iter()
        .find_map(|src| extract_font_command_arg(src, "\\setsansfont"))
        .or_else(|| {
            all_packages
                .iter()
                .find_map(|pkg| map_sans_font_package(pkg).map(str::to_string))
        });

    let heading_is_sans = if all_sources
        .iter()
        .any(|src| has_sffamily_in_heading_commands(src))
    {
        Some(true)
    } else {
        None
    };

    (source_body_font, source_heading_font, heading_is_sans)
}

/// Returns `true` if `text` contains an unstarred `\section{...}` or `\section[...]{...}` outside TeX comments.
pub fn has_unstarred_latex_section(text: &str) -> bool {
    let stripped = strip_tex_comments(text);
    let mut cursor = 0usize;
    while let Some(cmd_idx) = find_tex_command(&stripped, cursor, "\\section") {
        let after_cmd = cmd_idx + "\\section".len();
        let after_ws = skip_ascii_whitespace(&stripped, after_cmd);
        if matches!(
            stripped.get(after_ws..).and_then(|s| s.chars().next()),
            Some('{') | Some('[')
        ) {
            return true;
        }
        cursor = after_cmd;
    }
    false
}

fn project_has_unstarred_latex_section(staging_dir: &Path, main_source: &str) -> bool {
    let stripped_main = strip_tex_comments(main_source);
    if has_unstarred_latex_section(&stripped_main) {
        return true;
    }

    let mut visited = HashSet::new();
    let mut sample = String::new();
    collect_tex_sample_files(&stripped_main, staging_dir, &mut visited, &mut sample);
    has_unstarred_latex_section(&sample)
}

fn parse_length_to_pt(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    let base = lower
        .split(" plus ")
        .next()
        .unwrap_or(&lower)
        .split(" minus ")
        .next()
        .unwrap_or(&lower)
        .trim();

    if let Ok(val) = base.parse::<f64>() {
        if val.is_finite() && val == 0.0 {
            return Some(0.0);
        }
        return None;
    }

    let units: [(&str, f64); 6] = [
        ("pt", 1.0),
        ("em", 11.0),
        ("ex", 5.5),
        ("cm", 28.3465),
        ("mm", 2.83465),
        ("in", 72.0),
    ];
    for (unit, factor) in units {
        if let Some(num_part) = base.strip_suffix(unit) {
            if let Ok(val) = num_part.trim().parse::<f64>() {
                if val.is_finite() {
                    return Some(val * factor);
                }
            }
            return None;
        }
    }
    None
}

fn is_references_heading_title(raw_title: &str) -> bool {
    let normalized = raw_title.trim().to_lowercase();
    matches!(
        normalized.as_str(),
        "references"
            | "referencias"
            | "bibliografía"
            | "bibliografia"
            | "bibliography"
            | "références"
            | "literatur"
            | "referências"
            | "riferimenti"
    )
}

fn extract_latex_paragraph_rules(
    staging_dir: &Path,
    main_source: &str,
) -> (
    Option<bool>,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    bool,
) {
    let stripped_main = strip_tex_comments(main_source);
    let preamble_part = find_env_tag(&stripped_main, 0, "\\begin", "document")
        .map(|(start, _)| &stripped_main[..start])
        .unwrap_or("");
    let source_justify = if find_tex_command(preamble_part, 0, "\\raggedright").is_some() {
        Some(false)
    } else {
        None
    };

    let mut visited = HashSet::new();
    let mut included_sample = String::new();
    collect_tex_sample_files(&stripped_main, staging_dir, &mut visited, &mut included_sample);

    let mut combined = stripped_main;
    if !included_sample.is_empty() {
        combined.push('\n');
        combined.push_str(&included_sample);
    }

    let mut source_line_spacing_multiple: Option<f64> = None;
    let mut cursor = 0usize;
    let spacing_cmds = [
        "\\doublespacing",
        "\\onehalfspacing",
        "\\singlespacing",
        "\\linespread",
    ];
    while cursor < combined.len() {
        let mut next: Option<(usize, &str)> = None;
        for &cmd in &spacing_cmds {
            if let Some(idx) = find_tex_command(&combined, cursor, cmd) {
                if next.map_or(true, |(best, _)| idx < best) {
                    next = Some((idx, cmd));
                }
            }
        }
        let Some((cmd_idx, cmd)) = next else {
            break;
        };
        let after_cmd = cmd_idx + cmd.len();
        match cmd {
            "\\doublespacing" => {
                source_line_spacing_multiple = Some(2.0);
                cursor = after_cmd;
            }
            "\\onehalfspacing" => {
                source_line_spacing_multiple = Some(1.5);
                cursor = after_cmd;
            }
            "\\singlespacing" => {
                source_line_spacing_multiple = Some(1.0);
                cursor = after_cmd;
            }
            "\\linespread" => {
                if let Some((arg, after_arg)) = extract_braced_arg(&combined, after_cmd) {
                    if let Ok(n) = arg.trim().parse::<f64>() {
                        if n.is_finite() && n > 0.0 {
                            source_line_spacing_multiple = Some((n * 1.2).clamp(1.0, 2.2));
                        }
                    }
                    cursor = after_arg;
                } else {
                    cursor = after_cmd;
                }
            }
            _ => {
                cursor = after_cmd;
            }
        }
    }

    let mut source_first_line_indent_pt: Option<f64> = None;
    let mut source_paragraph_spacing_pt: Option<f64> = None;

    let mut sl_cursor = 0usize;
    while let Some(cmd_idx) = find_tex_command(&combined, sl_cursor, "\\setlength") {
        let after_cmd = cmd_idx + "\\setlength".len();
        let ws = skip_ascii_whitespace(&combined, after_cmd);
        let parsed_target = if combined.get(ws..).is_some_and(|s| s.starts_with('{')) {
            extract_braced_arg(&combined, ws)
        } else if let Some(rest) = combined.get(ws..) {
            if rest.starts_with("\\parindent")
                && is_command_boundary(&combined, ws + "\\parindent".len())
            {
                Some(("\\parindent".to_string(), ws + "\\parindent".len()))
            } else if rest.starts_with("\\parskip")
                && is_command_boundary(&combined, ws + "\\parskip".len())
            {
                Some(("\\parskip".to_string(), ws + "\\parskip".len()))
            } else {
                None
            }
        } else {
            None
        };

        if let Some((target, after_target)) = parsed_target {
            if let Some((len_raw, after_len)) = extract_braced_arg(&combined, after_target) {
                if let Some(pt) = parse_length_to_pt(&len_raw) {
                    match target.trim() {
                        "\\parindent" => source_first_line_indent_pt = Some(pt),
                        "\\parskip" => source_paragraph_spacing_pt = Some(pt),
                        _ => {}
                    }
                }
                sl_cursor = after_len;
                continue;
            }
        }
        sl_cursor = after_cmd;
    }

    let has_parskip = collect_referenced_packages(&combined)
        .iter()
        .any(|pkg| pkg == "parskip");
    if has_parskip {
        source_first_line_indent_pt = source_first_line_indent_pt.or(Some(0.0));
        source_paragraph_spacing_pt = source_paragraph_spacing_pt.or(Some(6.0));
    }

    let mut has_explicit_references_heading = false;
    for cmd in ["\\section", "\\chapter"] {
        let mut h_cursor = 0usize;
        while let Some(cmd_idx) = find_tex_command(&combined, h_cursor, cmd) {
            let mut after = cmd_idx + cmd.len();
            let ws = skip_ascii_whitespace(&combined, after);
            if combined.get(ws..).is_some_and(|s| s.starts_with('*')) {
                after = ws + 1;
            }
            if let Some((_, after_opt)) = extract_optional_bracket_arg(&combined, after) {
                after = after_opt;
            }
            if let Some((title, after_arg)) = extract_braced_arg(&combined, after) {
                if is_references_heading_title(&title) {
                    has_explicit_references_heading = true;
                    break;
                }
                h_cursor = after_arg;
            } else {
                h_cursor = after;
            }
        }
        if has_explicit_references_heading {
            break;
        }
    }

    (
        source_justify,
        source_line_spacing_multiple,
        source_first_line_indent_pt,
        source_paragraph_spacing_pt,
        has_explicit_references_heading,
    )
}

fn find_env_tag(src: &str, from: usize, cmd: &str, env_name: &str) -> Option<(usize, usize)> {
    let mut cursor = from;
    while let Some(cmd_idx) = find_tex_command(src, cursor, cmd) {
        let after_cmd = cmd_idx + cmd.len();
        if let Some((arg, after_arg)) = extract_braced_arg(src, after_cmd) {
            if arg.trim() == env_name {
                return Some((cmd_idx, after_arg));
            }
        }
        cursor = after_cmd;
    }
    None
}

fn is_fullonly_excluded(stripped_main: &str) -> bool {
    let mut events: Vec<(usize, bool)> = Vec::new();
    for (cmd, excluded) in [("\\excludecomment", true), ("\\includecomment", false)] {
        let mut cursor = 0usize;
        while let Some(cmd_idx) = find_tex_command(stripped_main, cursor, cmd) {
            let after_cmd = cmd_idx + cmd.len();
            if let Some((arg, after_arg)) = extract_braced_arg(stripped_main, after_cmd) {
                if arg.trim() == "fullonly" {
                    events.push((cmd_idx, excluded));
                }
                cursor = after_arg;
            } else {
                cursor = after_cmd;
            }
        }
    }
    events.sort_by_key(|(pos, _)| *pos);
    events.last().map_or(false, |(_, excluded)| *excluded)
}

fn apply_fullonly(src: &str, excluded: bool) -> String {
    let mut out = String::with_capacity(src.len());
    let mut cursor = 0usize;

    while let Some((begin_start, begin_end)) = find_env_tag(src, cursor, "\\begin", "fullonly") {
        out.push_str(&src[cursor..begin_start]);
        if let Some((end_start, end_end)) = find_env_tag(src, begin_end, "\\end", "fullonly") {
            if !excluded {
                out.push_str(&src[begin_end..end_start]);
            }
            cursor = end_end;
        } else {
            if !excluded {
                out.push_str(&src[begin_end..]);
            }
            cursor = src.len();
            break;
        }
    }
    out.push_str(&src[cursor..]);

    if excluded {
        return out;
    }

    // Remove any stray unmatched \begin{fullonly} / \end{fullonly} tags if included.
    let mut cleaned = String::with_capacity(out.len());
    let mut c2 = 0usize;
    while let Some((tag_start, tag_end)) = find_env_tag(&out, c2, "\\end", "fullonly") {
        cleaned.push_str(&out[c2..tag_start]);
        c2 = tag_end;
    }
    cleaned.push_str(&out[c2..]);
    cleaned
}

fn resolve_photo_rel_path(staging_dir: &Path, raw_name: &str) -> Option<String> {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut candidates = Vec::with_capacity(1 + PHOTO_EXTENSIONS.len());
    candidates.push(trimmed.to_string());
    for ext in PHOTO_EXTENSIONS {
        candidates.push(format!("{trimmed}{ext}"));
    }

    for cand in candidates {
        let Some(rel_path) = validate_safe_rel_str(&cand) else {
            continue;
        };
        if resolve_confined_existing_file(staging_dir, &rel_path).is_some() {
            let rel_posix = rel_path
                .components()
                .filter_map(|c| match c {
                    Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("/");
            if !rel_posix.is_empty() {
                return Some(rel_posix);
            }
        }
    }

    None
}

fn find_photo_path(effective_main: &str, staging_dir: &Path) -> Option<String> {
    let mut cursor = 0usize;
    while let Some(cmd_idx) = find_tex_command(effective_main, cursor, "\\photo") {
        let mut after = cmd_idx + "\\photo".len();
        if let Some((_, after_opt)) = extract_optional_bracket_arg(effective_main, after) {
            after = after_opt;
        }
        if let Some((img_name, after_img)) = extract_braced_arg(effective_main, after) {
            if let Some(resolved) = resolve_photo_rel_path(staging_dir, &img_name) {
                return Some(resolved);
            }
            cursor = after_img;
        } else {
            cursor = after;
        }
    }
    None
}

fn extract_leftheader_inner(effective_main: &str) -> Option<String> {
    let mut cursor = 0usize;
    while let Some(cmd_idx) = find_tex_command(effective_main, cursor, "\\leftheader") {
        let after_cmd = cmd_idx + "\\leftheader".len();
        if let Some((inner, _)) = extract_braced_arg(effective_main, after_cmd) {
            return Some(inner);
        }
        cursor = after_cmd;
    }
    None
}

const NO_ARG_FORMATTING_MACROS: &[&str] = &[
    "Huge",
    "huge",
    "LARGE",
    "Large",
    "large",
    "normalsize",
    "small",
    "footnotesize",
    "scriptsize",
    "tiny",
    "bfseries",
    "mdseries",
    "sffamily",
    "rmfamily",
    "ttfamily",
    "scshape",
    "itshape",
    "slshape",
    "upshape",
    "normalfont",
    "raggedright",
    "raggedleft",
    "centering",
    "noindent",
    "hfill",
    "vfill",
    "par",
    "newline",
];

const UNWRAP_ONE_ARG_MACROS: &[&str] = &[
    "textbf", "textit", "textsf", "textrm", "texttt", "textsc", "emph", "mbox", "makebox",
];

fn clean_header_name_fragment(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;

    while i < src.len() {
        let rest = &src[i..];
        if rest.starts_with("\\\\") {
            let mut next = i + 2;
            if rest.get(2..).map_or(false, |s| s.starts_with('*')) {
                next += 1;
            }
            if let Some((_, after_opt)) = extract_optional_bracket_arg(src, next) {
                next = after_opt;
            }
            out.push(' ');
            i = next;
            continue;
        }

        if rest.starts_with('{') {
            if let Some((inner, after)) = extract_braced_arg(src, i) {
                out.push(' ');
                out.push_str(&clean_header_name_fragment(&inner));
                out.push(' ');
                i = after;
                continue;
            }
        }

        if rest.starts_with('\\') {
            let mut cmd_end = i + 1;
            for (off, ch) in src[i + 1..].char_indices() {
                if ch.is_ascii_alphabetic() {
                    cmd_end = i + 1 + off + ch.len_utf8();
                } else {
                    break;
                }
            }

            if cmd_end > i + 1 {
                let cmd_name = &src[i + 1..cmd_end];
                if cmd_name == "color" {
                    let mut after = cmd_end;
                    if let Some((_, after_opt)) = extract_optional_bracket_arg(src, after) {
                        after = after_opt;
                    }
                    if let Some((_, after_arg)) = extract_braced_arg(src, after) {
                        i = after_arg;
                        continue;
                    }
                } else if cmd_name == "textcolor" {
                    let mut after = cmd_end;
                    if let Some((_, after_opt)) = extract_optional_bracket_arg(src, after) {
                        after = after_opt;
                    }
                    if let Some((_, after_col)) = extract_braced_arg(src, after) {
                        if let Some((text, after_text)) = extract_braced_arg(src, after_col) {
                            out.push(' ');
                            out.push_str(&clean_header_name_fragment(&text));
                            out.push(' ');
                            i = after_text;
                            continue;
                        }
                    }
                } else if UNWRAP_ONE_ARG_MACROS.contains(&cmd_name) {
                    if let Some((inner, after_arg)) = extract_braced_arg(src, cmd_end) {
                        out.push(' ');
                        out.push_str(&clean_header_name_fragment(&inner));
                        out.push(' ');
                        i = after_arg;
                        continue;
                    }
                } else if NO_ARG_FORMATTING_MACROS.contains(&cmd_name) {
                    out.push(' ');
                    i = cmd_end;
                    continue;
                }
            }
        }

        let ch = rest.chars().next().expect("non-empty slice");
        out.push(ch);
        i += ch.len_utf8();
    }

    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

const ES_WORDS: &[&str] = &[
    "el",
    "la",
    "los",
    "las",
    "de",
    "del",
    "en",
    "con",
    "para",
    "por",
    "una",
    "sus",
    "investigación",
    "educación",
    "experiencia",
    "habilidades",
    "ingeniería",
    "universidad",
    "docencia",
    "publicaciones",
];
const EN_WORDS: &[&str] = &[
    "the",
    "and",
    "of",
    "to",
    "in",
    "for",
    "with",
    "from",
    "research",
    "education",
    "experience",
    "skills",
    "university",
    "engineering",
];
const PT_WORDS: &[&str] = &[
    "da",
    "do",
    "dos",
    "das",
    "com",
    "para",
    "em",
    "pesquisa",
    "educação",
    "engenharia",
    "universidade",
];
const FR_WORDS: &[&str] = &[
    "le",
    "la",
    "les",
    "des",
    "dans",
    "avec",
    "pour",
    "recherche",
    "université",
];
const DE_WORDS: &[&str] = &[
    "der",
    "die",
    "das",
    "und",
    "mit",
    "für",
    "forschung",
    "universität",
];

fn map_latex_language_option(opt: &str) -> Option<&'static str> {
    match opt.trim().to_ascii_lowercase().as_str() {
        "spanish" | "espanol" | "español" | "castellano" | "es" => Some("es-ES"),
        "portuguese" | "portuges" | "brazil" | "brazilian" | "pt" => Some("pt-BR"),
        "french" | "francais" | "français" | "frenchb" | "acadian" | "canadien" | "fr" => {
            Some("fr-FR")
        }
        "german" | "ngerman" | "austrian" | "naustrian" | "de" => Some("de-DE"),
        "english" | "american" | "usenglish" | "british" | "ukenglish" | "en" => Some("en-US"),
        _ => None,
    }
}

fn detect_explicit_babel_or_class_language(stripped_main: &str) -> Option<&'static str> {
    let mut cursor = 0usize;
    let mut babel_lang: Option<&'static str> = None;
    while let Some(cmd_idx) = find_tex_command(stripped_main, cursor, "\\usepackage") {
        let mut after = cmd_idx + "\\usepackage".len();
        let opt = extract_optional_bracket_arg(stripped_main, after).map(|(o, end)| {
            after = end;
            o
        });
        if let Some((pkg, after_pkg)) = extract_braced_arg(stripped_main, after) {
            let has_babel = pkg.split(',').any(|p| p.trim() == "babel");
            if has_babel {
                if let Some(opt_str) = opt {
                    for item in opt_str.split(',') {
                        if let Some(mapped) = map_latex_language_option(item) {
                            babel_lang = Some(mapped);
                        }
                    }
                }
            }
            cursor = after_pkg;
        } else {
            cursor = after;
        }
    }
    if babel_lang.is_some() {
        return babel_lang;
    }

    let mut cursor = 0usize;
    while let Some(cmd_idx) = find_tex_command(stripped_main, cursor, "\\documentclass") {
        let after = cmd_idx + "\\documentclass".len();
        if let Some((opt_str, _)) = extract_optional_bracket_arg(stripped_main, after) {
            let mut class_lang: Option<&'static str> = None;
            for item in opt_str.split(',') {
                if let Some(mapped) = map_latex_language_option(item) {
                    class_lang = Some(mapped);
                }
            }
            if class_lang.is_some() {
                return class_lang;
            }
        }
        cursor = after;
    }
    None
}

fn collect_tex_sample_files(
    src: &str,
    staging_dir: &Path,
    visited: &mut HashSet<PathBuf>,
    out: &mut String,
) {
    for cmd in ["\\makerubric", "\\input", "\\include"] {
        let mut cursor = 0usize;
        while let Some(cmd_idx) = find_tex_command(src, cursor, cmd) {
            let after_cmd = cmd_idx + cmd.len();
            if let Some((name, after_arg)) = extract_braced_arg(src, after_cmd) {
                if let Some(path) = resolve_tex_file_in_staging(staging_dir, &name) {
                    if visited.insert(path.clone()) {
                        if let Ok(raw) = std::fs::read_to_string(&path) {
                            let stripped = strip_tex_comments(&raw);
                            out.push('\n');
                            out.push_str(&stripped);
                            collect_tex_sample_files(&stripped, staging_dir, visited, out);
                        }
                    }
                }
                cursor = after_arg;
            } else {
                cursor = after_cmd;
            }
        }
    }
}

fn clean_tex_sample_for_language_scoring(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;
    while i < src.len() {
        let rest = &src[i..];
        if rest.starts_with('\\') {
            let mut cmd_end = i + 1;
            for (off, ch) in src[i + 1..].char_indices() {
                if ch.is_ascii_alphabetic() {
                    cmd_end = i + 1 + off + ch.len_utf8();
                } else {
                    break;
                }
            }
            if cmd_end > i + 1 {
                let cmd_name = &src[i + 1..cmd_end];
                if cmd_name == "href" {
                    if let Some((_, after_url)) = extract_braced_arg(src, cmd_end) {
                        if let Some((label, after_label)) = extract_braced_arg(src, after_url) {
                            out.push(' ');
                            out.push_str(&clean_tex_sample_for_language_scoring(&label));
                            out.push(' ');
                            i = after_label;
                            continue;
                        }
                    }
                } else if matches!(
                    cmd_name,
                    "url"
                        | "includegraphics"
                        | "addbibresource"
                        | "bibliography"
                        | "usepackage"
                        | "RequirePackage"
                        | "documentclass"
                        | "begin"
                        | "end"
                        | "prefix"
                        | "makerubric"
                        | "input"
                        | "include"
                        | "color"
                        | "simpleicon"
                ) {
                    let mut after = cmd_end;
                    if let Some((_, after_opt)) = extract_optional_bracket_arg(src, after) {
                        after = after_opt;
                    }
                    if let Some((_, after_arg)) = extract_braced_arg(src, after) {
                        out.push(' ');
                        i = after_arg;
                        continue;
                    }
                } else if cmd_name == "definecolor" {
                    let mut after = cmd_end;
                    for _ in 0..3 {
                        if let Some((_, next)) = extract_braced_arg(src, after) {
                            after = next;
                        }
                    }
                    out.push(' ');
                    i = after;
                    continue;
                }
                out.push(' ');
                i = cmd_end;
                continue;
            }
            // Non-alphabetic escape (e.g. \', \&, \\) -> space
            let mut next = i + 1;
            if let Some(ch) = src[next..].chars().next() {
                next += ch.len_utf8();
            }
            out.push(' ');
            i = next;
            continue;
        }
        let ch = rest.chars().next().expect("non-empty slice");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn extract_leftheader_sample_text(stripped_main: &str) -> String {
    let Some(inner) = extract_leftheader_inner(stripped_main) else {
        return String::new();
    };
    let mut parts = Vec::new();
    let mut first_makefield_idx: Option<usize> = None;
    let mut cursor = 0usize;
    while let Some(cmd_idx) = find_tex_command(&inner, cursor, "\\makefield") {
        let after_cmd = cmd_idx + "\\makefield".len();
        if let Some((_, after_icon)) = extract_braced_arg(&inner, after_cmd) {
            if let Some((content, after_content)) = extract_braced_arg(&inner, after_icon) {
                if first_makefield_idx.is_none() {
                    first_makefield_idx = Some(cmd_idx);
                }
                parts.push(content);
                cursor = after_content;
                continue;
            }
        }
        cursor = after_cmd;
    }
    let leading = match first_makefield_idx {
        Some(idx) => &inner[..idx],
        None => &inner,
    };
    let mut combined = clean_header_name_fragment(leading);
    for p in parts {
        combined.push(' ');
        combined.push_str(&p);
    }
    combined
}

fn score_language_from_text(cleaned: &str) -> Option<&'static str> {
    let mut es_hits = 0usize;
    let mut en_hits = 0usize;
    let mut pt_hits = 0usize;
    let mut fr_hits = 0usize;
    let mut de_hits = 0usize;

    for raw_tok in cleaned.split_whitespace() {
        let lower = raw_tok.to_lowercase();
        if lower.contains('@')
            || lower.contains("://")
            || lower.contains(".com")
            || lower.contains(".org")
            || lower.contains(".net")
            || lower.contains(".edu")
            || lower.contains(".dev")
            || lower.contains(".io")
        {
            continue;
        }
        for word in lower.split(|c: char| !c.is_alphabetic()) {
            if word.is_empty() {
                continue;
            }
            if ES_WORDS.contains(&word) {
                es_hits += 1;
            }
            if EN_WORDS.contains(&word) {
                en_hits += 1;
            }
            if PT_WORDS.contains(&word) {
                pt_hits += 1;
            }
            if FR_WORDS.contains(&word) {
                fr_hits += 1;
            }
            if DE_WORDS.contains(&word) {
                de_hits += 1;
            }
        }
    }

    let candidates = [
        (es_hits, "es-ES"),
        (pt_hits, "pt-BR"),
        (fr_hits, "fr-FR"),
        (de_hits, "de-DE"),
    ];
    if let Some(&(best_hits, best_lang)) = candidates.iter().max_by_key(|(hits, _)| *hits) {
        if best_hits >= 4 && (best_hits as f64) > (en_hits as f64) * 1.5 {
            return Some(best_lang);
        }
    }
    None
}

/// Detects the dominant document language (`"es-ES"`, `"pt-BR"`, `"fr-FR"`, `"de-DE"`, or `"en-US"`)
/// by scoring body and referenced rubric text, falling back to `babel`/`\documentclass` options.
pub fn detect_document_language(staging_dir: &Path, main_source: &str, extra_sample: &str) -> String {
    let stripped_main = strip_tex_comments(main_source);
    let mut sample = String::new();

    if let Some((_, begin_doc_end)) = find_env_tag(&stripped_main, 0, "\\begin", "document") {
        let after_begin = &stripped_main[begin_doc_end..];
        let body = match find_env_tag(after_begin, 0, "\\end", "document") {
            Some((end_doc_start, _)) => &after_begin[..end_doc_start],
            None => after_begin,
        };
        sample.push_str(body);
        let header_text = extract_leftheader_sample_text(&stripped_main);
        if !header_text.is_empty() {
            sample.push('\n');
            sample.push_str(&header_text);
        }
    } else {
        sample.push_str(&stripped_main);
    }

    let mut visited = HashSet::new();
    collect_tex_sample_files(&stripped_main, staging_dir, &mut visited, &mut sample);
    if !extra_sample.trim().is_empty() {
        sample.push('\n');
        sample.push_str(&strip_tex_comments(extra_sample));
    }

    let cleaned = clean_tex_sample_for_language_scoring(&sample);
    if let Some(best_lang) = score_language_from_text(&cleaned) {
        return best_lang.to_string();
    }

    if let Some(explicit) = detect_explicit_babel_or_class_language(&stripped_main) {
        return explicit.to_string();
    }

    "en-US".to_string()
}

struct IconStager<'a> {
    staging_dir: &'a Path,
    marker_hex: String,
    staged_files: HashMap<String, String>,
}

impl<'a> IconStager<'a> {
    fn new(staging_dir: &'a Path, marker_hex: String) -> Self {
        Self {
            staging_dir,
            marker_hex,
            staged_files: HashMap::new(),
        }
    }

    fn ensure_icon_for_macro(&mut self, icon_expr: &str) -> Result<String, String> {
        let icon_key = docx_assets::map_latex_icon_macro(icon_expr);
        self.ensure_icon_by_key(&icon_key)
    }

    fn ensure_icon_by_key(&mut self, icon_key: &str) -> Result<String, String> {
        if let Some(cached) = self.staged_files.get(icon_key) {
            return Ok(cached.clone());
        }

        let (effective_key, png_bytes) =
            match docx_assets::render_icon_png(icon_key, &self.marker_hex, 64) {
                Some(bytes) => (icon_key.to_string(), bytes),
                None => {
                    let fallback = docx_assets::render_icon_png("bullet", &self.marker_hex, 64)
                        .ok_or_else(|| {
                            "export.asset_failed: Failed rendering fallback bullet icon PNG."
                                .to_string()
                        })?;
                    ("bullet".to_string(), fallback)
                }
            };

        let safe_key: String = effective_key
            .replace(':', "_")
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let filename = format!("__sb_icon_{safe_key}.png");
        let target_path = self.staging_dir.join(&filename);
        std::fs::write(&target_path, png_bytes).map_err(|e| {
            format!(
                "export.io_failed: Failed writing staged icon PNG {}: {e}",
                target_path.display()
            )
        })?;

        self.staged_files
            .insert(icon_key.to_string(), filename.clone());
        Ok(filename)
    }
}

fn unwrap_texttt_macros(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut cursor = 0usize;
    while let Some(cmd_idx) = find_tex_command(src, cursor, "\\texttt") {
        out.push_str(&src[cursor..cmd_idx]);
        let after_cmd = cmd_idx + "\\texttt".len();
        if let Some((inner, after_arg)) = extract_braced_arg(src, after_cmd) {
            out.push_str(&unwrap_texttt_macros(&inner));
            cursor = after_arg;
        } else {
            out.push_str(&src[cmd_idx..after_cmd]);
            cursor = after_cmd;
        }
    }
    out.push_str(&src[cursor..]);
    out
}

fn gap_starts_new_contact_line(gap: &str) -> bool {
    if gap.contains("\\\\") || find_tex_command(gap, 0, "\\par").is_some() {
        return true;
    }
    let normalized = gap.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    if lines.len() >= 3 {
        for mid in &lines[1..lines.len() - 1] {
            if mid.trim().is_empty() {
                return true;
            }
        }
    }
    false
}

fn build_table_free_header_latex(
    leftheader_inner: Option<&str>,
    resolved_photo: Option<&str>,
    icon_stager: &mut IconStager<'_>,
) -> Result<(String, usize), String> {
    let mut paragraphs: Vec<String> = Vec::new();
    let mut contact_line_count = 0usize;

    if let Some(inner) = leftheader_inner {
        let mut first_makefield_idx: Option<usize> = None;
        let mut fields: Vec<(usize, usize, String, String)> = Vec::new();

        let mut cursor = 0usize;
        while let Some(cmd_idx) = find_tex_command(inner, cursor, "\\makefield") {
            let after_cmd = cmd_idx + "\\makefield".len();
            if let Some((icon, after_icon)) = extract_braced_arg(inner, after_cmd) {
                if let Some((content, after_content)) = extract_braced_arg(inner, after_icon) {
                    if first_makefield_idx.is_none() {
                        first_makefield_idx = Some(cmd_idx);
                    }
                    fields.push((cmd_idx, after_content, icon, content));
                    cursor = after_content;
                    continue;
                }
            }
            cursor = after_cmd;
        }

        let leading_raw = match first_makefield_idx {
            Some(idx) => &inner[..idx],
            None => inner,
        };
        let cleaned_name = clean_header_name_fragment(leading_raw);
        if !cleaned_name.is_empty() {
            if let Some(photo) = resolved_photo {
                paragraphs.push(format!(
                    "SCIENCEBATCHCVNAME:{cleaned_name} \\includegraphics[width=3.2cm]{{{photo}}}"
                ));
            } else {
                paragraphs.push(format!("SCIENCEBATCHCVNAME:{cleaned_name}"));
            }
        } else if let Some(photo) = resolved_photo {
            paragraphs.push(format!(
                "SCIENCEBATCHCVNAME:\\includegraphics[width=3.2cm]{{{photo}}}"
            ));
        }

        let mut contact_groups: Vec<Vec<String>> = Vec::new();
        let mut last_emitted_end: Option<usize> = None;
        for (cmd_idx, after_content, icon, content) in fields {
            let unwrapped = unwrap_texttt_macros(&content);
            let cleaned_content = unwrapped.split_whitespace().collect::<Vec<_>>().join(" ");
            if cleaned_content.is_empty() {
                continue;
            }
            let icon_file = icon_stager.ensure_icon_for_macro(&icon)?;
            let field_latex =
                format!("\\includegraphics[height=0.85em]{{{icon_file}}}\\ {cleaned_content}");

            let start_new_line = match last_emitted_end {
                None => true,
                Some(prev_end) => gap_starts_new_contact_line(&inner[prev_end..cmd_idx]),
            };
            if start_new_line {
                contact_groups.push(vec![field_latex]);
            } else if let Some(last_group) = contact_groups.last_mut() {
                last_group.push(field_latex);
            }
            last_emitted_end = Some(after_content);
        }

        contact_line_count = contact_groups.len();
        for group in contact_groups {
            paragraphs.push(format!(
                "SCIENCEBATCHCVCONTACT:{}",
                group.join(" SCIENCEBATCHHSPACE ")
            ));
        }
    } else if let Some(photo) = resolved_photo {
        paragraphs.push(format!(
            "SCIENCEBATCHCVNAME:\\includegraphics[width=3.2cm]{{{photo}}}"
        ));
    }

    if resolved_photo.is_some() && !paragraphs.is_empty() {
        paragraphs.push("SCIENCEBATCHHEADERCLEAR".to_string());
    }

    if paragraphs.is_empty() {
        Ok((String::new(), 0))
    } else {
        Ok((format!("{}\n\n", paragraphs.join("\n\n")), contact_line_count))
    }
}

fn body_has_makeheaders(body: &str) -> bool {
    find_tex_command(body, 0, "\\makeheaders").is_some()
}

fn replace_header_commands_in_body(body: &str, header_replacement: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut i = 0usize;

    while i < body.len() {
        if let Some(mh_idx) = find_tex_command(body, i, "\\makeheaders") {
            // Check if \leftheader or \photo appears before \makeheaders
            if let Some(lh_idx) = find_tex_command(body, i, "\\leftheader") {
                if lh_idx < mh_idx {
                    out.push_str(&body[i..lh_idx]);
                    let after_cmd = lh_idx + "\\leftheader".len();
                    i = extract_braced_arg(body, after_cmd).map_or(after_cmd, |(_, end)| end);
                    continue;
                }
            }
            if let Some(ph_idx) = find_tex_command(body, i, "\\photo") {
                if ph_idx < mh_idx {
                    out.push_str(&body[i..ph_idx]);
                    let mut after = ph_idx + "\\photo".len();
                    if let Some((_, after_opt)) = extract_optional_bracket_arg(body, after) {
                        after = after_opt;
                    }
                    i = extract_braced_arg(body, after).map_or(after, |(_, end)| end);
                    continue;
                }
            }

            out.push_str(&body[i..mh_idx]);
            out.push_str(header_replacement);
            let mut after = mh_idx + "\\makeheaders".len();
            if let Some((_, after_opt)) = extract_optional_bracket_arg(body, after) {
                after = after_opt;
            }
            i = after;
        } else if let Some(lh_idx) = find_tex_command(body, i, "\\leftheader") {
            out.push_str(&body[i..lh_idx]);
            let after_cmd = lh_idx + "\\leftheader".len();
            i = extract_braced_arg(body, after_cmd).map_or(after_cmd, |(_, end)| end);
        } else if let Some(ph_idx) = find_tex_command(body, i, "\\photo") {
            out.push_str(&body[i..ph_idx]);
            let mut after = ph_idx + "\\photo".len();
            if let Some((_, after_opt)) = extract_optional_bracket_arg(body, after) {
                after = after_opt;
            }
            i = extract_braced_arg(body, after).map_or(after, |(_, end)| end);
        } else {
            out.push_str(&body[i..]);
            break;
        }
    }

    out
}

fn strip_prefix_commands_tracking_empty(src: &str, last_prefix_empty: &mut bool) -> String {
    let mut out = String::with_capacity(src.len());
    let mut cursor = 0usize;
    while let Some(cmd_idx) = find_tex_command(src, cursor, "\\prefix") {
        out.push_str(&src[cursor..cmd_idx]);
        let after_cmd = cmd_idx + "\\prefix".len();
        if let Some((arg, after_arg)) = extract_braced_arg(src, after_cmd) {
            *last_prefix_empty = arg.trim().is_empty();
            cursor = after_arg;
        } else {
            out.push_str(&src[cmd_idx..after_cmd]);
            cursor = after_cmd;
        }
    }
    out.push_str(&src[cursor..]);
    out
}

fn strip_prefix_commands(src: &str) -> String {
    let mut unused = false;
    strip_prefix_commands_tracking_empty(src, &mut unused)
}

fn strip_bare_justifying_commands(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut cursor = 0usize;
    while let Some(cmd_idx) = find_tex_command(src, cursor, "\\justifying") {
        out.push_str(&src[cursor..cmd_idx]);
        cursor = skip_ascii_whitespace(src, cmd_idx + "\\justifying".len());
    }
    out.push_str(&src[cursor..]);
    out
}

fn resolve_tex_file_in_staging(staging_dir: &Path, raw_name: &str) -> Option<PathBuf> {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut candidates = Vec::new();
    if let Some(rel) = validate_safe_rel_str(trimmed) {
        candidates.push(rel);
    }
    if !trimmed.ends_with(".tex") {
        if let Some(rel_tex) = validate_safe_rel_str(&format!("{trimmed}.tex")) {
            candidates.push(rel_tex);
        }
    }

    for cand in candidates {
        if let Some(found) = resolve_confined_existing_file(staging_dir, &cand) {
            return Some(found);
        }
    }
    None
}

fn clean_rubric_key(raw_key: &str) -> String {
    let mut out = String::with_capacity(raw_key.len());
    let mut cursor = 0usize;
    while let Some(cmd_idx) = find_tex_command(raw_key, cursor, "\\hfill") {
        out.push_str(&raw_key[cursor..cmd_idx]);
        cursor = cmd_idx + "\\hfill".len();
    }
    out.push_str(&raw_key[cursor..]);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn replace_par_and_blank_lines(src: &str) -> String {
    // First replace \par tokens with a marker, then normalize blank lines.
    let mut with_par_replaced = String::with_capacity(src.len());
    let mut cursor = 0usize;
    while let Some(par_idx) = find_tex_command(src, cursor, "\\par") {
        with_par_replaced.push_str(&src[cursor..par_idx]);
        with_par_replaced.push_str(" \\newline ");
        let mut after = par_idx + "\\par".len();
        while let Some(ch) = src.get(after..).and_then(|s| s.chars().next()) {
            if ch == ' ' || ch == '\t' {
                after += ch.len_utf8();
            } else {
                break;
            }
        }
        cursor = after;
    }
    with_par_replaced.push_str(&src[cursor..]);

    // Replace blank lines (\n followed by optional horizontal whitespace and \n+) with \newline
    let normalized_newlines = with_par_replaced.replace("\r\n", "\n");
    let mut collapsed_lines = Vec::new();
    let mut current_para = Vec::new();
    for line in normalized_newlines.split('\n') {
        let trimmed_line = line.trim();
        if trimmed_line.is_empty() {
            if !current_para.is_empty() {
                collapsed_lines.push(current_para.join(" "));
                current_para.clear();
            }
        } else {
            current_para.push(trimmed_line.to_string());
        }
    }
    if !current_para.is_empty() {
        collapsed_lines.push(current_para.join(" "));
    }

    let joined = collapsed_lines.join(" \\newline ");
    // Collapse tabs/multiple spaces to single space
    joined.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn normalize_rubric_entry_body(raw_body: &str) -> String {
    let stripped_prefix = strip_prefix_commands(raw_body);
    let stripped = strip_bare_justifying_commands(&stripped_prefix);
    let trimmed = stripped.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    replace_par_and_blank_lines(trimmed)
}

enum RubricToken {
    Subrubric(String),
    Entry { key: String, body: String },
}

fn next_rubric_marker(src: &str, from: usize) -> Option<(usize, bool)> {
    // Returns (byte_index, is_subrubric) at brace_depth == 0
    let mut i = from;
    let mut brace_depth = 0usize;
    let mut backslashes = 0usize;

    while i < src.len() {
        let ch = src[i..].chars().next()?;
        if ch == '\\' {
            if backslashes % 2 == 0 && brace_depth == 0 {
                let after_sub = i + "\\subrubric".len();
                if src[i..].starts_with("\\subrubric") && is_command_boundary(src, after_sub) {
                    return Some((i, true));
                }
                let after_entry = i + "\\entry".len();
                if src[i..].starts_with("\\entry")
                    && (src.get(after_entry..).map_or(false, |s| s.starts_with('*'))
                        || is_command_boundary(src, after_entry))
                {
                    return Some((i, false));
                }
            }
            backslashes += 1;
            i += 1;
            continue;
        }

        let escaped = backslashes % 2 == 1;
        backslashes = 0;
        if !escaped {
            if ch == '{' {
                brace_depth += 1;
            } else if ch == '}' && brace_depth > 0 {
                brace_depth -= 1;
            }
        }
        i += ch.len_utf8();
    }

    None
}

fn parse_rubric_tokens(rubric_body: &str) -> Vec<RubricToken> {
    let mut tokens = Vec::new();
    let mut cursor = 0usize;

    while let Some((marker_idx, is_subrubric)) = next_rubric_marker(rubric_body, cursor) {
        if is_subrubric {
            let after_cmd = marker_idx + "\\subrubric".len();
            if let Some((subtitle, after_arg)) = extract_braced_arg(rubric_body, after_cmd) {
                tokens.push(RubricToken::Subrubric(subtitle.trim().to_string()));
                cursor = after_arg;
            } else {
                cursor = after_cmd;
            }
        } else {
            let mut after_cmd = marker_idx + "\\entry".len();
            if rubric_body
                .get(after_cmd..)
                .map_or(false, |s| s.starts_with('*'))
            {
                after_cmd += 1;
            }
            let (raw_key, after_key) =
                match extract_optional_bracket_arg(rubric_body, after_cmd) {
                    Some((k, end)) => (k, end),
                    None => (String::new(), after_cmd),
                };

            let body_end = next_rubric_marker(rubric_body, after_key)
                .map_or(rubric_body.len(), |(idx, _)| idx);
            let raw_body = &rubric_body[after_key..body_end];
            tokens.push(RubricToken::Entry {
                key: clean_rubric_key(&raw_key),
                body: normalize_rubric_entry_body(raw_body),
            });
            cursor = body_end;
        }
    }

    tokens
}

fn normalize_rubric_content(
    src: &str,
    icon_stager: &mut IconStager<'_>,
) -> Result<String, String> {
    let mut out = String::with_capacity(src.len());
    let mut cursor = 0usize;
    let mut last_prefix_empty = false;

    while let Some((begin_start, begin_after_env)) =
        find_env_tag(src, cursor, "\\begin", "rubric")
    {
        let pre_chunk = strip_prefix_commands_tracking_empty(
            &src[cursor..begin_start],
            &mut last_prefix_empty,
        );
        out.push_str(&pre_chunk);

        let Some((title, body_start)) = extract_braced_arg(src, begin_after_env) else {
            out.push_str(&src[begin_start..begin_after_env]);
            cursor = begin_after_env;
            continue;
        };
        let (body_end, after_end) = match find_env_tag(src, body_start, "\\end", "rubric") {
            Some((es, ee)) => (es, ee),
            None => (src.len(), src.len()),
        };

        out.push_str(&format!(
            "\\section*{{{}}}\n\nSCIENCEBATCHSWISHBAR\n\n",
            title.trim()
        ));

        let tokens = parse_rubric_tokens(&src[body_start..body_end]);
        let max_key_chars = tokens
            .iter()
            .filter_map(|token| match token {
                RubricToken::Entry { key, .. } if !key.is_empty() => {
                    Some(clean_header_name_fragment(key).chars().count())
                }
                _ => None,
            })
            .max()
            .unwrap_or(0);

        let entry_prefix = if last_prefix_empty {
            "SCIENCEBATCHCVENTRYNOICON:"
        } else if max_key_chars > 16 {
            "SCIENCEBATCHCVENTRYWIDE:"
        } else {
            "SCIENCEBATCHCVENTRY:"
        };
        let bookmark_icon_file = if !last_prefix_empty {
            Some(icon_stager.ensure_icon_by_key("bookmark")?)
        } else {
            None
        };

        for token in tokens {
            match token {
                RubricToken::Subrubric(sub) => {
                    out.push_str(&format!("\\subsection*{{{sub}}}\n\n"));
                }
                RubricToken::Entry { key, body } => {
                    if let Some(ref icon_file) = bookmark_icon_file {
                        out.push_str(&format!(
                            "{entry_prefix}{key} SCIENCEBATCHTAB \\includegraphics[height=0.82em]{{{icon_file}}} SCIENCEBATCHTAB {body}\n\n"
                        ));
                    } else {
                        out.push_str(&format!(
                            "{entry_prefix}{key} SCIENCEBATCHTAB {body}\n\n"
                        ));
                    }
                }
            }
        }
        cursor = after_end;
    }

    out.push_str(&strip_prefix_commands(&src[cursor..]));
    Ok(out)
}

fn normalize_makerubric_calls(
    body: &str,
    staging_dir: &Path,
    fullonly_excluded: bool,
    icon_stager: &mut IconStager<'_>,
) -> Result<String, String> {
    let mut out = String::with_capacity(body.len());
    let mut cursor = 0usize;

    while let Some(cmd_idx) = find_tex_command(body, cursor, "\\makerubric") {
        let after_cmd = cmd_idx + "\\makerubric".len();
        if let Some((name, after_arg)) = extract_braced_arg(body, after_cmd) {
            if let Some(rubric_path) = resolve_tex_file_in_staging(staging_dir, &name) {
                let raw = std::fs::read_to_string(&rubric_path).map_err(|e| {
                    format!(
                        "export.io_failed: Failed reading staged rubric file {}: {e}",
                        rubric_path.display()
                    )
                })?;
                let stripped = strip_tex_comments(&raw);
                let filtered = apply_fullonly(&stripped, fullonly_excluded);
                let normalized = normalize_rubric_content(&filtered, icon_stager)?;
                std::fs::write(&rubric_path, normalized).map_err(|e| {
                    format!(
                        "export.io_failed: Failed writing normalized rubric file {}: {e}",
                        rubric_path.display()
                    )
                })?;

                out.push_str(&body[cursor..cmd_idx]);
                out.push_str(&format!("\\input{{{}}}", name.trim()));
                cursor = after_arg;
                continue;
            }
            out.push_str(&body[cursor..after_arg]);
            cursor = after_arg;
        } else {
            out.push_str(&body[cursor..after_cmd]);
            cursor = after_cmd;
        }
    }

    out.push_str(&body[cursor..]);
    Ok(out)
}

fn find_next_fragment_command(src: &str, from: usize) -> Option<(usize, &'static str)> {
    let candidates = [
        "\\prefix",
        "\\makerubrichead",
        "\\printbibliography",
        "\\input",
        "\\include",
        "\\justifying",
    ];
    let mut earliest: Option<(usize, &'static str)> = None;
    for cmd in candidates {
        if let Some(idx) = find_tex_command(src, from, cmd) {
            if earliest.map_or(true, |(best_idx, _)| idx < best_idx) {
                earliest = Some((idx, cmd));
            }
        }
    }
    earliest
}

fn is_index_in_tex_comment(src: &str, idx: usize) -> bool {
    let line_start = src[..idx].rfind('\n').map_or(0, |pos| pos + 1);
    let prefix = &src[line_start..idx];
    let mut backslashes = 0usize;
    for ch in prefix.chars() {
        match ch {
            '\\' => backslashes += 1,
            '%' => {
                if backslashes % 2 == 0 {
                    return true;
                }
                backslashes = 0;
            }
            _ => backslashes = 0,
        }
    }
    false
}

fn find_env_tag_outside_comments(
    src: &str,
    from: usize,
    cmd: &str,
    env_name: &str,
) -> Option<(usize, usize)> {
    let mut cursor = from;
    while let Some((start, end)) = find_env_tag(src, cursor, cmd, env_name) {
        if !is_index_in_tex_comment(src, start) {
            return Some((start, end));
        }
        cursor = end;
    }
    None
}

fn skip_latex_definition_command(src: &str, cmd_end: usize) -> Option<usize> {
    let mut after = cmd_end;
    if src.get(after..).is_some_and(|s| s.starts_with('*')) {
        after += 1;
    }
    after = skip_ascii_whitespace(src, after);
    if let Some((_, after_name)) = extract_braced_arg(src, after) {
        after = after_name;
    } else if src.get(after..).is_some_and(|s| s.starts_with('\\')) {
        let mut tok_end = after + 1;
        for (off, ch) in src[after + 1..].char_indices() {
            if ch.is_ascii_alphabetic() {
                tok_end = after + 1 + off + ch.len_utf8();
            } else {
                if tok_end == after + 1 {
                    tok_end += ch.len_utf8();
                }
                break;
            }
        }
        after = tok_end;
    } else {
        return None;
    }

    for _ in 0..2 {
        if let Some((_, after_opt)) = extract_optional_bracket_arg(src, after) {
            after = after_opt;
        } else {
            break;
        }
    }

    let (_, after_body) = extract_braced_arg(src, after)?;
    Some(after_body)
}

fn rewrite_latex_icons_in_text(
    src: &str,
    icon_stager: &mut IconStager<'_>,
    rewrote_any: &mut bool,
) -> Result<String, String> {
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;

    while i < src.len() {
        let rest = &src[i..];

        if rest.starts_with("\\\\") || rest.starts_with("\\%") || rest.starts_with("\\{") || rest.starts_with("\\}") {
            out.push_str(&rest[..2]);
            i += 2;
            continue;
        }

        if rest.starts_with('%') {
            let line_end = rest.find('\n').map_or(src.len(), |off| i + off + 1);
            out.push_str(&src[i..line_end]);
            i = line_end;
            continue;
        }

        if rest.starts_with('\\') {
            let mut cmd_end = i + 1;
            for (off, ch) in src[i + 1..].char_indices() {
                if ch.is_ascii_alphabetic() {
                    cmd_end = i + 1 + off + ch.len_utf8();
                } else {
                    break;
                }
            }

            if cmd_end > i + 1 {
                let cmd_name = &src[i + 1..cmd_end];

                if matches!(
                    cmd_name,
                    "newcommand" | "renewcommand" | "providecommand" | "DeclareRobustCommand"
                ) {
                    if let Some(after_def) = skip_latex_definition_command(src, cmd_end) {
                        out.push_str(&src[i..after_def]);
                        i = after_def;
                        continue;
                    }
                }

                if cmd_name == "leftheader" {
                    if let Some((_, after_arg)) = extract_braced_arg(src, cmd_end) {
                        out.push_str(&src[i..after_arg]);
                        i = after_arg;
                        continue;
                    }
                }

                if cmd_name == "orcidlink" {
                    if let Some((id, after_arg)) = extract_braced_arg(src, cmd_end) {
                        let icon_file = icon_stager.ensure_icon_by_key("orcid")?;
                        let id_trimmed = id.trim();
                        out.push_str(&format!(
                            "\\includegraphics[height=0.85em]{{{icon_file}}}\\ \\href{{https://orcid.org/{id_trimmed}}}{{{id_trimmed}}}"
                        ));
                        *rewrote_any = true;
                        i = after_arg;
                        continue;
                    }
                }

                if cmd_name == "orcidicon" {
                    let icon_file = icon_stager.ensure_icon_by_key("orcid")?;
                    out.push_str(&format!("\\includegraphics[height=0.85em]{{{icon_file}}}"));
                    *rewrote_any = true;
                    i = cmd_end;
                    continue;
                }

                if cmd_name == "simpleicon" {
                    let mut after = cmd_end;
                    if let Some((_, after_opt)) = extract_optional_bracket_arg(src, after) {
                        after = after_opt;
                    }
                    if let Some((_, after_arg)) = extract_braced_arg(src, after) {
                        let icon_file = icon_stager.ensure_icon_for_macro(&src[i..after_arg])?;
                        out.push_str(&format!("\\includegraphics[height=0.85em]{{{icon_file}}}"));
                        *rewrote_any = true;
                        i = after_arg;
                        continue;
                    }
                }

                if cmd_name.starts_with("fa")
                    && cmd_name.len() > 2
                    && cmd_name[2..].starts_with(|c: char| c.is_ascii_uppercase())
                {
                    let mut fa_end = cmd_end;
                    for (off, ch) in src[cmd_end..].char_indices() {
                        if ch.is_ascii_alphanumeric() {
                            fa_end = cmd_end + off + ch.len_utf8();
                        } else {
                            break;
                        }
                    }
                    if src.get(fa_end..).is_some_and(|s| s.starts_with('*')) {
                        fa_end += 1;
                    }
                    if src.get(fa_end..).is_some_and(|s| s.starts_with('[')) {
                        if let Some((_, after_opt)) = extract_optional_bracket_arg(src, fa_end) {
                            if !src[fa_end..after_opt].contains('\n') {
                                fa_end = after_opt;
                            }
                        }
                    }
                    let icon_file = icon_stager.ensure_icon_for_macro(&src[i..fa_end])?;
                    out.push_str(&format!("\\includegraphics[height=0.85em]{{{icon_file}}}"));
                    *rewrote_any = true;
                    i = fa_end;
                    continue;
                }

                out.push_str(&src[i..cmd_end]);
                i = cmd_end;
                continue;
            }
        }

        let ch = rest.chars().next().expect("non-empty slice");
        out.push(ch);
        i += ch.len_utf8();
    }

    Ok(out)
}

fn try_rasterize_vector_file(
    staging_dir: &Path,
    abs_path: &Path,
    is_pdf: bool,
    fig_counter: &mut usize,
) -> Option<String> {
    let bytes = std::fs::read(abs_path).ok()?;
    let png_bytes = if is_pdf {
        docx_assets::render_pdf_first_page_to_png(&bytes, 2000).ok()?
    } else {
        docx_assets::render_svg_bytes_to_png(&bytes, 2000).ok()?
    };

    let next_num = *fig_counter + 1;
    let png_filename = format!("__sb_fig_{next_num}.png");
    let out_path = staging_dir.join(&png_filename);
    std::fs::write(&out_path, png_bytes).ok()?;
    *fig_counter = next_num;
    Some(png_filename)
}

fn path_to_posix_string(path: &Path) -> String {
    path.components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn staging_relative_posix(staging_dir: &Path, abs_file: &Path) -> Option<String> {
    if let (Ok(canon_root), Ok(canon_file)) = (staging_dir.canonicalize(), abs_file.canonicalize()) {
        if let Ok(rel) = canon_file.strip_prefix(&canon_root) {
            return Some(path_to_posix_string(rel));
        }
    }
    abs_file
        .strip_prefix(staging_dir)
        .ok()
        .map(path_to_posix_string)
}

fn extract_latex_graphics_paths(tex_source: &str) -> Vec<PathBuf> {
    let stripped = strip_tex_comments(tex_source);
    let mut paths = Vec::new();
    let mut cursor = 0usize;

    while let Some(cmd_idx) = find_tex_command(&stripped, cursor, "\\graphicspath") {
        let after_cmd = cmd_idx + "\\graphicspath".len();
        let Some((outer, after_outer)) = extract_braced_arg(&stripped, after_cmd) else {
            cursor = after_cmd;
            continue;
        };
        let mut inner_pos = 0usize;
        while inner_pos < outer.len() {
            inner_pos = skip_ascii_whitespace(&outer, inner_pos);
            if inner_pos >= outer.len() {
                break;
            }
            if outer[inner_pos..].starts_with('{') {
                if let Some((entry, next_pos)) = extract_braced_arg(&outer, inner_pos) {
                    let trimmed = entry.trim();
                    let norm = trimmed.replace('\\', "/");
                    let clean_dots = norm.trim_end_matches('/');
                    let candidate = if clean_dots == "." {
                        Some(PathBuf::new())
                    } else {
                        validate_safe_rel_str(trimmed)
                    };
                    if let Some(rel) = candidate {
                        if !paths.contains(&rel) {
                            paths.push(rel);
                        }
                    }
                    inner_pos = next_pos;
                    continue;
                }
            }
            let ch = outer[inner_pos..].chars().next().expect("non-empty slice");
            inner_pos += ch.len_utf8();
        }
        cursor = after_outer;
    }

    paths
}

fn try_match_latex_box_wrapper(src: &str, cmd_start: usize) -> Option<(String, usize)> {
    let rest = &src[cmd_start..];
    if rest.starts_with("\\resizebox") {
        let mut after = cmd_start + "\\resizebox".len();
        if src.get(after..).is_some_and(|s| s.starts_with('*')) {
            after += 1;
        } else if !is_command_boundary(src, after) {
            return None;
        }
        let (_, after_w) = extract_braced_arg_outside_comments(src, after)?;
        let (_, after_h) = extract_braced_arg_outside_comments(src, after_w)?;
        return extract_braced_arg_outside_comments(src, after_h);
    }
    if rest.starts_with("\\scalebox") && is_command_boundary(src, cmd_start + "\\scalebox".len()) {
        let (_, after_factor) =
            extract_braced_arg_outside_comments(src, cmd_start + "\\scalebox".len())?;
        let mut after = after_factor;
        if let Some((_, after_vfactor)) = extract_optional_bracket_arg(src, after) {
            after = after_vfactor;
        }
        return extract_braced_arg_outside_comments(src, after);
    }
    if rest.starts_with("\\adjustbox") && is_command_boundary(src, cmd_start + "\\adjustbox".len())
    {
        let (_, after_opts) =
            extract_braced_arg_outside_comments(src, cmd_start + "\\adjustbox".len())?;
        return extract_braced_arg_outside_comments(src, after_opts);
    }
    if rest.starts_with("\\makebox") && is_command_boundary(src, cmd_start + "\\makebox".len()) {
        let mut after = cmd_start + "\\makebox".len();
        for _ in 0..2 {
            if let Some((_, after_opt)) = extract_optional_bracket_arg(src, after) {
                after = after_opt;
            } else {
                break;
            }
        }
        return extract_braced_arg_outside_comments(src, after);
    }
    if rest.starts_with("\\fbox") && is_command_boundary(src, cmd_start + "\\fbox".len()) {
        return extract_braced_arg_outside_comments(src, cmd_start + "\\fbox".len());
    }
    None
}

fn unwrap_latex_box_wrappers(tex_source: &str) -> String {
    let mut out = String::with_capacity(tex_source.len());
    let mut i = 0usize;

    while i < tex_source.len() {
        let rest = &tex_source[i..];

        if rest.starts_with("\\\\") || rest.starts_with("\\%") {
            out.push_str(&rest[..2]);
            i += 2;
            continue;
        }

        if rest.starts_with('%') {
            let line_end = rest.find('\n').map_or(tex_source.len(), |off| i + off + 1);
            out.push_str(&tex_source[i..line_end]);
            i = line_end;
            continue;
        }

        if rest.starts_with('\\') {
            if let Some((body, after_wrapper)) = try_match_latex_box_wrapper(tex_source, i) {
                out.push_str(&unwrap_latex_box_wrappers(&body));
                i = after_wrapper;
                continue;
            }
        }

        let ch = rest.chars().next().expect("non-empty slice");
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn infer_custom_col_alignment(def: &str) -> char {
    if find_tex_command(def, 0, "\\centering").is_some() {
        return 'c';
    }
    if find_tex_command(def, 0, "\\raggedleft").is_some() {
        return 'r';
    }
    if find_tex_command(def, 0, "\\raggedright").is_some() {
        return 'l';
    }

    let mut i = 0usize;
    while i < def.len() {
        let rest = &def[i..];
        let ch = rest.chars().next().expect("non-empty slice");
        if matches!(ch, '>' | '<' | '@' | '!') {
            if let Some((_, after)) = extract_braced_arg(def, i + 1) {
                i = after;
                continue;
            }
        }
        if ch == '{' {
            if let Some((_, after)) = extract_braced_arg(def, i) {
                i = after;
                continue;
            }
        }
        if ch == '[' {
            if let Some((_, after)) = extract_optional_bracket_arg(def, i) {
                i = after;
                continue;
            }
        }
        match ch {
            'r' | 'R' | 'S' => return 'r',
            'c' | 'C' => return 'c',
            'l' | 'L' | 'p' | 'm' | 'b' | 'X' => return 'l',
            _ => {}
        }
        i += ch.len_utf8();
    }
    'l'
}

fn extract_custom_column_types(tex_source: &str) -> HashMap<char, char> {
    let stripped = strip_tex_comments(tex_source);
    let mut map = HashMap::new();
    let mut cursor = 0usize;

    while let Some(cmd_idx) = find_tex_command(&stripped, cursor, "\\newcolumntype") {
        let after_cmd = cmd_idx + "\\newcolumntype".len();
        let Some((name, mut after)) = extract_braced_arg(&stripped, after_cmd) else {
            cursor = after_cmd;
            continue;
        };
        if let Some((_, after_n)) = extract_optional_bracket_arg(&stripped, after) {
            after = after_n;
            if let Some((_, after_default)) = extract_optional_bracket_arg(&stripped, after) {
                after = after_default;
            }
        }
        let Some((def, after_def)) = extract_braced_arg(&stripped, after) else {
            cursor = after;
            continue;
        };

        let trimmed_name = name.trim();
        let mut chars = trimmed_name.chars();
        if let (Some(col_ch), None) = (chars.next(), chars.next()) {
            if col_ch.is_ascii_alphabetic() {
                map.insert(col_ch, infer_custom_col_alignment(&def));
            }
        }
        cursor = after_def;
    }

    map
}

fn simplify_colspec_into(
    spec: &str,
    custom_col_types: &HashMap<char, char>,
    depth: usize,
    out: &mut String,
) {
    let mut i = 0usize;
    while i < spec.len() {
        let ch = spec[i..].chars().next().expect("non-empty slice");
        if ch.is_ascii_whitespace() {
            i += ch.len_utf8();
            continue;
        }
        match ch {
            '*' => {
                if let Some((n_str, after_n)) = extract_braced_arg(spec, i + 1) {
                    if let Some((inner, after_inner)) = extract_braced_arg(spec, after_n) {
                        if depth < 8 {
                            if let Ok(count) = n_str.trim().parse::<usize>() {
                                let mut sub = String::new();
                                simplify_colspec_into(&inner, custom_col_types, depth + 1, &mut sub);
                                if !sub.is_empty() {
                                    for _ in 0..count.min(100) {
                                        out.push_str(&sub);
                                    }
                                }
                            }
                        }
                        i = after_inner;
                        continue;
                    }
                }
                i += 1;
            }
            '>' | '<' | '@' | '!' => {
                if let Some((_, after_arg)) = extract_braced_arg(spec, i + 1) {
                    i = after_arg;
                    continue;
                }
                i += 1;
            }
            'l' | 'c' | 'r' | '|' => {
                out.push(ch);
                i += 1;
            }
            'p' | 'm' | 'b' => {
                if let Some((width_arg, after_w)) = extract_braced_arg(spec, i + 1) {
                    out.push_str("p{");
                    out.push_str(width_arg.trim());
                    out.push('}');
                    i = after_w;
                } else if let Some(&mapped) = custom_col_types.get(&ch) {
                    out.push(mapped);
                    i += 1;
                } else {
                    i += 1;
                }
            }
            _ if custom_col_types.contains_key(&ch) => {
                out.push(custom_col_types[&ch]);
                i += ch.len_utf8();
                while let Some((_, after_arg)) = extract_braced_arg(spec, i) {
                    i = after_arg;
                }
            }
            'X' => {
                out.push('l');
                i += 1;
            }
            'S' => {
                let mut next_i = i + 1;
                if let Some((_, after_opt)) = extract_optional_bracket_arg(spec, next_i) {
                    next_i = after_opt;
                }
                out.push('r');
                i = next_i;
            }
            _ => {
                i += ch.len_utf8();
            }
        }
    }
}

fn simplify_latex_table_colspec(
    raw_colspec: &str,
    custom_col_types: &HashMap<char, char>,
) -> Option<String> {
    let mut simplified = String::with_capacity(raw_colspec.len());
    simplify_colspec_into(raw_colspec, custom_col_types, 0, &mut simplified);
    if simplified.is_empty() || !simplified.chars().any(|c| matches!(c, 'l' | 'c' | 'r' | 'p')) {
        return None;
    }
    Some(simplified)
}

fn normalize_latex_table_colspecs(
    tex_source: &str,
    custom_col_types: &HashMap<char, char>,
) -> String {
    let mut out = String::with_capacity(tex_source.len());
    let mut i = 0usize;

    while i < tex_source.len() {
        let rest = &tex_source[i..];

        if rest.starts_with("\\\\") || rest.starts_with("\\%") {
            out.push_str(&rest[..2]);
            i += 2;
            continue;
        }

        if rest.starts_with('%') {
            let line_end = rest.find('\n').map_or(tex_source.len(), |off| i + off + 1);
            out.push_str(&tex_source[i..line_end]);
            i = line_end;
            continue;
        }

        if rest.starts_with("\\begin") && is_command_boundary(tex_source, i + "\\begin".len()) {
            if let Some((env_name, after_env)) =
                extract_braced_arg_outside_comments(tex_source, i + "\\begin".len())
            {
                let env_trimmed = env_name.trim();
                let colspec_start = match env_trimmed {
                    "tabular" | "longtable" => {
                        let mut after = after_env;
                        if let Some((_, after_opt)) =
                            extract_optional_bracket_arg(tex_source, after)
                        {
                            after = after_opt;
                        }
                        Some(after)
                    }
                    "tabularx" | "tabular*" => {
                        if let Some((_, after_width)) =
                            extract_braced_arg_outside_comments(tex_source, after_env)
                        {
                            let mut after = after_width;
                            if let Some((_, after_opt)) =
                                extract_optional_bracket_arg(tex_source, after)
                            {
                                after = after_opt;
                            }
                            Some(after)
                        } else {
                            None
                        }
                    }
                    _ => None,
                };

                if let Some(after_prefix) = colspec_start {
                    let open_idx = skip_ascii_whitespace(tex_source, after_prefix);
                    if let Some((colspec, after_colspec)) =
                        extract_braced_arg_outside_comments(tex_source, open_idx)
                    {
                        if let Some(simplified) =
                            simplify_latex_table_colspec(&colspec, custom_col_types)
                        {
                            if simplified != colspec {
                                out.push_str(&tex_source[i..open_idx]);
                                out.push('{');
                                out.push_str(&simplified);
                                out.push('}');
                                i = after_colspec;
                                continue;
                            }
                        }
                    }
                }
            }
        }

        let ch = rest.chars().next().expect("non-empty slice");
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn resolve_latex_asset_in_candidates(
    staging_dir: &Path,
    base_dir: &Path,
    graphics_paths: &[PathBuf],
    rel: &Path,
) -> Option<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut push_root = |root: PathBuf| {
        if !roots.contains(&root) {
            roots.push(root);
        }
    };

    push_root(base_dir.to_path_buf());
    push_root(staging_dir.to_path_buf());
    for gpath in graphics_paths {
        if gpath.as_os_str().is_empty() {
            push_root(base_dir.to_path_buf());
            push_root(staging_dir.to_path_buf());
        } else {
            push_root(base_dir.join(gpath));
            push_root(staging_dir.join(gpath));
        }
    }

    let canon_staging = staging_dir.canonicalize().ok();
    for root in roots {
        if let Some(found) = resolve_confined_existing_file(&root, rel) {
            if let Some(ref canon_stage) = canon_staging {
                if let Ok(canon_found) = found.canonicalize() {
                    if canon_found.starts_with(canon_stage) {
                        return Some(canon_found);
                    }
                    continue;
                }
            }
            if found.starts_with(staging_dir) {
                return Some(found);
            }
        }
    }

    None
}

fn try_rasterize_latex_figure_target(
    staging_dir: &Path,
    base_dir: &Path,
    graphics_paths: &[PathBuf],
    raw_target: &str,
    fig_counter: &mut usize,
) -> Option<String> {
    let trimmed = raw_target.trim();
    if trimmed.is_empty() || trimmed.contains("://") {
        return None;
    }
    let normalized_slashes = trimmed.replace('\\', "/");
    let file_name_part = Path::new(&normalized_slashes)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(trimmed);
    if file_name_part.starts_with("__sb_icon_")
        || file_name_part.starts_with("__sb_swish_bar")
        || file_name_part.starts_with("__sb_fig_")
    {
        return None;
    }

    let lower = normalized_slashes.to_ascii_lowercase();
    if lower.ends_with(".pdf") || lower.ends_with(".svg") {
        let rel = validate_safe_rel_str(trimmed)?;
        let abs = resolve_latex_asset_in_candidates(staging_dir, base_dir, graphics_paths, &rel)?;
        return try_rasterize_vector_file(staging_dir, &abs, lower.ends_with(".pdf"), fig_counter);
    }

    if lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".gif")
        || lower.ends_with(".webp")
    {
        let rel = validate_safe_rel_str(trimmed)?;
        let abs = resolve_latex_asset_in_candidates(staging_dir, base_dir, graphics_paths, &rel)?;
        let posix = staging_relative_posix(staging_dir, &abs)?;
        if posix != raw_target {
            return Some(posix);
        }
        return None;
    }

    if Path::new(&normalized_slashes).extension().is_none() {
        for ext in [".png", ".jpg", ".jpeg", ".gif", ".PNG", ".JPG", ".JPEG", ".GIF"] {
            if let Some(rel) = validate_safe_rel_str(&format!("{trimmed}{ext}")) {
                if let Some(abs) =
                    resolve_latex_asset_in_candidates(staging_dir, base_dir, graphics_paths, &rel)
                {
                    let posix = staging_relative_posix(staging_dir, &abs)?;
                    if posix != raw_target {
                        return Some(posix);
                    }
                    return None;
                }
            }
        }
        for (ext, pdf) in [(".pdf", true), (".svg", false), (".PDF", true), (".SVG", false)] {
            if let Some(rel) = validate_safe_rel_str(&format!("{trimmed}{ext}")) {
                if let Some(abs) =
                    resolve_latex_asset_in_candidates(staging_dir, base_dir, graphics_paths, &rel)
                {
                    return try_rasterize_vector_file(staging_dir, &abs, pdf, fig_counter);
                }
            }
        }
    }

    None
}

/// Rasterizes `.pdf` and `.svg` `\includegraphics` targets confined inside `staging_dir`
/// into `__sb_fig_<n>.png` and normalizes resolved raster paths to staging-relative POSIX paths.
fn rasterize_latex_vector_figures(
    staging_dir: &Path,
    base_dir: &Path,
    graphics_paths: &[PathBuf],
    tex_source: &str,
    fig_counter: &mut usize,
) -> String {
    let mut out = String::with_capacity(tex_source.len());
    let mut i = 0usize;

    while i < tex_source.len() {
        let rest = &tex_source[i..];

        if rest.starts_with("\\\\") || rest.starts_with("\\%") {
            out.push_str(&rest[..2]);
            i += 2;
            continue;
        }

        if rest.starts_with('%') {
            let line_end = rest.find('\n').map_or(tex_source.len(), |off| i + off + 1);
            out.push_str(&tex_source[i..line_end]);
            i = line_end;
            continue;
        }

        let cmd = "\\includegraphics";
        if rest.starts_with(cmd) && is_command_boundary(tex_source, i + cmd.len()) {
            let mut after = i + cmd.len();
            if tex_source.get(after..).is_some_and(|s| s.starts_with('*')) {
                after += 1;
            }
            if let Some((_, after_opt)) = extract_optional_bracket_arg(tex_source, after) {
                after = after_opt;
            }
            let open_idx = skip_ascii_whitespace(tex_source, after);
            if let Some((target, after_arg)) = extract_braced_arg(tex_source, open_idx) {
                if let Some(resolved_target) = try_rasterize_latex_figure_target(
                    staging_dir,
                    base_dir,
                    graphics_paths,
                    &target,
                    fig_counter,
                ) {
                    out.push_str(&tex_source[i..open_idx]);
                    out.push('{');
                    out.push_str(&resolved_target);
                    out.push('}');
                    i = after_arg;
                    continue;
                }
            }
        }

        let ch = rest.chars().next().expect("non-empty slice");
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn starts_justifiable_paragraph(src: &str, after_ws: usize) -> bool {
    let Some(rest) = src.get(after_ws..) else {
        return false;
    };
    if rest.is_empty() || rest.starts_with('}') || rest.starts_with("\\\\") {
        return false;
    }
    if rest.starts_with('\\') {
        let mut cmd_end = after_ws + 1;
        for (off, ch) in src[after_ws + 1..].char_indices() {
            if ch.is_ascii_alphabetic() {
                cmd_end = after_ws + 1 + off + ch.len_utf8();
            } else {
                break;
            }
        }
        if cmd_end > after_ws + 1 {
            let cmd_name = &src[after_ws + 1..cmd_end];
            if cmd_name == "noindent" {
                let next_ws = skip_ascii_whitespace(src, cmd_end);
                return starts_justifiable_paragraph(src, next_ws);
            }
            return matches!(
                cmd_name,
                "textbf"
                    | "textit"
                    | "textsf"
                    | "textrm"
                    | "texttt"
                    | "textsc"
                    | "emph"
                    | "mbox"
                    | "href"
                    | "url"
                    | "cite"
                    | "textcolor"
                    | "underline"
                    | "uline"
            );
        }
        return false;
    }
    true
}

fn transform_tex_body_and_inputs(
    src: &str,
    staging_dir: &Path,
    graphics_paths: &[PathBuf],
    fullonly_excluded: bool,
    seen_printbibliography: &mut bool,
    visited_inputs: &mut HashSet<PathBuf>,
    icon_stager: &mut IconStager<'_>,
    rewrote_icons: &mut bool,
    fig_counter: &mut usize,
) -> Result<String, String> {
    let mut out = String::with_capacity(src.len());
    let mut cursor = 0usize;

    while let Some((cmd_idx, cmd)) = find_next_fragment_command(src, cursor) {
        out.push_str(&src[cursor..cmd_idx]);
        let after_cmd = cmd_idx + cmd.len();

        match cmd {
            "\\prefix" => {
                if let Some((_, after_arg)) = extract_braced_arg(src, after_cmd) {
                    cursor = after_arg;
                } else {
                    out.push_str(&src[cmd_idx..after_cmd]);
                    cursor = after_cmd;
                }
            }
            "\\makerubrichead" => {
                let mut after = after_cmd;
                if let Some((_, after_opt)) = extract_optional_bracket_arg(src, after) {
                    after = after_opt;
                }
                if let Some((title, after_arg)) = extract_braced_arg(src, after) {
                    out.push_str(&format!(
                        "\\section*{{{}}}\n\nSCIENCEBATCHSWISHBAR\n\n",
                        title.trim()
                    ));
                    cursor = after_arg;
                } else {
                    out.push_str(&src[cmd_idx..after_cmd]);
                    cursor = after_cmd;
                }
            }
            "\\justifying" => {
                let after_ws = skip_ascii_whitespace(src, after_cmd);
                if starts_justifiable_paragraph(src, after_ws) {
                    let trimmed_end = out.trim_end_matches([' ', '\t']);
                    if !trimmed_end.is_empty() && !trimmed_end.ends_with('{') {
                        if out.ends_with("\n\n") {
                            // already separated by blank line
                        } else if out.ends_with('\n') {
                            out.push('\n');
                        } else {
                            out.push_str("\n\n");
                        }
                    }
                    out.push_str("SCIENCEBATCHJUSTIFIED:");
                    cursor = after_ws;
                } else {
                    cursor = after_cmd;
                }
            }
            "\\printbibliography" => {
                let mut after = after_cmd;
                if let Some((_, after_opt)) = extract_optional_bracket_arg(src, after) {
                    after = after_opt;
                }
                if !*seen_printbibliography {
                    *seen_printbibliography = true;
                    out.push_str("\n\nSCIENCEBATCHREFSPLACEHOLDER\n\n");
                }
                cursor = after;
            }
            "\\input" | "\\include" => {
                if let Some((name, after_arg)) = extract_braced_arg(src, after_cmd) {
                    if let Some(input_path) = resolve_tex_file_in_staging(staging_dir, &name) {
                        if visited_inputs.insert(input_path.clone()) {
                            let raw = std::fs::read_to_string(&input_path).map_err(|e| {
                                format!(
                                    "export.io_failed: Failed reading staged input file {}: {e}",
                                    input_path.display()
                                )
                            })?;
                            let stripped = strip_tex_comments(&raw);
                            let filtered = apply_fullonly(&stripped, fullonly_excluded);
                            let with_icons =
                                rewrite_latex_icons_in_text(&filtered, icon_stager, rewrote_icons)?;
                            let transformed = transform_tex_body_and_inputs(
                                &with_icons,
                                staging_dir,
                                graphics_paths,
                                fullonly_excluded,
                                seen_printbibliography,
                                visited_inputs,
                                icon_stager,
                                rewrote_icons,
                                fig_counter,
                            )?;
                            let input_dir = input_path.parent().unwrap_or(staging_dir);
                            let final_input = rasterize_latex_vector_figures(
                                staging_dir,
                                input_dir,
                                graphics_paths,
                                &transformed,
                                fig_counter,
                            );
                            if final_input != raw {
                                std::fs::write(&input_path, final_input).map_err(|e| {
                                    format!(
                                        "export.io_failed: Failed writing transformed input file {}: {e}",
                                        input_path.display()
                                    )
                                })?;
                            }
                        }
                    }
                    out.push_str(&src[cmd_idx..after_arg]);
                    cursor = after_arg;
                } else {
                    out.push_str(&src[cmd_idx..after_cmd]);
                    cursor = after_cmd;
                }
            }
            _ => {
                out.push_str(&src[cmd_idx..after_cmd]);
                cursor = after_cmd;
            }
        }
    }

    out.push_str(&src[cursor..]);
    Ok(out)
}

fn resolve_tex_file_in_staging_or_base(
    staging_dir: &Path,
    base_dir: &Path,
    raw_name: &str,
) -> Option<PathBuf> {
    if base_dir != staging_dir {
        if let Some(found) = resolve_tex_file_in_staging(base_dir, raw_name) {
            if let (Ok(canon_stage), Ok(canon_found)) =
                (staging_dir.canonicalize(), found.canonicalize())
            {
                if canon_found.starts_with(&canon_stage) {
                    return Some(canon_found);
                }
            } else if found.starts_with(staging_dir) {
                return Some(found);
            }
        }
    }
    resolve_tex_file_in_staging(staging_dir, raw_name)
}

fn process_non_curve_tex_includes(
    src: &str,
    staging_dir: &Path,
    base_dir: &Path,
    graphics_paths: &[PathBuf],
    custom_col_types: &HashMap<char, char>,
    visited: &mut HashSet<PathBuf>,
    icon_stager: &mut IconStager<'_>,
    rewrote_icons: &mut bool,
    fig_counter: &mut usize,
) -> Result<(), String> {
    for cmd in ["\\input", "\\include", "\\makerubric"] {
        let mut cursor = 0usize;
        while let Some(cmd_idx) = find_tex_command(src, cursor, cmd) {
            let after_cmd = cmd_idx + cmd.len();
            if is_index_in_tex_comment(src, cmd_idx) {
                cursor = after_cmd;
                continue;
            }
            if let Some((name, after_arg)) = extract_braced_arg(src, after_cmd) {
                if let Some(input_path) =
                    resolve_tex_file_in_staging_or_base(staging_dir, base_dir, &name)
                {
                    if visited.insert(input_path.clone()) {
                        let raw = std::fs::read_to_string(&input_path).map_err(|e| {
                            format!(
                                "export.io_failed: Failed reading staged input file {}: {e}",
                                input_path.display()
                            )
                        })?;
                        let input_dir = input_path.parent().unwrap_or(staging_dir);
                        let with_icons =
                            rewrite_latex_icons_in_text(&raw, icon_stager, rewrote_icons)?;
                        let unwrapped = unwrap_latex_box_wrappers(&with_icons);
                        let normalized_tables =
                            normalize_latex_table_colspecs(&unwrapped, custom_col_types);
                        let with_figs = rasterize_latex_vector_figures(
                            staging_dir,
                            input_dir,
                            graphics_paths,
                            &normalized_tables,
                            fig_counter,
                        );
                        if with_figs != raw {
                            std::fs::write(&input_path, &with_figs).map_err(|e| {
                                format!(
                                    "export.io_failed: Failed writing transformed input file {}: {e}",
                                    input_path.display()
                                )
                            })?;
                        }
                        process_non_curve_tex_includes(
                            &with_figs,
                            staging_dir,
                            input_dir,
                            graphics_paths,
                            custom_col_types,
                            visited,
                            icon_stager,
                            rewrote_icons,
                            fig_counter,
                        )?;
                    }
                }
                cursor = after_arg;
            } else {
                cursor = after_cmd;
            }
        }
    }
    Ok(())
}

fn extract_preserved_preamble_commands(preamble: &str, include_title: bool) -> Vec<String> {
    let mut preserved = Vec::new();
    let mut cursor = 0usize;

    while cursor < preamble.len() {
        let mut next: Option<(usize, &'static str)> = None;
        let candidates: &[&str] = if include_title {
            &["\\addbibresource", "\\bibliography", "\\title"]
        } else {
            &["\\addbibresource", "\\bibliography"]
        };
        for &cmd in candidates {
            if let Some(idx) = find_tex_command(preamble, cursor, cmd) {
                if next.map_or(true, |(best_idx, _)| idx < best_idx) {
                    next = Some((idx, cmd));
                }
            }
        }

        let Some((cmd_idx, cmd)) = next else {
            break;
        };
        let mut after = cmd_idx + cmd.len();
        if cmd == "\\addbibresource" {
            if let Some((_, after_opt)) = extract_optional_bracket_arg(preamble, after) {
                after = after_opt;
            }
        }
        if let Some((_, after_arg)) = extract_braced_arg(preamble, after) {
            preserved.push(preamble[cmd_idx..after_arg].trim().to_string());
            cursor = after_arg;
        } else {
            cursor = after;
        }
    }

    preserved
}

fn build_clean_pandoc_preamble(original_preamble: &str, include_title: bool) -> String {
    let mut lines = vec![
        "\\documentclass{article}".to_string(),
        "\\usepackage[utf8]{inputenc}".to_string(),
        "\\usepackage{graphicx}".to_string(),
        "\\usepackage{hyperref}".to_string(),
    ];
    lines.extend(extract_preserved_preamble_commands(
        original_preamble,
        include_title,
    ));
    lines.join("\n")
}

/// Prepares a staged LaTeX project in `staging_dir` for high-fidelity Pandoc `.docx` conversion.
///
/// For `curve` CV projects, this normalizes headers, photos, rubrics, section headings, icons,
/// vector figures, and bibliography placeholders, and writes a Pandoc Lua filter inside `staging_dir`.
/// Non-`curve` projects also receive universal inline icon rewriting, `.pdf`/`.svg` figure
/// rasterization, source font/section metadata extraction, and `\usepackage{graphicx}` injection
/// when needed.
pub fn prepare_staged_latex_project(
    staging_dir: &Path,
    main_rel_path: &Path,
) -> Result<StagedLatexPrepInfo, String> {
    let main_abs = resolve_confined_existing_file(staging_dir, main_rel_path).ok_or_else(|| {
        format!(
            "export.invalid_input: Main LaTeX file {} is missing or outside staging directory.",
            main_rel_path.display()
        )
    })?;

    let main_source = std::fs::read_to_string(&main_abs).map_err(|e| {
        format!(
            "export.io_failed: Failed reading staged main LaTeX file {}: {e}",
            main_abs.display()
        )
    })?;

    let accent_color = extract_latex_accent_color(staging_dir, &main_source);
    let marker_color =
        extract_named_latex_color(staging_dir, &main_source, MARKER_COLOR_PRIORITY);
    let detected_language = detect_document_language(staging_dir, &main_source, "");
    let (source_body_font, source_heading_font, source_heading_is_sans) =
        extract_latex_source_fonts(staging_dir, &main_source);

    let main_dir = main_abs.parent().unwrap_or(staging_dir);
    let graphics_paths = extract_latex_graphics_paths(&main_source);
    let custom_col_types = extract_custom_column_types(&main_source);

    if !is_curve_document(&main_source) {
        let use_numbered_sections = project_has_unstarred_latex_section(staging_dir, &main_source);
        let (
            source_justify,
            source_line_spacing_multiple,
            source_first_line_indent_pt,
            source_paragraph_spacing_pt,
            has_explicit_references_heading,
        ) = extract_latex_paragraph_rules(staging_dir, &main_source);
        let marker_hex = docx_assets::normalize_hex_color(
            marker_color.as_deref().or(accent_color.as_deref()),
            "0F4761",
        );
        let mut icon_stager = IconStager::new(staging_dir, marker_hex);
        let mut rewrote_icons = false;
        let mut fig_counter = 0usize;
        let mut visited_inputs = HashSet::new();

        let rebuilt_main = if let Some((begin_doc_start, begin_doc_end)) =
            find_env_tag_outside_comments(&main_source, 0, "\\begin", "document")
        {
            let preamble = &main_source[..begin_doc_start];
            let begin_tag = &main_source[begin_doc_start..begin_doc_end];
            let body = &main_source[begin_doc_end..];

            let body_icons =
                rewrite_latex_icons_in_text(body, &mut icon_stager, &mut rewrote_icons)?;
            let body_unwrapped = unwrap_latex_box_wrappers(&body_icons);
            let body_tables = normalize_latex_table_colspecs(&body_unwrapped, &custom_col_types);
            let body_figs = rasterize_latex_vector_figures(
                staging_dir,
                main_dir,
                &graphics_paths,
                &body_tables,
                &mut fig_counter,
            );
            process_non_curve_tex_includes(
                &body_figs,
                staging_dir,
                main_dir,
                &graphics_paths,
                &custom_col_types,
                &mut visited_inputs,
                &mut icon_stager,
                &mut rewrote_icons,
                &mut fig_counter,
            )?;

            let injected_assets = rewrote_icons || fig_counter > 0;
            let stripped_preamble = strip_tex_comments(preamble);
            let has_graphicx = collect_referenced_packages(&stripped_preamble)
                .iter()
                .any(|pkg| pkg == "graphicx");

            if injected_assets && !has_graphicx {
                let prefix = if preamble.is_empty() || preamble.ends_with('\n') {
                    preamble.to_string()
                } else {
                    format!("{preamble}\n")
                };
                format!("{prefix}\\usepackage{{graphicx}}\n{begin_tag}{body_figs}")
            } else {
                format!("{preamble}{begin_tag}{body_figs}")
            }
        } else {
            let with_icons =
                rewrite_latex_icons_in_text(&main_source, &mut icon_stager, &mut rewrote_icons)?;
            let unwrapped = unwrap_latex_box_wrappers(&with_icons);
            let normalized_tables = normalize_latex_table_colspecs(&unwrapped, &custom_col_types);
            let with_figs = rasterize_latex_vector_figures(
                staging_dir,
                main_dir,
                &graphics_paths,
                &normalized_tables,
                &mut fig_counter,
            );
            process_non_curve_tex_includes(
                &with_figs,
                staging_dir,
                main_dir,
                &graphics_paths,
                &custom_col_types,
                &mut visited_inputs,
                &mut icon_stager,
                &mut rewrote_icons,
                &mut fig_counter,
            )?;
            with_figs
        };

        if rebuilt_main != main_source {
            std::fs::write(&main_abs, rebuilt_main).map_err(|e| {
                format!(
                    "export.io_failed: Failed writing prepared main LaTeX file {}: {e}",
                    main_abs.display()
                )
            })?;
        }

        return Ok(StagedLatexPrepInfo {
            is_curve: false,
            accent_color,
            swish_color: None,
            marker_color: None,
            detected_language,
            photo_rel_path: None,
            lua_filter_path: None,
            use_numbered_sections,
            has_inline_icons: rewrote_icons,
            source_body_font,
            source_heading_font,
            source_heading_is_sans,
            header_contact_line_count: 0,
            source_justify,
            source_line_spacing_multiple,
            source_first_line_indent_pt,
            source_paragraph_spacing_pt,
            has_explicit_references_heading,
        });
    }

    let swish_color =
        extract_named_latex_color(staging_dir, &main_source, SWISH_COLOR_PRIORITY);
    let swish_hex = docx_assets::normalize_hex_color(swish_color.as_deref(), "0A66C2");
    let marker_hex = docx_assets::normalize_hex_color(marker_color.as_deref(), "0A66C2");

    let swish_png = docx_assets::render_swish_gradient_png(&swish_hex, 1200, 12)
        .map_err(|e| format!("export.asset_failed: {e}"))?;
    let swish_path = staging_dir.join("__sb_swish_bar.png");
    std::fs::write(&swish_path, swish_png).map_err(|e| {
        format!(
            "export.io_failed: Failed writing swish gradient PNG {}: {e}",
            swish_path.display()
        )
    })?;

    let mut icon_stager = IconStager::new(staging_dir, marker_hex);

    let stripped_main = strip_tex_comments(&main_source);
    let fullonly_excluded = is_fullonly_excluded(&stripped_main);
    let effective_main = apply_fullonly(&stripped_main, fullonly_excluded);

    let (begin_doc_start, begin_doc_end) =
        find_env_tag(&effective_main, 0, "\\begin", "document").ok_or_else(|| {
            "export.latex_prep_failed: Staged curve LaTeX file is missing \\begin{document}."
                .to_string()
        })?;
    let preamble = &effective_main[..begin_doc_start];
    let after_begin_doc = &effective_main[begin_doc_end..];
    let body_raw = match find_env_tag(after_begin_doc, 0, "\\end", "document") {
        Some((end_doc_start, _)) => &after_begin_doc[..end_doc_start],
        None => after_begin_doc,
    };

    let resolved_photo = find_photo_path(&effective_main, staging_dir);
    let leftheader_inner = extract_leftheader_inner(&effective_main);
    let has_leftheader = leftheader_inner.is_some();
    let has_makeheaders = body_has_makeheaders(body_raw);
    let (header_replacement, header_contact_line_count) = build_table_free_header_latex(
        leftheader_inner.as_deref(),
        resolved_photo.as_deref(),
        &mut icon_stager,
    )?;

    let body_with_header = replace_header_commands_in_body(body_raw, &header_replacement);
    let body_with_rubrics = normalize_makerubric_calls(
        &body_with_header,
        staging_dir,
        fullonly_excluded,
        &mut icon_stager,
    )?;

    let mut rewrote_icons = false;
    let mut fig_counter = 0usize;
    let body_with_icons =
        rewrite_latex_icons_in_text(&body_with_rubrics, &mut icon_stager, &mut rewrote_icons)?;

    let mut seen_printbibliography = false;
    let mut visited_inputs = HashSet::new();
    let normalized_body_no_figs = transform_tex_body_and_inputs(
        &body_with_icons,
        staging_dir,
        &graphics_paths,
        fullonly_excluded,
        &mut seen_printbibliography,
        &mut visited_inputs,
        &mut icon_stager,
        &mut rewrote_icons,
        &mut fig_counter,
    )?;
    let normalized_body = rasterize_latex_vector_figures(
        staging_dir,
        main_dir,
        &graphics_paths,
        &normalized_body_no_figs,
        &mut fig_counter,
    );

    let include_title = !(has_leftheader && has_makeheaders);
    let clean_preamble = build_clean_pandoc_preamble(preamble, include_title);
    let rebuilt_main = format!(
        "{clean_preamble}\n\\begin{{document}}\n{}\n\\end{{document}}\n",
        normalized_body.trim()
    );
    std::fs::write(&main_abs, rebuilt_main).map_err(|e| {
        format!(
            "export.io_failed: Failed writing prepared main LaTeX file {}: {e}",
            main_abs.display()
        )
    })?;

    let lua_filter_path = staging_dir.join(LUA_FILTER_FILENAME);
    std::fs::write(&lua_filter_path, CURVE_LUA_FILTER).map_err(|e| {
        format!(
            "export.io_failed: Failed writing Pandoc Lua filter {}: {e}",
            lua_filter_path.display()
        )
    })?;

    let has_inline_icons = rewrote_icons || !icon_stager.staged_files.is_empty();

    Ok(StagedLatexPrepInfo {
        is_curve: true,
        accent_color,
        swish_color,
        marker_color,
        detected_language,
        photo_rel_path: resolved_photo,
        lua_filter_path: Some(lua_filter_path),
        use_numbered_sections: false,
        has_inline_icons,
        source_body_font,
        source_heading_font,
        source_heading_is_sans,
        header_contact_line_count,
        ..Default::default()
    })
}

fn strip_typst_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut block_depth = 0usize;

    while i < src.len() {
        let rest = &src[i..];
        let ch = rest.chars().next().expect("non-empty slice");

        if block_depth > 0 {
            if rest.starts_with("/*") {
                block_depth += 1;
                i += 2;
                continue;
            }
            if rest.starts_with("*/") {
                block_depth -= 1;
                i += 2;
                if block_depth == 0 {
                    out.push(' ');
                }
                continue;
            }
            if ch == '\n' {
                out.push('\n');
            }
            i += ch.len_utf8();
            continue;
        }

        if in_string {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += ch.len_utf8();
            continue;
        }

        if rest.starts_with("//") {
            let next_nl = rest.find('\n').map_or(src.len(), |off| i + off);
            i = next_nl;
            continue;
        }
        if rest.starts_with("/*") {
            block_depth = 1;
            i += 2;
            continue;
        }
        if ch == '"' {
            in_string = true;
        }
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn parse_typst_string_literal(src: &str, quote_idx: usize) -> Option<(String, usize)> {
    if !src.get(quote_idx..)?.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut i = quote_idx + 1;
    let mut escaped = false;
    while i < src.len() {
        let ch = src[i..].chars().next()?;
        i += ch.len_utf8();
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            return Some((out, i));
        }
        out.push(ch);
    }
    None
}

fn extract_typst_paren_args(src: &str, open_idx: usize) -> Option<(String, usize)> {
    if !src.get(open_idx..)?.starts_with('(') {
        return None;
    }
    let content_start = open_idx + 1;
    let mut depth = 1usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut i = content_start;

    while i < src.len() {
        let ch = src[i..].chars().next()?;
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += ch.len_utf8();
            continue;
        }
        match ch {
            '"' => in_string = true,
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((src[content_start..i].to_string(), i + 1));
                }
            }
            _ => {}
        }
        i += ch.len_utf8();
    }
    None
}

fn split_typst_top_level_args(inner: &str) -> Vec<&str> {
    let mut args = Vec::new();
    let mut start = 0usize;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;

    for (idx, ch) in inner.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '(' => paren_depth += 1,
            ')' if paren_depth > 0 => paren_depth -= 1,
            '[' => bracket_depth += 1,
            ']' if bracket_depth > 0 => bracket_depth -= 1,
            '{' => brace_depth += 1,
            '}' if brace_depth > 0 => brace_depth -= 1,
            ',' if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 => {
                args.push(&inner[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    args.push(&inner[start..]);
    args
}

fn is_typst_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'
}

fn find_typst_set_calls(stripped_src: &str, target: &str) -> Vec<String> {
    let mut calls = Vec::new();
    let mut i = 0usize;
    let mut in_string = false;
    let mut escaped = false;

    while i < stripped_src.len() {
        let rest = &stripped_src[i..];
        let ch = rest.chars().next().expect("non-empty slice");
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += ch.len_utf8();
            continue;
        }
        if ch == '"' {
            in_string = true;
            i += 1;
            continue;
        }

        let matched_set_end = if rest.starts_with("#set") {
            Some(i + "#set".len())
        } else if rest.starts_with("set") {
            let prev_ok = stripped_src[..i]
                .chars()
                .next_back()
                .map_or(true, |prev| !is_typst_ident_char(prev));
            if prev_ok {
                Some(i + "set".len())
            } else {
                None
            }
        } else {
            None
        };

        if let Some(after_set) = matched_set_end {
            if stripped_src
                .get(after_set..)
                .and_then(|s| s.chars().next())
                .is_some_and(char::is_whitespace)
            {
                let target_start = skip_ascii_whitespace(stripped_src, after_set);
                if let Some(after_target_slice) = stripped_src.get(target_start..) {
                    if after_target_slice.starts_with(target) {
                        let after_target = target_start + target.len();
                        let next_ok = stripped_src
                            .get(after_target..)
                            .and_then(|s| s.chars().next())
                            .map_or(false, |c| c.is_ascii_whitespace() || c == '(');
                        if next_ok {
                            let open_idx = skip_ascii_whitespace(stripped_src, after_target);
                            if let Some((inner, after_call)) =
                                extract_typst_paren_args(stripped_src, open_idx)
                            {
                                calls.push(inner);
                                i = after_call;
                                continue;
                            }
                        }
                    }
                }
            }
        }

        i += ch.len_utf8();
    }

    calls
}

fn map_typst_language(raw_lang: &str) -> Option<&'static str> {
    let lower = raw_lang.trim().to_ascii_lowercase();
    let primary = lower.split(['-', '_']).next().unwrap_or("");
    match primary {
        "es" => Some("es-ES"),
        "en" => Some("en-US"),
        "pt" => Some("pt-BR"),
        "fr" => Some("fr-FR"),
        "de" => Some("de-DE"),
        _ => None,
    }
}

fn extract_first_typst_string(val: &str) -> Option<String> {
    for (idx, ch) in val.char_indices() {
        if ch == '"' {
            if let Some((s, _)) = parse_typst_string_literal(val, idx) {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    None
}

fn resolve_typst_file_in_staging(
    staging_dir: &Path,
    current_dir: &Path,
    raw_path: &str,
) -> Option<PathBuf> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || trimmed.contains('\0') || trimmed.contains("://") {
        return None;
    }

    if let Some(root_rel) = trimmed.strip_prefix('/') {
        let rel = validate_safe_rel_str(root_rel)?;
        return resolve_confined_existing_file(staging_dir, &rel);
    }

    if let Some(rel) = validate_safe_rel_str(trimmed) {
        if current_dir != staging_dir {
            if let Some(found) = resolve_confined_existing_file(current_dir, &rel) {
                if let Ok(canon_root) = staging_dir.canonicalize() {
                    if found.starts_with(&canon_root) {
                        return Some(found);
                    }
                }
            }
        }
        if let Some(found) = resolve_confined_existing_file(staging_dir, &rel) {
            return Some(found);
        }
    } else if current_dir != staging_dir {
        let normalized_slashes = trimmed.replace('\\', "/");
        let cand = current_dir.join(&normalized_slashes);
        if cand.is_file() {
            if let (Ok(canon_root), Ok(canon_file)) = (staging_dir.canonicalize(), cand.canonicalize())
            {
                if canon_file.starts_with(&canon_root) {
                    return Some(canon_file);
                }
            }
        }
    }

    None
}

fn collect_typst_includes(
    stripped_src: &str,
    staging_dir: &Path,
    current_dir: &Path,
    visited: &mut HashSet<PathBuf>,
    out_files: &mut Vec<(PathBuf, String)>,
) -> Result<(), String> {
    let mut i = 0usize;
    let mut in_string = false;
    let mut escaped = false;

    while i < stripped_src.len() {
        let rest = &stripped_src[i..];
        let ch = rest.chars().next().expect("non-empty slice");
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += ch.len_utf8();
            continue;
        }
        if ch == '"' {
            in_string = true;
            i += 1;
            continue;
        }

        let after_kw = if rest.starts_with("#include") {
            Some(i + "#include".len())
        } else if rest.starts_with("include") {
            let prev_ok = stripped_src[..i]
                .chars()
                .next_back()
                .map_or(true, |prev| !is_typst_ident_char(prev));
            if prev_ok {
                Some(i + "include".len())
            } else {
                None
            }
        } else {
            None
        };

        if let Some(after_inc) = after_kw {
            if stripped_src
                .get(after_inc..)
                .and_then(|s| s.chars().next())
                .is_some_and(char::is_whitespace)
            {
                let quote_idx = skip_ascii_whitespace(stripped_src, after_inc);
                if let Some((rel_str, after_str)) =
                    parse_typst_string_literal(stripped_src, quote_idx)
                {
                    if let Some(abs_path) =
                        resolve_typst_file_in_staging(staging_dir, current_dir, &rel_str)
                    {
                        if visited.insert(abs_path.clone()) {
                            let raw = std::fs::read_to_string(&abs_path).map_err(|e| {
                                format!(
                                    "export.io_failed: Failed reading staged Typst include {}: {e}",
                                    abs_path.display()
                                )
                            })?;
                            let stripped_inc = strip_typst_comments(&raw);
                            let inc_dir = abs_path.parent().unwrap_or(staging_dir).to_path_buf();
                            out_files.push((abs_path, raw));
                            collect_typst_includes(
                                &stripped_inc,
                                staging_dir,
                                &inc_dir,
                                visited,
                                out_files,
                            )?;
                        }
                    }
                    i = after_str;
                    continue;
                }
            }
        }

        i += ch.len_utf8();
    }

    Ok(())
}

fn split_typst_top_level_arg_spans(inner: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = 0usize;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;

    for (idx, ch) in inner.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '(' => paren_depth += 1,
            ')' if paren_depth > 0 => paren_depth -= 1,
            '[' => bracket_depth += 1,
            ']' if bracket_depth > 0 => bracket_depth -= 1,
            '{' => brace_depth += 1,
            '}' if brace_depth > 0 => brace_depth -= 1,
            ',' if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 => {
                spans.push((start, idx));
                start = idx + 1;
            }
            _ => {}
        }
    }
    spans.push((start, inner.len()));
    spans
}

fn find_typst_top_level_colon(arg: &str) -> Option<usize> {
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;

    for (idx, ch) in arg.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '(' => paren_depth += 1,
            ')' if paren_depth > 0 => paren_depth -= 1,
            '[' => bracket_depth += 1,
            ']' if bracket_depth > 0 => bracket_depth -= 1,
            '{' => brace_depth += 1,
            '}' if brace_depth > 0 => brace_depth -= 1,
            ':' if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 => {
                return Some(idx);
            }
            _ => {}
        }
    }
    None
}

fn find_typst_image_path_literal_span(
    typ_source: &str,
    open_paren: usize,
) -> Option<(String, usize, usize, usize)> {
    let (inner, after_paren) = extract_typst_paren_args(typ_source, open_paren)?;
    let inner_base = open_paren + 1;
    let mut first_positional: Option<(String, usize, usize, usize)> = None;

    for (arg_start, arg_end) in split_typst_top_level_arg_spans(&inner) {
        let arg = &inner[arg_start..arg_end];
        if let Some(colon_idx) = find_typst_top_level_colon(arg) {
            let key = arg[..colon_idx].trim();
            if key == "path" {
                let val_start = skip_ascii_whitespace(arg, colon_idx + 1);
                if let Some((raw_path, after_q)) = parse_typst_string_literal(arg, val_start) {
                    if arg[after_q..].trim().is_empty() {
                        return Some((
                            raw_path,
                            inner_base + arg_start + val_start,
                            inner_base + arg_start + after_q,
                            after_paren,
                        ));
                    }
                }
            }
        } else if first_positional.is_none() {
            let val_start = skip_ascii_whitespace(arg, 0);
            if let Some((raw_path, after_q)) = parse_typst_string_literal(arg, val_start) {
                if arg[after_q..].trim().is_empty() {
                    first_positional = Some((
                        raw_path,
                        inner_base + arg_start + val_start,
                        inner_base + arg_start + after_q,
                        after_paren,
                    ));
                }
            }
        }
    }

    first_positional
}

fn rasterize_typst_vector_images(
    staging_dir: &Path,
    typ_file_dir: &Path,
    typ_source: &str,
    fig_counter: &mut usize,
) -> String {
    let mut out = String::with_capacity(typ_source.len());
    let mut i = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut block_depth = 0usize;

    while i < typ_source.len() {
        let rest = &typ_source[i..];
        let ch = rest.chars().next().expect("non-empty slice");

        if block_depth > 0 {
            if rest.starts_with("/*") {
                block_depth += 1;
                out.push_str("/*");
                i += 2;
                continue;
            }
            if rest.starts_with("*/") {
                block_depth -= 1;
                out.push_str("*/");
                i += 2;
                continue;
            }
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }

        if in_string {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += ch.len_utf8();
            continue;
        }

        if rest.starts_with("//") {
            let line_end = rest.find('\n').map_or(typ_source.len(), |off| i + off + 1);
            out.push_str(&typ_source[i..line_end]);
            i = line_end;
            continue;
        }
        if rest.starts_with("/*") {
            block_depth = 1;
            out.push_str("/*");
            i += 2;
            continue;
        }
        if ch == '"' {
            in_string = true;
            out.push('"');
            i += 1;
            continue;
        }

        let after_img = if rest.starts_with("#image") {
            Some(i + "#image".len())
        } else if rest.starts_with("image") {
            let prev_ok = typ_source[..i]
                .chars()
                .next_back()
                .map_or(true, |prev| !is_typst_ident_char(prev));
            if prev_ok {
                Some(i + "image".len())
            } else {
                None
            }
        } else {
            None
        };

        if let Some(after_kw) = after_img {
            let open_paren = skip_ascii_whitespace(typ_source, after_kw);
            if typ_source.get(open_paren..).is_some_and(|s| s.starts_with('(')) {
                if let Some((raw_path, quote_start, quote_end, after_paren)) =
                    find_typst_image_path_literal_span(typ_source, open_paren)
                {
                    let trimmed = raw_path.trim();
                    let normalized_slashes = trimmed.replace('\\', "/");
                    let lower = normalized_slashes.to_ascii_lowercase();
                    let file_name_part = Path::new(&normalized_slashes)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(trimmed);
                    if !trimmed.is_empty()
                        && !trimmed.contains("://")
                        && !file_name_part.starts_with("__sb_fig_")
                        && !file_name_part.starts_with("__sb_icon_")
                    {
                        if lower.ends_with(".pdf") || lower.ends_with(".svg") {
                            if let Some(abs_path) =
                                resolve_typst_file_in_staging(staging_dir, typ_file_dir, trimmed)
                            {
                                let is_pdf = lower.ends_with(".pdf");
                                if let Some(png_name) = try_rasterize_vector_file(
                                    staging_dir,
                                    &abs_path,
                                    is_pdf,
                                    fig_counter,
                                ) {
                                    out.push_str(&typ_source[i..quote_start]);
                                    out.push('"');
                                    out.push_str(&png_name);
                                    out.push('"');
                                    out.push_str(&typ_source[quote_end..after_paren]);
                                    i = after_paren;
                                    continue;
                                }
                            }
                        } else if lower.ends_with(".png")
                            || lower.ends_with(".jpg")
                            || lower.ends_with(".jpeg")
                            || lower.ends_with(".gif")
                            || lower.ends_with(".webp")
                        {
                            if let Some(abs_path) =
                                resolve_typst_file_in_staging(staging_dir, typ_file_dir, trimmed)
                            {
                                if let Some(posix) = staging_relative_posix(staging_dir, &abs_path)
                                {
                                    if posix != raw_path {
                                        out.push_str(&typ_source[i..quote_start]);
                                        out.push('"');
                                        out.push_str(&posix);
                                        out.push('"');
                                        out.push_str(&typ_source[quote_end..after_paren]);
                                        i = after_paren;
                                        continue;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

/// Extracts the first non-grayscale hex RGB color (`rgb("#RRGGBB")`) from Typst source.
pub fn extract_typst_accent_color(source: &str) -> Option<String> {
    let stripped = strip_typst_comments(source);
    let bytes = stripped.as_bytes();
    let mut i = 0usize;

    while i + 3 <= bytes.len() {
        let is_rgb = bytes[i..i + 3].eq_ignore_ascii_case(b"rgb");
        let prev_ok = i == 0
            || stripped[..i]
                .chars()
                .next_back()
                .is_none_or(|ch| !is_typst_ident_char(ch));
        if is_rgb && prev_ok {
            let open_paren = skip_ascii_whitespace(&stripped, i + 3);
            if bytes.get(open_paren) == Some(&b'(') {
                let quote_idx = skip_ascii_whitespace(&stripped, open_paren + 1);
                if let Some(&quote) = bytes.get(quote_idx) {
                    if quote == b'"' || quote == b'\'' {
                        let mut pos = quote_idx + 1;
                        if bytes.get(pos) == Some(&b'#') {
                            pos += 1;
                            if pos + 6 <= bytes.len()
                                && bytes[pos..pos + 6].iter().all(|b| b.is_ascii_hexdigit())
                                && bytes.get(pos + 6) == Some(&quote)
                            {
                                let close_paren = skip_ascii_whitespace(&stripped, pos + 7);
                                if bytes.get(close_paren) == Some(&b')') {
                                    let hex = &stripped[pos..pos + 6];
                                    if let (Ok(r), Ok(g), Ok(b)) = (
                                        u8::from_str_radix(&hex[0..2], 16),
                                        u8::from_str_radix(&hex[2..4], 16),
                                        u8::from_str_radix(&hex[4..6], 16),
                                    ) {
                                        let max_c = r.max(g).max(b);
                                        let min_c = r.min(g).min(b);
                                        let chroma = max_c - min_c;
                                        if chroma >= 25 && (max_c >= 48 || chroma >= 40) {
                                            return Some(hex.to_ascii_uppercase());
                                        }
                                    }
                                    i = close_paren + 1;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
        }
        i += stripped[i..].chars().next().map_or(1, char::len_utf8);
    }

    None
}

/// Prepares a staged Typst project in `staging_dir` for high-fidelity Pandoc `.docx` conversion.
///
/// Extracts document language, section numbering, and primary body font metadata, and automatically
/// rasterizes `.pdf` and `.svg` paths inside `#image("...")` calls across the main `.typ` file and
/// any confined `#include "..."` files.
pub fn prepare_staged_typst_project(
    staging_dir: &Path,
    main_rel_path: &Path,
) -> Result<StagedLatexPrepInfo, String> {
    let main_abs = resolve_confined_existing_file(staging_dir, main_rel_path).ok_or_else(|| {
        format!(
            "export.invalid_input: Main Typst file {} is missing or outside staging directory.",
            main_rel_path.display()
        )
    })?;

    let main_source = std::fs::read_to_string(&main_abs).map_err(|e| {
        format!(
            "export.io_failed: Failed reading staged main Typst file {}: {e}",
            main_abs.display()
        )
    })?;

    let mut visited = HashSet::new();
    visited.insert(main_abs.clone());
    let mut all_files: Vec<(PathBuf, String)> = vec![(main_abs.clone(), main_source.clone())];
    let main_dir = main_abs.parent().unwrap_or(staging_dir).to_path_buf();
    let stripped_main = strip_typst_comments(&main_source);
    collect_typst_includes(&stripped_main, staging_dir, &main_dir, &mut visited, &mut all_files)?;

    let mut explicit_lang: Option<String> = None;
    let mut source_body_font: Option<String> = None;
    let mut use_numbered_sections = false;
    let mut source_justify: Option<bool> = None;
    let mut source_line_spacing_multiple: Option<f64> = None;
    let mut source_first_line_indent_pt: Option<f64> = None;
    let mut source_paragraph_spacing_pt: Option<f64> = None;
    let mut combined_stripped = String::new();

    for (_, raw_content) in &all_files {
        let stripped = strip_typst_comments(raw_content);
        if !combined_stripped.is_empty() {
            combined_stripped.push('\n');
        }
        combined_stripped.push_str(&stripped);

        for text_args in find_typst_set_calls(&stripped, "text") {
            for arg in split_typst_top_level_args(&text_args) {
                if let Some((key, val)) = arg.split_once(':') {
                    match key.trim() {
                        "lang" if explicit_lang.is_none() => {
                            if let Some(lang_val) = extract_first_typst_string(val) {
                                if let Some(mapped) = map_typst_language(&lang_val) {
                                    explicit_lang = Some(mapped.to_string());
                                }
                            }
                        }
                        "font" if source_body_font.is_none() => {
                            if let Some(font_val) = extract_first_typst_string(val) {
                                source_body_font = Some(font_val);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        for par_args in find_typst_set_calls(&stripped, "par") {
            for arg in split_typst_top_level_args(&par_args) {
                if let Some((key, val)) = arg.split_once(':') {
                    match key.trim() {
                        "justify" => match val.trim() {
                            "true" => source_justify = Some(true),
                            "false" => source_justify = Some(false),
                            _ => {}
                        },
                        "first-line-indent" => {
                            if let Some(pt) = parse_length_to_pt(val) {
                                source_first_line_indent_pt = Some(pt);
                            }
                        }
                        "spacing" => {
                            if let Some(pt) = parse_length_to_pt(val) {
                                source_paragraph_spacing_pt = Some(pt);
                            }
                        }
                        "leading" => {
                            if let Some(leading_pt) = parse_length_to_pt(val) {
                                source_line_spacing_multiple =
                                    Some(((leading_pt + 11.0) / 11.0).clamp(1.0, 2.2));
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        if !use_numbered_sections {
            for heading_args in find_typst_set_calls(&stripped, "heading") {
                for arg in split_typst_top_level_args(&heading_args) {
                    if let Some((key, val)) = arg.split_once(':') {
                        if key.trim() == "numbering" {
                            let v = val.trim();
                            if !v.is_empty() && v != "none" {
                                use_numbered_sections = true;
                            }
                        }
                    }
                }
            }
        }
    }

    let has_explicit_references_heading = combined_stripped.lines().any(|line| {
        let trimmed = line.trim_start();
        let Some(after_eq) = trimmed.strip_prefix('=') else {
            return false;
        };
        if after_eq.starts_with('=')
            || !after_eq.chars().next().is_some_and(char::is_whitespace)
        {
            return false;
        }
        let raw_title = after_eq.trim();
        let title_without_label = match raw_title.rfind(" <") {
            Some(idx) if raw_title.ends_with('>') => raw_title[..idx].trim(),
            _ => raw_title,
        };
        is_references_heading_title(title_without_label)
    });

    let detected_language = explicit_lang
        .or_else(|| score_language_from_text(&combined_stripped).map(str::to_string))
        .unwrap_or_else(|| "en-US".to_string());

    let mut fig_counter = 0usize;
    for (file_path, raw_content) in all_files {
        let file_dir = file_path.parent().unwrap_or(staging_dir);
        let updated =
            rasterize_typst_vector_images(staging_dir, file_dir, &raw_content, &mut fig_counter);
        if updated != raw_content {
            std::fs::write(&file_path, updated).map_err(|e| {
                format!(
                    "export.io_failed: Failed writing prepared Typst file {}: {e}",
                    file_path.display()
                )
            })?;
        }
    }

    let accent_color = extract_typst_accent_color(&combined_stripped);
    let lua_filter_path = staging_dir.join(TYPST_LUA_FILTER_FILENAME);
    std::fs::write(&lua_filter_path, TYPST_LUA_FILTER).map_err(|e| {
        format!(
            "export.io_failed: Failed writing Typst Lua filter {}: {e}",
            lua_filter_path.display()
        )
    })?;

    Ok(StagedLatexPrepInfo {
        is_curve: false,
        accent_color,
        swish_color: None,
        marker_color: None,
        detected_language,
        photo_rel_path: None,
        lua_filter_path: Some(lua_filter_path),
        use_numbered_sections,
        has_inline_icons: false,
        source_body_font,
        source_heading_font: None,
        source_heading_is_sans: None,
        header_contact_line_count: 0,
        source_justify,
        source_line_spacing_multiple,
        source_first_line_indent_pt,
        source_paragraph_spacing_pt,
        has_explicit_references_heading,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

    struct TestStagingDir {
        path: PathBuf,
    }

    impl TestStagingDir {
        fn new(label: &str) -> Self {
            let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "sciencebatch-latex-prep-{label}-{}-{seq}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("create test staging dir");
            Self { path }
        }

        fn write(&self, rel: &str, content: &str) {
            self.write_bytes(rel, content.as_bytes());
        }

        fn write_bytes(&self, rel: &str, bytes: &[u8]) {
            let target = self.path.join(rel);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).expect("create parent dir");
            }
            std::fs::write(target, bytes).expect("write test file");
        }

        fn read(&self, rel: &str) -> String {
            std::fs::read_to_string(self.path.join(rel)).expect("read test file")
        }
    }

    impl Drop for TestStagingDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn strip_tex_comments_drops_comment_only_lines_and_keeps_blank_lines() {
        let input = "\\makefield{\\faEnvelope}{a@b.com}\n  % comment-only line\n\t% tab-indented comment\n\\makefield{\\faPhone}{123}\n\nPara 2\n  \nPara 3\n";
        let stripped = strip_tex_comments(input);
        assert_eq!(
            stripped,
            "\\makefield{\\faEnvelope}{a@b.com}\n\\makefield{\\faPhone}{123}\n\nPara 2\n  \nPara 3\n"
        );
    }

    #[test]
    fn balanced_brace_and_bracket_helpers_handle_nesting_escapes_and_utf8() {
        let src = "  {outer \\{escaped\\} {nested ñ} end} tail";
        let (inner, after) = extract_braced_arg(src, 0).expect("extract braced");
        assert_eq!(inner, "outer \\{escaped\\} {nested ñ} end");
        assert_eq!(&src[after..], " tail");

        let opt_src = "  [title={Édition [2024]}, key=\\[val\\]] {arg}";
        let (opt_inner, opt_after) =
            extract_optional_bracket_arg(opt_src, 0).expect("extract bracket");
        assert_eq!(opt_inner, "title={Édition [2024]}, key=\\[val\\]");
        assert_eq!(&opt_src[opt_after..], " {arg}");
    }

    #[test]
    fn extract_latex_accent_color_respects_priority_overrides_comments_and_validation() {
        let dir = TestStagingDir::new("colors");
        dir.write(
            "settings.sty",
            r#"
% \definecolor{TitleColour}{HTML}{FFFFFF}
\definecolor{TitleColour}{HTML}{1a2b3c}
\definecolor{SwishLineColour}{HTML}{ABCDEF}
"#,
        );

        // Fallback to .sty TitleColour (normalized uppercase), ignoring commented-out definition.
        let main_from_sty = r#"
\documentclass{curve}
\usepackage[utf8]{inputenc}
\usepackage{settings}
% \definecolor{TitleColour}{HTML}{999999}
"#;
        assert_eq!(
            extract_latex_accent_color(&dir.path, main_from_sty),
            Some("1A2B3C".to_string())
        );

        // Main .tex color overrides .sty TitleColour even if main defines MarkerColour.
        let main_override = r#"
\documentclass{curve}
\usepackage{settings}
\definecolor{MarkerColour}{HTML}{0a66c2}
"#;
        assert_eq!(
            extract_latex_accent_color(&dir.path, main_override),
            Some("0A66C2".to_string())
        );

        // Within main .tex, priority is TitleColour > SwishLineColour > MarkerColour.
        let main_priority = r#"
\documentclass{curve}
\definecolor{MarkerColour}{HTML}{111111}
\definecolor{SwishLineColour}{HTML}{222222}
\definecolor{TitleColour}{HTML}{333333}
"#;
        assert_eq!(
            extract_latex_accent_color(&dir.path, main_priority),
            Some("333333".to_string())
        );

        // Reject invalid hex lengths / non-hex characters and path traversal in \usepackage.
        let invalid = r#"
\documentclass{curve}
\usepackage{../outside}
\definecolor{TitleColour}{HTML}{ZZZZZZ}
\definecolor{SwishLineColour}{HTML}{12345}
\definecolor{MarkerColour}{RGB}{10,20,30}
"#;
        assert_eq!(extract_latex_accent_color(&dir.path, invalid), None);
    }

    #[test]
    fn is_curve_document_detects_curve_and_ignores_comments() {
        assert!(is_curve_document("\\documentclass[a4paper,10pt]{curve}\n"));
        assert!(is_curve_document("\\documentclass{ curve }\n"));
        assert!(!is_curve_document("\\documentclass{article}\n"));
        assert!(!is_curve_document(
            "% \\documentclass{curve}\n\\documentclass{article}\n"
        ));
    }

    #[test]
    fn prepare_staged_latex_project_passes_through_non_curve() {
        let dir = TestStagingDir::new("non-curve");
        let original = r#"
\documentclass{article}
\definecolor{TitleColour}{HTML}{0a66c2}
\begin{document}
Hello world.
\end{document}
"#;
        dir.write("main.tex", original);

        let info = prepare_staged_latex_project(&dir.path, Path::new("main.tex"))
            .expect("prepare non-curve");
        assert_eq!(
            info,
            StagedLatexPrepInfo {
                is_curve: false,
                accent_color: Some("0A66C2".to_string()),
                swish_color: None,
                marker_color: None,
                detected_language: "en-US".to_string(),
                photo_rel_path: None,
                lua_filter_path: None,
                use_numbered_sections: false,
                has_inline_icons: false,
                source_body_font: None,
                source_heading_font: None,
                source_heading_is_sans: None,
                header_contact_line_count: 0,
                ..Default::default()
            }
        );
        assert_eq!(dir.read("main.tex"), original);
        assert!(!dir.path.join(LUA_FILTER_FILENAME).exists());
    }

    #[test]
    fn prepare_staged_latex_project_transforms_multi_file_curve_cv() {
        let dir = TestStagingDir::new("curve-cv");
        dir.write("avatar.png", "PNGDATA");
        dir.write(
            "settings.sty",
            r#"
\definecolor{SwishLineColour}{HTML}{0a66c2}
"#,
        );
        dir.write(
            "education.tex",
            r#"
\prefix{ignore-me}
\begin{rubric}{Education}
\subrubric{Degrees}
\entry*[2020 -- 2024\hfill] \textbf{Ph.D. in Physics}, University A.
\par Thesis on quantum optics.

Second paragraph note.
\entry*[] Independent Fellowship
\subrubric{Certifications}
\entry[2019] Optics Certificate
\end{rubric}
"#,
        );
        dir.write(
            "publications.tex",
            r#"
\prefix{pub-prefix}
\makerubrichead{Publications}
\nocite{*}
\printbibliography[heading=subbibliography,title={Journals},type=article]
\printbibliography[heading=subbibliography,title={Conferences},type=inproceedings]
"#,
        );
        dir.write(
            "cv.tex",
            r#"
\documentclass[a4paper,10pt]{curve}
\usepackage{settings}
\addbibresource{own-bib.bib}
\title{Curriculum Vitae}
\leftheader{
  {\LARGE\bfseries\sffamily \color{TitleColour} Paulo Roberto Figueroa Torrez, Ph.D.}
  \makefield{\faEnvelope[regular]}{%
    \href{mailto:paulo@example.com}{paulo@example.com}
  }
  \makefield{\faPhone}{+591 70000000}
  \makefield{\faLinkedin}{\href{https://linkedin.com/in/paulo}{linkedin.com/in/paulo}}
  \makefield{\faGithub}{\href{https://github.com/paulo}{github.com/paulo}}
  \makefield{\faGlobe}{\href{https://paulo.dev}{paulo.dev}}
  \makefield{\faMapMarker*}{La Paz, Bolivia}
  \makefield{\faOrcid}{0000-0001-2345-6789}
  \makefield{\simpleicon{x}}{@paulo}
  \makefield{\faStar}{Awards}
}
\photo[r]{avatar}
\begin{document}
\makeheaders[c]
\makerubric{education}
\input{publications}
\printbibliography
\end{document}
"#,
        );

        let info =
            prepare_staged_latex_project(&dir.path, Path::new("cv.tex")).expect("prepare curve");
        assert!(info.is_curve);
        assert_eq!(info.accent_color.as_deref(), Some("0A66C2"));
        assert_eq!(info.swish_color.as_deref(), Some("0A66C2"));
        assert_eq!(info.marker_color, None);
        assert_eq!(info.detected_language, "en-US");
        assert_eq!(info.photo_rel_path.as_deref(), Some("avatar.png"));
        let lua_path = info.lua_filter_path.expect("lua filter path");
        assert!(lua_path.is_file());
        let lua_src = std::fs::read_to_string(&lua_path).expect("read lua filter");
        assert!(lua_src.contains("SCIENCEBATCHREFSPLACEHOLDER"));
        assert!(lua_src.contains("SCIENCEBATCHSWISHBAR"));
        assert!(lua_src.contains("SCIENCEBATCHCVNAME:"));
        assert!(lua_src.contains("SCIENCEBATCHCVCONTACT:"));
        assert!(lua_src.contains("SCIENCEBATCHJUSTIFIED:"));
        assert!(lua_src.contains("SCIENCEBATCHCVENTRY:"));
        assert!(lua_src.contains("SCIENCEBATCHCVENTRYWIDE:"));
        assert!(lua_src.contains("SCIENCEBATCHCVENTRYNOICON:"));
        assert!(lua_src.contains("SCIENCEBATCHHSPACE"));
        assert!(lua_src.contains("SCIENCEBATCHTAB"));
        assert!(lua_src.contains("function Plain(el)"));
        assert!(lua_src.contains("function Para(el)"));
        assert!(lua_src.contains("CVSwishBar"));
        assert!(lua_src.contains("CVContact"));
        assert!(lua_src.contains("CVJustified"));
        assert!(lua_src.contains("CVEntryWide"));
        assert!(lua_src.contains("CVEntryNoIcon"));

        let png_sig = b"\x89PNG\r\n\x1a\n";
        for asset in [
            "__sb_swish_bar.png",
            "__sb_icon_envelope-regular.png",
            "__sb_icon_phone.png",
            "__sb_icon_linkedin.png",
            "__sb_icon_github.png",
            "__sb_icon_globe.png",
            "__sb_icon_map-marker.png",
            "__sb_icon_orcid.png",
            "__sb_icon_simpleicon_x.png",
            "__sb_icon_bullet.png",
            "__sb_icon_bookmark.png",
        ] {
            let bytes = std::fs::read(dir.path.join(asset))
                .unwrap_or_else(|e| panic!("missing staged asset {asset}: {e}"));
            assert!(bytes.starts_with(png_sig), "invalid PNG header for {asset}");
        }

        let prepared_main = dir.read("cv.tex");
        assert!(prepared_main.contains("\\documentclass{article}"));
        assert!(prepared_main.contains("\\addbibresource{own-bib.bib}"));
        assert!(!prepared_main.contains("\\title{Curriculum Vitae}"));
        assert!(!prepared_main.contains("\\begin{tabular}"));
        assert!(prepared_main.contains(
            "SCIENCEBATCHCVNAME:Paulo Roberto Figueroa Torrez, Ph.D. \\includegraphics[width=3.2cm]{avatar.png}"
        ));
        assert!(prepared_main.contains(
            "SCIENCEBATCHCVCONTACT:\\includegraphics[height=0.85em]{__sb_icon_envelope-regular.png}\\ \\href{mailto:paulo@example.com}{paulo@example.com} SCIENCEBATCHHSPACE \\includegraphics[height=0.85em]{__sb_icon_phone.png}\\ +591 70000000"
        ));
        assert!(prepared_main.contains(
            "\\includegraphics[height=0.85em]{__sb_icon_simpleicon_x.png}\\ @paulo SCIENCEBATCHHSPACE \\includegraphics[height=0.85em]{__sb_icon_bullet.png}\\ Awards"
        ));
        assert!(prepared_main.contains("\\input{education}"));
        assert!(!prepared_main.contains("\\makerubric{education}"));
        assert!(!prepared_main.contains("\\printbibliography"));

        let prepared_edu = dir.read("education.tex");
        assert!(!prepared_edu.contains("\\prefix"));
        assert!(!prepared_edu.contains("\\begin{tabular}"));
        assert!(prepared_edu.contains("\\section*{Education}\n\nSCIENCEBATCHSWISHBAR"));
        assert!(prepared_edu.contains("\\subsection*{Degrees}"));
        assert!(prepared_edu.contains("\\subsection*{Certifications}"));
        assert!(prepared_edu.contains(
            "SCIENCEBATCHCVENTRY:2020 -- 2024 SCIENCEBATCHTAB \\includegraphics[height=0.82em]{__sb_icon_bookmark.png} SCIENCEBATCHTAB \\textbf{Ph.D. in Physics}, University A. \\newline Thesis on quantum optics. \\newline Second paragraph note."
        ));
        assert!(prepared_edu.contains(
            "SCIENCEBATCHCVENTRY: SCIENCEBATCHTAB \\includegraphics[height=0.82em]{__sb_icon_bookmark.png} SCIENCEBATCHTAB Independent Fellowship"
        ));
        assert!(prepared_edu.contains(
            "SCIENCEBATCHCVENTRY:2019 SCIENCEBATCHTAB \\includegraphics[height=0.82em]{__sb_icon_bookmark.png} SCIENCEBATCHTAB Optics Certificate"
        ));

        let prepared_pubs = dir.read("publications.tex");
        assert!(!prepared_pubs.contains("\\prefix"));
        assert!(prepared_pubs.contains("\\section*{Publications}\n\nSCIENCEBATCHSWISHBAR"));
        assert!(prepared_pubs.contains("\\nocite{*}"));
        assert!(!prepared_pubs.contains("\\printbibliography"));
        assert_eq!(
            prepared_pubs.matches("SCIENCEBATCHREFSPLACEHOLDER").count(),
            1
        );
        assert_eq!(info.header_contact_line_count, 1);
        assert!(info.has_inline_icons);
        assert!(prepared_main.contains("SCIENCEBATCHHEADERCLEAR"));
        assert!(lua_src.contains("SCIENCEBATCHHEADERCLEAR"));
        assert!(lua_src.contains("CVHeaderClear"));
    }

    #[test]
    fn strip_tex_comments_handles_escaped_and_double_backslashes() {
        let input = "Hello 100\\% world % strip me\nNext \\\\ % comment after newline\nKeep \\\\\\% kept percent\nPlain line\n";
        let stripped = strip_tex_comments(input);
        assert_eq!(
            stripped,
            "Hello 100\\% world \nNext \\\\ \nKeep \\\\\\% kept percent\nPlain line\n"
        );
    }

    #[test]
    fn curve_header_emits_clear_marker_and_contact_line_count_only_with_photo() {
        let dir = TestStagingDir::new("header-clear");
        dir.write("avatar.png", "PNGDATA");
        dir.write(
            "cv.tex",
            r#"
\documentclass{curve}
\leftheader{
  {\Large Alice Smith}
  % comment between makefields must not break inline line
  \makefield{\faEnvelope}{alice@example.com}
  % another comment-only line
  \makefield{\faPhone}{+1 555 0199} \\
  \makefield{\faGithub}{github.com/alice}
}
\photo[r]{avatar}
\begin{document}
\makeheaders
\end{document}
"#,
        );
        let info = prepare_staged_latex_project(&dir.path, Path::new("cv.tex")).expect("prepare");
        assert_eq!(info.photo_rel_path.as_deref(), Some("avatar.png"));
        assert_eq!(info.header_contact_line_count, 2);
        let prepared = dir.read("cv.tex");
        assert!(prepared.contains("SCIENCEBATCHCVCONTACT:\\includegraphics[height=0.85em]{__sb_icon_envelope.png}\\ alice@example.com SCIENCEBATCHHSPACE \\includegraphics[height=0.85em]{__sb_icon_phone.png}\\ +1 555 0199\n\nSCIENCEBATCHCVCONTACT:\\includegraphics[height=0.85em]{__sb_icon_github.png}\\ github.com/alice\n\nSCIENCEBATCHHEADERCLEAR"));

        // Zero contact lines with photo still emits SCIENCEBATCHHEADERCLEAR after CVNAME
        dir.write(
            "cv_noline.tex",
            r#"
\documentclass{curve}
\leftheader{{\Large Alice Smith}}
\photo[r]{avatar}
\begin{document}
\makeheaders
\end{document}
"#,
        );
        let info_zero = prepare_staged_latex_project(&dir.path, Path::new("cv_noline.tex"))
            .expect("prepare zero contact");
        assert_eq!(info_zero.header_contact_line_count, 0);
        let prepared_zero = dir.read("cv_noline.tex");
        assert!(prepared_zero.contains(
            "SCIENCEBATCHCVNAME:Alice Smith \\includegraphics[width=3.2cm]{avatar.png}\n\nSCIENCEBATCHHEADERCLEAR"
        ));

        // Without photo, SCIENCEBATCHHEADERCLEAR is NOT emitted
        dir.write(
            "cv_nophoto.tex",
            r#"
\documentclass{curve}
\leftheader{
  {\Large Alice Smith}
  \makefield{\faEnvelope}{alice@example.com}
}
\begin{document}
\makeheaders
\end{document}
"#,
        );
        let info_nophoto = prepare_staged_latex_project(&dir.path, Path::new("cv_nophoto.tex"))
            .expect("prepare no photo");
        assert_eq!(info_nophoto.header_contact_line_count, 1);
        assert!(!dir.read("cv_nophoto.tex").contains("SCIENCEBATCHHEADERCLEAR"));
    }

    #[test]
    fn non_curve_rewrites_universal_icons_and_injects_graphicx() {
        let dir = TestStagingDir::new("non-curve-icons");
        dir.write(
            "sec.tex",
            r#"
\section{Links}
Icon in include: \orcidicon{} and \faEnvelope[regular].
"#,
        );
        dir.write(
            "main.tex",
            r#"
\documentclass{article}
\newcommand{\mybadge}{\faStar}
\begin{document}
\section{Profile}
% \faTwitter should stay commented out
Code: \faGithub, Brand: \simpleicon{x}, Author: \orcidlink{0000-0001-2345-6789}.
\input{sec}
\end{document}
"#,
        );

        let info = prepare_staged_latex_project(&dir.path, Path::new("main.tex"))
            .expect("prepare non-curve icons");
        assert!(!info.is_curve);
        assert!(info.has_inline_icons);
        assert!(info.use_numbered_sections);

        let prepared = dir.read("main.tex");
        assert!(prepared.contains("\\usepackage{graphicx}\n\\begin{document}"));
        assert!(prepared.contains("\\newcommand{\\mybadge}{\\faStar}"));
        assert!(prepared.contains("% \\faTwitter should stay commented out"));
        assert!(prepared.contains("\\includegraphics[height=0.85em]{__sb_icon_github.png}"));
        assert!(prepared.contains("\\includegraphics[height=0.85em]{__sb_icon_simpleicon_x.png}"));
        assert!(prepared.contains("\\includegraphics[height=0.85em]{__sb_icon_orcid.png}\\ \\href{https://orcid.org/0000-0001-2345-6789}{0000-0001-2345-6789}"));

        let prepared_sec = dir.read("sec.tex");
        assert!(prepared_sec.contains("\\includegraphics[height=0.85em]{__sb_icon_orcid.png}"));
        assert!(prepared_sec.contains("\\includegraphics[height=0.85em]{__sb_icon_envelope-regular.png}"));

        let png_sig = b"\x89PNG\r\n\x1a\n";
        for icon in [
            "__sb_icon_github.png",
            "__sb_icon_simpleicon_x.png",
            "__sb_icon_orcid.png",
            "__sb_icon_envelope-regular.png",
        ] {
            let bytes = std::fs::read(dir.path.join(icon)).expect("read staged icon");
            assert!(bytes.starts_with(png_sig));
        }
    }

    #[test]
    fn latex_auto_rasterizes_pdf_and_svg_figures() {
        let dir = TestStagingDir::new("latex-vector-figs");
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 80"><rect width="120" height="80" fill="#16a34a"/></svg>"##;
        let pdf_bytes = include_bytes!("../../vendor/tectonic/tests/tex-outputs/the_letter_a.pdf");

        dir.write_bytes("figures/chart.svg", svg);
        dir.write_bytes("diagrams/plot.pdf", pdf_bytes);
        dir.write_bytes("extless.svg", svg);
        dir.write_bytes("prefer_raster.svg", svg);
        dir.write("prefer_raster.png", "PNGDATA");

        dir.write(
            "main.tex",
            r#"
\documentclass{article}
\begin{document}
\includegraphics[width=0.8\textwidth]{figures/chart.svg}
\includegraphics{diagrams/plot.pdf}
\includegraphics{extless}
\includegraphics{prefer_raster}
\includegraphics{__sb_icon_keep.png}
\end{document}
"#,
        );

        let info = prepare_staged_latex_project(&dir.path, Path::new("main.tex"))
            .expect("prepare latex figures");
        assert!(!info.has_inline_icons);

        let prepared = dir.read("main.tex");
        assert!(prepared.contains("\\usepackage{graphicx}\n\\begin{document}"));
        assert!(prepared.contains("\\includegraphics[width=0.8\\textwidth]{__sb_fig_1.png}"));
        assert!(prepared.contains("\\includegraphics{__sb_fig_2.png}"));
        assert!(prepared.contains("\\includegraphics{__sb_fig_3.png}"));
        assert!(prepared.contains("\\includegraphics{prefer_raster.png}"));
        assert!(prepared.contains("\\includegraphics{__sb_icon_keep.png}"));

        let png_sig = b"\x89PNG\r\n\x1a\n";
        for fig in ["__sb_fig_1.png", "__sb_fig_2.png", "__sb_fig_3.png"] {
            let bytes = std::fs::read(dir.path.join(fig)).expect("read rasterized figure");
            assert!(bytes.starts_with(png_sig));
        }
    }

    #[test]
    fn extract_latex_source_fonts_and_numbered_sections_detect_packages_and_fontspec() {
        let dir = TestStagingDir::new("fonts-and-sections");
        dir.write(
            "theme.sty",
            r#"
\RequirePackage{cochineal}
\RequirePackage{cabin}
\newcommand{\rubricfont}[1]{#1}
\rubricfont{\Large\bfseries\sffamily}
"#,
        );
        let main_pkg = r#"
\documentclass{curve}
\usepackage{theme}
\begin{document}
\section*{Education}
\end{document}
"#;
        dir.write("cv.tex", main_pkg);

        let (body_font, heading_font, heading_sans) =
            extract_latex_source_fonts(&dir.path, main_pkg);
        assert_eq!(body_font.as_deref(), Some("Cochineal"));
        assert_eq!(heading_font.as_deref(), Some("Cabin"));
        assert_eq!(heading_sans, Some(true));
        assert!(!has_unstarred_latex_section(main_pkg));

        let main_fontspec = r#"
\documentclass{article}
\usepackage{fontspec}
\setmainfont[Ligatures=TeX]{Libertinus Serif}
\setsansfont{Inter}
\titleformat{\section}{\large\sffamily\bfseries}{\thesection}{1em}{}
\begin{document}
% \section{Commented}
\section*[Short]{Unnumbered}
\section[Intro]{Introduction}
\end{document}
"#;
        let (body2, heading2, sans2) = extract_latex_source_fonts(&dir.path, main_fontspec);
        assert_eq!(body2.as_deref(), Some("Libertinus Serif"));
        assert_eq!(heading2.as_deref(), Some("Inter"));
        assert_eq!(sans2, Some(true));
        assert!(has_unstarred_latex_section(main_fontspec));
        assert!(!has_unstarred_latex_section(
            "% \\section{Ignored}\n\\section*{Only Starred}\n"
        ));
    }

    #[test]
    fn prepare_staged_typst_project_extracts_metadata_and_rasterizes_vectors() {
        let dir = TestStagingDir::new("typst-prep");
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 60"><rect width="100" height="60" fill="#dc2626"/></svg>"##;
        let pdf_bytes = include_bytes!("../../vendor/tectonic/tests/tex-outputs/the_letter_a.pdf");

        dir.write_bytes("assets/diagram.svg", svg);
        dir.write_bytes("chapter_fig.pdf", pdf_bytes);
        dir.write(
            "sections/chapter.typ",
            r#"
= Resultados
#figure(
  image("../chapter_fig.pdf", width: 70%),
  caption: [Curva de calibración],
)
"#,
        );
        dir.write(
            "main.typ",
            r#"
// #set text(lang: "fr", font: "Ignored")
#set text(font: ("Libertinus Serif", "DejaVu Serif"), lang: "es")
#set heading(numbering: "1.1")

= Introducción
#image("assets/diagram.svg", width: 80%)
#include "sections/chapter.typ"
"#,
        );

        let info = prepare_staged_typst_project(&dir.path, Path::new("main.typ"))
            .expect("prepare typst");
        assert!(!info.is_curve);
        assert_eq!(info.detected_language, "es-ES");
        assert!(info.use_numbered_sections);
        assert_eq!(
            info.source_body_font.as_deref(),
            Some("Libertinus Serif")
        );

        let prepared_main = dir.read("main.typ");
        assert!(prepared_main.contains(r#"#image("__sb_fig_1.png", width: 80%)"#));

        let prepared_chapter = dir.read("sections/chapter.typ");
        assert!(prepared_chapter.contains(r#"image("__sb_fig_2.png", width: 70%)"#));

        let png_sig = b"\x89PNG\r\n\x1a\n";
        assert!(std::fs::read(dir.path.join("__sb_fig_1.png"))
            .expect("read fig 1")
            .starts_with(png_sig));
        assert!(std::fs::read(dir.path.join("__sb_fig_2.png"))
            .expect("read fig 2")
            .starts_with(png_sig));

        // Verify fallback language scoring and numbering: none in Typst
        dir.write(
            "fallback.typ",
            r#"
#set text(font: "Inter")
#set heading(numbering: none)
= Investigación
La investigación en la universidad para los proyectos de ingeniería y educación con sus publicaciones.
"#,
        );
        let fallback_info = prepare_staged_typst_project(&dir.path, Path::new("fallback.typ"))
            .expect("prepare typst fallback");
        assert_eq!(fallback_info.detected_language, "es-ES");
        assert!(!fallback_info.use_numbered_sections);
        assert_eq!(fallback_info.source_body_font.as_deref(), Some("Inter"));
    }

    #[test]
    fn prepare_staged_latex_project_respects_excluded_fullonly_for_photo() {
        let dir = TestStagingDir::new("fullonly");
        dir.write("avatar.jpg", "JPGDATA");
        dir.write(
            "cv.tex",
            r#"
\documentclass{curve}
\excludecomment{fullonly}
\leftheader{
  {\Large Jane Doe}
  \makefield{\faEnvelope}{jane@example.com}
}
\begin{fullonly}
\photo[r]{avatar}
\end{fullonly}
\begin{document}
\makeheaders
\end{document}
"#,
        );

        let info =
            prepare_staged_latex_project(&dir.path, Path::new("cv.tex")).expect("prepare fullonly");
        assert!(info.is_curve);
        assert_eq!(info.photo_rel_path, None);
        let prepared = dir.read("cv.tex");
        assert!(!prepared.contains("avatar.jpg"));
        assert!(!prepared.contains("\\begin{tabular}"));
        assert!(prepared.contains(
            "SCIENCEBATCHCVNAME:Jane Doe\n\nSCIENCEBATCHCVCONTACT:\\includegraphics[height=0.85em]{__sb_icon_envelope.png}\\ jane@example.com"
        ));

        // Verify a later \includecomment{fullonly} overrides \excludecomment{fullonly}.
        dir.write(
            "cv.tex",
            r#"
\documentclass{curve}
\excludecomment{fullonly}
\includecomment{fullonly}
\leftheader{
  {\Large Jane Doe}
  \makefield{\faEnvelope}{jane@example.com}
}
\begin{fullonly}
\photo[r]{avatar}
\end{fullonly}
\begin{document}
\makeheaders
\end{document}
"#,
        );
        let info_included =
            prepare_staged_latex_project(&dir.path, Path::new("cv.tex")).expect("prepare included");
        assert!(info_included.is_curve);
        assert_eq!(info_included.photo_rel_path.as_deref(), Some("avatar.jpg"));
        let prepared_included = dir.read("cv.tex");
        assert!(prepared_included.contains(
            "SCIENCEBATCHCVNAME:Jane Doe \\includegraphics[width=3.2cm]{avatar.jpg}"
        ));
        assert!(!prepared_included.contains("\\begin{tabular}"));
    }

    #[test]
    fn leftheader_groups_inline_vs_multiline_makefields_and_unwraps_texttt() {
        let dir = TestStagingDir::new("header-grouping");
        dir.write(
            "cv.tex",
            r#"
\documentclass{curve}
\definecolor{MarkerColour}{HTML}{D92B2B}
\definecolor{SwishLineColour}{HTML}{2B6CB0}
\leftheader{
  {\LARGE Jane Doe}
  \makefield{\faEnvelope}{\texttt{\href{mailto:jane@example.com}{jane@example.com}}}
  \makefield{\faPhone}{\texttt{+1 555 0100}}

  \makefield{\faLinkedin}{\href{https://linkedin.com/in/jane}{\texttt{linkedin.com/in/jane}}} \\
  \makefield{\faGithub}{\href{https://github.com/jane}{github.com/jane}} \par
  \makefield{\faGlobe}{https://jane.dev}
}
\begin{document}
\makeheaders
\end{document}
"#,
        );

        let info = prepare_staged_latex_project(&dir.path, Path::new("cv.tex"))
            .expect("prepare header grouping");
        assert_eq!(info.marker_color.as_deref(), Some("D92B2B"));
        assert_eq!(info.swish_color.as_deref(), Some("2B6CB0"));

        // Verify marker icon PNG actually uses MarkerColour (#D92B2B -> red > blue).
        let env_png = std::fs::read(dir.path.join("__sb_icon_envelope.png")).expect("read icon");
        let env_px = tiny_skia::Pixmap::decode_png(&env_png).expect("decode icon");
        assert!(
            env_px
                .pixels()
                .iter()
                .any(|p| p.alpha() > 0 && p.red() > p.blue()),
            "expected MarkerColour red tint on envelope icon"
        );

        let prepared = dir.read("cv.tex");
        assert!(!prepared.contains("\\texttt"));
        assert!(prepared.contains(
            "SCIENCEBATCHCVCONTACT:\\includegraphics[height=0.85em]{__sb_icon_envelope.png}\\ \\href{mailto:jane@example.com}{jane@example.com} SCIENCEBATCHHSPACE \\includegraphics[height=0.85em]{__sb_icon_phone.png}\\ +1 555 0100\n\nSCIENCEBATCHCVCONTACT:\\includegraphics[height=0.85em]{__sb_icon_linkedin.png}\\ \\href{https://linkedin.com/in/jane}{linkedin.com/in/jane}\n\nSCIENCEBATCHCVCONTACT:\\includegraphics[height=0.85em]{__sb_icon_github.png}\\ \\href{https://github.com/jane}{github.com/jane}\n\nSCIENCEBATCHCVCONTACT:\\includegraphics[height=0.85em]{__sb_icon_globe.png}\\ https://jane.dev"
        ));
    }

    #[test]
    fn rubrics_handle_prefix_empty_long_keys_and_justifying() {
        let dir = TestStagingDir::new("rubric-variants");
        dir.write(
            "skills.tex",
            r#"
\begin{rubric}{Technical Skills}
\entry*[\textbf{Programming Languages}] Rust, TypeScript, Python
\entry*[Tools] Git, Docker
\end{rubric}
"#,
        );
        dir.write(
            "referee.tex",
            r#"
\prefix{}
\begin{rubric}{Referees}
\entry*[Prof. Alice Smith] Department of Physics, University X
\end{rubric}
"#,
        );
        dir.write(
            "cv.tex",
            r#"
\documentclass{curve}
\begin{document}
\justifying
Experienced systems engineer focusing on reproducible scientific computing.

\justifying
\makerubric{skills}
\makerubric{referee}
\justifying
\end{document}
"#,
        );

        prepare_staged_latex_project(&dir.path, Path::new("cv.tex"))
            .expect("prepare rubric variants");

        let prepared_main = dir.read("cv.tex");
        assert!(!prepared_main.contains("\\justifying"));
        assert!(prepared_main.contains(
            "SCIENCEBATCHJUSTIFIED:Experienced systems engineer focusing on reproducible scientific computing."
        ));
        assert_eq!(prepared_main.matches("SCIENCEBATCHJUSTIFIED:").count(), 1);

        let prepared_skills = dir.read("skills.tex");
        assert!(!prepared_skills.contains("\\begin{tabular}"));
        assert!(prepared_skills.contains(
            "SCIENCEBATCHCVENTRYWIDE:\\textbf{Programming Languages} SCIENCEBATCHTAB \\includegraphics[height=0.82em]{__sb_icon_bookmark.png} SCIENCEBATCHTAB Rust, TypeScript, Python"
        ));
        assert!(prepared_skills.contains(
            "SCIENCEBATCHCVENTRYWIDE:Tools SCIENCEBATCHTAB \\includegraphics[height=0.82em]{__sb_icon_bookmark.png} SCIENCEBATCHTAB Git, Docker"
        ));

        let prepared_referee = dir.read("referee.tex");
        assert!(!prepared_referee.contains("\\prefix"));
        assert!(!prepared_referee.contains("\\begin{tabular}"));
        assert!(!prepared_referee.contains("__sb_icon_bookmark.png"));
        assert!(prepared_referee.contains(
            "SCIENCEBATCHCVENTRYNOICON:Prof. Alice Smith SCIENCEBATCHTAB Department of Physics, University X"
        ));
    }

    #[test]
    fn detect_document_language_handles_spanish_override_rubrics_and_non_curve() {
        let dir = TestStagingDir::new("lang-detect");
        dir.write(
            "experiencia.tex",
            r#"
\begin{rubric}{Experiencia Profesional}
\entry*[2021 -- 2024] Investigador en la Universidad Mayor de San Andrés, Ingeniería de Sistemas. Docencia en el área de investigación y publicaciones para la facultad.
\end{rubric}
"#,
        );
        let spanish_curve = r#"
\documentclass[a4paper,10pt,english]{curve}
\leftheader{
  {\Large Carlos Mendoza}
  \makefield{\faEnvelope}{\href{mailto:carlos@example.com}{carlos@example.com}}
  \makefield{\faGithub}{\href{https://github.com/carlos}{github.com/carlos}}
}
\begin{document}
\makeheaders
\makerubric{experiencia}
\end{document}
"#;
        dir.write("cv.tex", spanish_curve);
        let info_es =
            prepare_staged_latex_project(&dir.path, Path::new("cv.tex")).expect("prepare spanish");
        assert_eq!(info_es.detected_language, "es-ES");

        // Non-curve Spanish document via babel option (short body)
        let dir_non_curve = TestStagingDir::new("lang-non-curve");
        let babel_article = r#"
\documentclass{article}
\usepackage[spanish]{babel}
\begin{document}
Resumen breve.
\end{document}
"#;
        dir_non_curve.write("main.tex", babel_article);
        let info_babel = prepare_staged_latex_project(&dir_non_curve.path, Path::new("main.tex"))
            .expect("prepare babel");
        assert!(!info_babel.is_curve);
        assert_eq!(info_babel.detected_language, "es-ES");

        // Direct detect_document_language calls for Portuguese, French, German, and English default
        assert_eq!(
            detect_document_language(
                &dir_non_curve.path,
                r"\documentclass{article}\begin{document}Pesquisa em engenharia na universidade com foco em educação e dados da equipe.\end{document}",
                ""
            ),
            "pt-BR"
        );
        assert_eq!(
            detect_document_language(
                &dir_non_curve.path,
                r"\documentclass{article}\begin{document}Recherche dans le laboratoire avec des projets pour la université.\end{document}",
                ""
            ),
            "fr-FR"
        );
        assert_eq!(
            detect_document_language(
                &dir_non_curve.path,
                r"\documentclass{article}\begin{document}Forschung und Entwicklung für die Universität mit neuen Methoden.\end{document}",
                ""
            ),
            "de-DE"
        );
        assert_eq!(
            detect_document_language(
                &dir_non_curve.path,
                r"\documentclass{article}\begin{document}Minimal text.\end{document}",
                ""
            ),
            "en-US"
        );
    }

    #[test]
    fn unwraps_resizebox_scalebox_and_normalizes_table_colspecs() {
        let src = r#"
\documentclass{article}
\newcolumntype{L}{>{\raggedright\arraybackslash}X}
\newcolumntype{C}{>{\centering\arraybackslash}X}
\newcolumntype{R}{>{\raggedleft\arraybackslash}X}
\begin{document}
% \resizebox{\textwidth}{!}{\begin{tabular}{X}\end{tabular}}
\resizebox{\textwidth}{!}{%
  \fbox{\begin{tabularx}{\textwidth}{L C R S[table-format=1.2]}
  A & B & C & 1.23 \\
  \end{tabularx}}%
}
\resizebox*{0.8\linewidth}{!}{\scalebox{0.9}[1.1]{\makebox[\textwidth][c]{\adjustbox{max width=\textwidth}{\begin{tabular}[t]{|*{2}{>{\bfseries}l}|m{2cm}|b{3cm}|S|}
1 & 2 & 3 & 4 & 5 \\
\end{tabular}}}}}
\begin{longtable}[c]{lcccr}
x & y & z & w & v \\
\end{longtable}
\begin{tabular*}{\linewidth}{@{} l c r @{}}
a & b & c \\
\end{tabular*}
\end{document}
"#;

        let dir = TestStagingDir::new("wrappers-tables");
        dir.write("main.tex", src);
        prepare_staged_latex_project(&dir.path, Path::new("main.tex"))
            .expect("prepare wrappers and tables");

        let prepared = dir.read("main.tex");
        assert!(prepared.contains("% \\resizebox{\\textwidth}{!}{\\begin{tabular}{X}\\end{tabular}}"));
        assert_eq!(prepared.matches("\\resizebox{").count(), 1);
        assert!(!prepared.contains("\\resizebox*{"));
        assert!(!prepared.contains("\\scalebox{"));
        assert!(!prepared.contains("\\makebox["));
        assert!(!prepared.contains("\\adjustbox{"));
        assert!(!prepared.contains("\\fbox{"));

        assert!(prepared.contains("\\begin{tabularx}{\\textwidth}{lcrr}"));
        assert!(prepared.contains("\\begin{tabular}[t]{|ll|p{2cm}|p{3cm}|r|}"));
        assert!(prepared.contains("\\begin{longtable}[c]{lcccr}"));
        assert!(prepared.contains("\\begin{tabular*}{\\linewidth}{lcr}"));
    }

    #[test]
    fn resolves_graphicspath_extensionless_and_windows_backslash_images() {
        let dir = TestStagingDir::new("graphicspath-images");
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 80 40"><rect width="80" height="40" fill="#2563eb"/></svg>"##;

        dir.write("assets/sample.png", "PNGDATA");
        dir.write_bytes("assets/vector_only.svg", svg);
        dir.write("sections/local.png", "LOCALPNG");
        dir.write(
            "sections/ch1.tex",
            r#"
\section{Chapter One}
\resizebox{\textwidth}{!}{\includegraphics{local.png}}
\begin{tabularx}{\textwidth}{X S}
k & 42 \\
\end{tabularx}
"#,
        );
        dir.write(
            "main.tex",
            r#"
\documentclass{article}
% \graphicspath{{ignored/}}
\graphicspath{{./}{assets/}{../outside/}}
\begin{document}
\includegraphics{sample.png}
\includegraphics{sample}
\includegraphics{vector_only}
\includegraphics{assets\sample.png}
\input{sections/ch1}
\end{document}
"#,
        );

        let gpaths = extract_latex_graphics_paths(&dir.read("main.tex"));
        assert_eq!(gpaths, vec![PathBuf::new(), PathBuf::from("assets")]);

        prepare_staged_latex_project(&dir.path, Path::new("main.tex"))
            .expect("prepare graphicspath and includes");

        let prepared_main = dir.read("main.tex");
        assert_eq!(
            prepared_main.matches("\\includegraphics{assets/sample.png}").count(),
            3
        );
        assert!(prepared_main.contains("\\includegraphics{__sb_fig_1.png}"));

        let prepared_ch1 = dir.read("sections/ch1.tex");
        assert!(!prepared_ch1.contains("\\resizebox"));
        assert!(prepared_ch1.contains("\\includegraphics{sections/local.png}"));
        assert!(prepared_ch1.contains("\\begin{tabularx}{\\textwidth}{lr}"));
    }

    #[test]
    fn typst_normalizes_root_relative_and_named_first_images() {
        let dir = TestStagingDir::new("typst-named-images");
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 80 40"><rect width="80" height="40" fill="#16a34a"/></svg>"##;

        dir.write_bytes("assets/diagram.svg", svg);
        dir.write("assets/sample.png", "PNGDATA");
        dir.write("sections/local.png", "LOCALPNG");
        dir.write(
            "sections/part.typ",
            r#"
= Part
#image("local.png")
#image(path: "/assets/sample.png", alt: "keep.png")
"#,
        );
        dir.write(
            "main.typ",
            r#"
= Title
#image(width: 80%, "assets/diagram.svg")
#image(path: "/assets/sample.png")
#image("assets\\sample.png", alt: "do-not-touch.png")
#include "sections/part.typ"
"#,
        );

        prepare_staged_typst_project(&dir.path, Path::new("main.typ")).expect("prepare typst");

        let prepared_main = dir.read("main.typ");
        assert!(prepared_main.contains(r#"#image(width: 80%, "__sb_fig_1.png")"#));
        assert!(prepared_main.contains(r#"#image(path: "assets/sample.png")"#));
        assert!(prepared_main.contains(r#"#image("assets/sample.png", alt: "do-not-touch.png")"#));

        let prepared_part = dir.read("sections/part.typ");
        assert!(prepared_part.contains(r#"#image("sections/local.png")"#));
        assert!(prepared_part.contains(r#"#image(path: "assets/sample.png", alt: "keep.png")"#));
    }

    #[test]
    fn extracts_latex_paragraph_rules_and_references_heading() {
        let dir = TestStagingDir::new("latex-par-rules");
        dir.write(
            "sections/refs.tex",
            r#"
\setlength{\parindent}{1.5em}
\section*{Referencias}
"#,
        );
        dir.write(
            "main.tex",
            r#"
\documentclass{article}
\usepackage[parfill]{parskip}
\onehalfspacing
\raggedright
% \doublespacing
\setlength{\parskip}{8pt}
\begin{document}
Hello world.
\input{sections/refs}
\end{document}
"#,
        );

        let info = prepare_staged_latex_project(&dir.path, Path::new("main.tex"))
            .expect("prepare latex par rules");
        assert_eq!(info.source_justify, Some(false));
        assert_eq!(info.source_line_spacing_multiple, Some(1.5));
        assert_eq!(info.source_first_line_indent_pt, Some(16.5));
        assert_eq!(info.source_paragraph_spacing_pt, Some(8.0));
        assert!(info.has_explicit_references_heading);

        // Verify parskip default (0 indent, 6pt spacing) and \linespread
        let dir2 = TestStagingDir::new("latex-parskip-linespread");
        dir2.write(
            "main.tex",
            r#"
\documentclass{article}
\usepackage{parskip}
\linespread{1.25}
\begin{document}
\begin{table}\raggedright\end{table}
\section{Introduction}
Body.
\end{document}
"#,
        );
        let info2 = prepare_staged_latex_project(&dir2.path, Path::new("main.tex"))
            .expect("prepare latex parskip");
        assert_eq!(info2.source_justify, None);
        assert_eq!(info2.source_line_spacing_multiple, Some(1.5));
        assert_eq!(info2.source_first_line_indent_pt, Some(0.0));
        assert_eq!(info2.source_paragraph_spacing_pt, Some(6.0));
        assert!(!info2.has_explicit_references_heading);
    }

    #[test]
    fn extracts_typst_par_rules_and_references_heading() {
        let dir = TestStagingDir::new("typst-par-rules");
        dir.write(
            "sections/bib.typ",
            r#"
= Bibliografía <refs>
"#,
        );
        dir.write(
            "main.typ",
            r#"
#set par(justify: true, first-line-indent: 1.5em, spacing: 10pt, leading: 0.5em)
// #set par(justify: false)
= Intro
Hello.
#include "sections/bib.typ"
"#,
        );

        let info = prepare_staged_typst_project(&dir.path, Path::new("main.typ"))
            .expect("prepare typst par rules");
        assert_eq!(info.source_justify, Some(true));
        assert_eq!(info.source_first_line_indent_pt, Some(16.5));
        assert_eq!(info.source_paragraph_spacing_pt, Some(10.0));
        // leading = 0.5em = 5.5pt -> (5.5 + 11.0) / 11.0 = 1.5
        assert_eq!(info.source_line_spacing_multiple, Some(1.5));
        assert!(info.has_explicit_references_heading);
    }

    #[test]
    fn extract_typst_accent_color_skips_grayscale_and_comments() {
        let src = r##"
// rgb("#ff0000")
#set text(fill: rgb("#0f172a"))
#let border = rgb("#cbd5e1")
#let brand = rgb( "#2563eb" )
#let secondary = rgb('#dc2626')
"##;
        assert_eq!(extract_typst_accent_color(src).as_deref(), Some("2563EB"));

        let single_quoted = r##"#let accent = rgb('#16a34a')"##;
        assert_eq!(
            extract_typst_accent_color(single_quoted).as_deref(),
            Some("16A34A")
        );

        let grayscale_only = r##"#let a = rgb("#111111") #let b = rgb("#e2e8f0")"##;
        assert_eq!(extract_typst_accent_color(grayscale_only), None);
    }

    #[test]
    fn prepare_staged_typst_project_writes_lua_filter_and_extracts_accent_color() {
        let dir = TestStagingDir::new("typst-filter-accent");
        dir.write(
            "main.typ",
            r##"
#let border = rgb("#cbd5e1")
#let ink = rgb("#0f172a")
#let accent = rgb("#2563eb")
#align(center)[
  *Documento de Prueba* \
  Subtítulo \
  Autor
]
"##,
        );

        let info = prepare_staged_typst_project(&dir.path, Path::new("main.typ"))
            .expect("prepare typst");
        assert_eq!(info.accent_color.as_deref(), Some("2563EB"));
        let expected_filter = dir.path.join(TYPST_LUA_FILTER_FILENAME);
        assert_eq!(info.lua_filter_path.as_ref(), Some(&expected_filter));
        let lua_contents = std::fs::read_to_string(&expected_filter).expect("read typst lua");
        assert!(lua_contents.contains("TypstCalloutAccent"));
        assert!(lua_contents.contains("CenteredBlock"));
        assert!(lua_contents.contains("RightAlignedBlock"));
    }
}
