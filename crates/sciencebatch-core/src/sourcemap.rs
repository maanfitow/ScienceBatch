use serde::{Deserialize, Serialize};

use crate::types::{PdfSourceBox, PdfSourceMap};

pub const CONTAINMENT_TOLERANCE_PT: f64 = 2.0;
pub const MAX_PROXIMITY_DISTANCE_PT: f64 = 24.0;
pub const FORWARD_FALLBACK_MAX_LINE_DELTA: usize = 3;

/// Source file location returned by reverse PDF-to-source hit-testing.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceHit {
    pub file: String,
    pub line: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<usize>,
}

/// PDF bounding box returned by forward source-to-PDF lookup.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PdfTargetBox {
    pub page: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub line: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<usize>,
    pub level: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FindSourceLocationRequest {
    pub source_map: PdfSourceMap,
    pub page_num: usize,
    pub x_pt: f64,
    pub y_pt: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FindPdfLocationsRequest {
    pub source_map: PdfSourceMap,
    pub file: String,
    pub line: usize,
}

fn box_area(b: &PdfSourceBox) -> f64 {
    f64::from(b.w).max(0.0) * f64::from(b.h).max(0.0)
}

fn level_rank(level: u8) -> u8 {
    if level == 0 {
        0
    } else {
        1
    }
}

fn contains_point(b: &PdfSourceBox, x_pt: f64, y_pt: f64, tolerance: f64) -> bool {
    let x = f64::from(b.x);
    let y = f64::from(b.y);
    let w = f64::from(b.w);
    let h = f64::from(b.h);
    x_pt >= x - tolerance
        && x_pt <= x + w + tolerance
        && y_pt >= y - tolerance
        && y_pt <= y + h + tolerance
}

fn distance_to_box(b: &PdfSourceBox, x_pt: f64, y_pt: f64) -> f64 {
    let x = f64::from(b.x);
    let y = f64::from(b.y);
    let w = f64::from(b.w);
    let h = f64::from(b.h);
    let dx = if x_pt < x {
        x - x_pt
    } else if x_pt > x + w {
        x_pt - (x + w)
    } else {
        0.0
    };
    let dy = if y_pt < y {
        y - y_pt
    } else if y_pt > y + h {
        y_pt - (y + h)
    } else {
        0.0
    };
    dx.hypot(dy)
}

fn is_preferred_containing_box(candidate: &PdfSourceBox, current_best: &PdfSourceBox) -> bool {
    let candidate_rank = level_rank(candidate.level);
    let best_rank = level_rank(current_best.level);
    if candidate_rank != best_rank {
        return candidate_rank < best_rank;
    }
    box_area(candidate) < box_area(current_best)
}

fn normalize_map_path(raw: &str) -> String {
    let mut normalized = raw.replace('\\', "/");
    while let Some(stripped) = normalized.strip_prefix("./") {
        normalized = stripped.to_string();
    }
    while normalized.contains("//") {
        normalized = normalized.replace("//", "/");
    }
    normalized
}

fn matching_file_indices(files: &[String], target_raw: &str) -> Vec<u32> {
    let target = normalize_map_path(target_raw);
    if target.is_empty() {
        return Vec::new();
    }

    let exact: Vec<u32> = files
        .iter()
        .enumerate()
        .filter(|(_, entry)| normalize_map_path(entry) == target)
        .map(|(idx, _)| idx as u32)
        .collect();
    if !exact.is_empty() {
        return exact;
    }

    let target_suffix = format!("/{target}");
    files
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            let norm = normalize_map_path(entry);
            let entry_suffix = format!("/{norm}");
            norm.ends_with(&target_suffix) || target.ends_with(&entry_suffix)
        })
        .map(|(idx, _)| idx as u32)
        .collect()
}

/// Finds the best matching source location for a point `(x_pt, y_pt)` on `page_num`.
/// Prefers level-0 containing boxes with smallest area, then level-1 containing boxes,
/// and falls back to the nearest box within `24 pt`.
pub fn find_source_location(
    source_map: &PdfSourceMap,
    page_num: usize,
    x_pt: f64,
    y_pt: f64,
) -> Option<SourceHit> {
    if !x_pt.is_finite() || !y_pt.is_finite() {
        return None;
    }
    let page = source_map.pages.iter().find(|entry| entry.page == page_num)?;
    if page.boxes.is_empty() {
        return None;
    }

    let mut best_containing: Option<&PdfSourceBox> = None;
    for b in &page.boxes {
        if source_map.files.get(b.file_idx as usize).is_none() {
            continue;
        }
        if !contains_point(b, x_pt, y_pt, CONTAINMENT_TOLERANCE_PT) {
            continue;
        }
        if best_containing.is_none_or(|best| is_preferred_containing_box(b, best)) {
            best_containing = Some(b);
        }
    }

    let mut selected = best_containing;
    if selected.is_none() {
        let mut best_distance = f64::INFINITY;
        for b in &page.boxes {
            if source_map.files.get(b.file_idx as usize).is_none() {
                continue;
            }
            let distance = distance_to_box(b, x_pt, y_pt);
            if distance > MAX_PROXIMITY_DISTANCE_PT {
                continue;
            }
            let better = match selected {
                None => true,
                Some(best) => {
                    distance < best_distance - 1e-6
                        || ((distance - best_distance).abs() <= 1e-6
                            && is_preferred_containing_box(b, best))
                }
            };
            if better {
                selected = Some(b);
                best_distance = distance;
            }
        }
    }

    let chosen = selected?;
    let file = source_map.files.get(chosen.file_idx as usize)?.clone();
    Some(SourceHit {
        file,
        line: chosen.line,
        column: chosen.column.filter(|c| *c > 0),
    })
}

/// Finds PDF target boxes corresponding to a source `(file, line)` position.
/// Uses exact normalized path matching first, falling back to separator-bounded suffix
/// matching. Returns exact line matches if present, otherwise nearest boxes within
/// `FORWARD_FALLBACK_MAX_LINE_DELTA` lines.
pub fn find_pdf_locations(
    source_map: &PdfSourceMap,
    file: &str,
    line: usize,
) -> Vec<PdfTargetBox> {
    if line == 0 || source_map.files.is_empty() || source_map.pages.is_empty() {
        return Vec::new();
    }
    let indices = matching_file_indices(&source_map.files, file);
    if indices.is_empty() {
        return Vec::new();
    }

    let mut exact = Vec::new();
    let mut best_delta: Option<usize> = None;
    let mut nearest_line: Option<usize> = None;

    for page in &source_map.pages {
        for b in &page.boxes {
            if !indices.contains(&b.file_idx) {
                continue;
            }
            if b.line == line {
                exact.push(PdfTargetBox {
                    page: page.page,
                    x: b.x,
                    y: b.y,
                    w: b.w,
                    h: b.h,
                    line: b.line,
                    column: b.column.filter(|c| *c > 0),
                    level: b.level,
                });
            } else if exact.is_empty() {
                let delta = b.line.abs_diff(line);
                if delta <= FORWARD_FALLBACK_MAX_LINE_DELTA
                    && best_delta.is_none_or(|best| delta < best)
                {
                    best_delta = Some(delta);
                    nearest_line = Some(b.line);
                }
            }
        }
    }

    let mut results = if !exact.is_empty() {
        exact
    } else if let Some(target_line) = nearest_line {
        let mut fallback = Vec::new();
        for page in &source_map.pages {
            for b in &page.boxes {
                if indices.contains(&b.file_idx) && b.line == target_line {
                    fallback.push(PdfTargetBox {
                        page: page.page,
                        x: b.x,
                        y: b.y,
                        w: b.w,
                        h: b.h,
                        line: b.line,
                        column: b.column.filter(|c| *c > 0),
                        level: b.level,
                    });
                }
            }
        }
        fallback
    } else {
        Vec::new()
    };

    results.sort_by_key(|item| {
        (
            level_rank(item.level),
            item.page,
            item.y.to_bits(),
            item.x.to_bits(),
        )
    });
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::PdfSourcePage;

    fn sample_map() -> PdfSourceMap {
        PdfSourceMap {
            files: vec![
                "/project/main.tex".to_string(),
                "chapters/intro.tex".to_string(),
            ],
            pages: vec![PdfSourcePage {
                page: 1,
                width_pt: 595.0,
                height_pt: 842.0,
                boxes: vec![
                    // Large level-1 container
                    PdfSourceBox {
                        x: 50.0,
                        y: 100.0,
                        w: 400.0,
                        h: 100.0,
                        file_idx: 0,
                        line: 10,
                        column: None,
                        level: 1,
                    },
                    // Smaller level-0 box inside
                    PdfSourceBox {
                        x: 60.0,
                        y: 110.0,
                        w: 80.0,
                        h: 20.0,
                        file_idx: 0,
                        line: 12,
                        column: Some(5),
                        level: 0,
                    },
                    // Smaller level-0 box nested even tighter
                    PdfSourceBox {
                        x: 62.0,
                        y: 112.0,
                        w: 20.0,
                        h: 12.0,
                        file_idx: 0,
                        line: 12,
                        column: Some(8),
                        level: 0,
                    },
                    // Box in second file
                    PdfSourceBox {
                        x: 50.0,
                        y: 300.0,
                        w: 120.0,
                        h: 14.0,
                        file_idx: 1,
                        line: 25,
                        column: Some(0),
                        level: 0,
                    },
                ],
            }],
        }
    }

    #[test]
    fn reverse_lookup_prefers_smallest_level0_and_handles_tolerance_and_proximity() {
        let map = sample_map();

        // Inside both level-0 boxes and level-1 -> picks smallest level-0
        let hit = find_source_location(&map, 1, 65.0, 115.0).unwrap();
        assert_eq!(hit.file, "/project/main.tex");
        assert_eq!(hit.line, 12);
        assert_eq!(hit.column, Some(8));

        // Within 2pt tolerance of box on line 25 (column 0 omitted)
        let tol_hit = find_source_location(&map, 1, 48.5, 305.0).unwrap();
        assert_eq!(tol_hit.file, "chapters/intro.tex");
        assert_eq!(tol_hit.line, 25);
        assert_eq!(tol_hit.column, None);

        // Proximity fallback within 24pt
        let near_hit = find_source_location(&map, 1, 50.0, 320.0).unwrap();
        assert_eq!(near_hit.file, "chapters/intro.tex");
        assert_eq!(near_hit.line, 25);

        // Out of proximity range (>24pt)
        assert_eq!(find_source_location(&map, 1, 50.0, 600.0), None);

        // Non-finite coords and missing page
        assert_eq!(find_source_location(&map, 1, f64::NAN, 115.0), None);
        assert_eq!(find_source_location(&map, 2, 65.0, 115.0), None);
    }

    #[test]
    fn forward_lookup_handles_exact_fallback_and_path_normalization() {
        let map = sample_map();

        // Exact match with normalized Windows/relative path suffix
        let exact = find_pdf_locations(&map, r".\chapters\intro.tex", 25);
        assert_eq!(exact.len(), 1);
        assert_eq!(exact[0].page, 1);
        assert_eq!(exact[0].line, 25);

        // Suffix match against absolute entry in map
        let suffix_exact = find_pdf_locations(&map, "main.tex", 12);
        assert_eq!(suffix_exact.len(), 2);
        assert_eq!(suffix_exact[0].level, 0);

        // Nearest-line fallback within delta 3
        let fallback = find_pdf_locations(&map, "/project/main.tex", 14);
        assert_eq!(fallback.len(), 2);
        assert_eq!(fallback[0].line, 12);

        // Outside fallback delta (>3)
        assert!(find_pdf_locations(&map, "/project/main.tex", 50).is_empty());
    }
}
