use crate::compiler::embedded::{SAMPLE_BIB, SAMPLE_GIF, SAMPLE_PNG};
use crate::diagnostics::typst_parser::parse_typst_diagnostics;
use crate::types::{CompileResponse, DiagnosticItem};
use std::path::Path;

static SYSTEM_FONTS: std::sync::OnceLock<typst_embed::FontSet> = std::sync::OnceLock::new();

fn scan_dir_for_fonts(dir: &Path, files: &mut Vec<Vec<u8>>, max_depth: usize) {
    if max_depth == 0 {
        return;
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                scan_dir_for_fonts(&path, files, max_depth - 1);
            } else if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
                if ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf") {
                    if let Ok(bytes) = std::fs::read(&path) {
                        files.push(bytes);
                    }
                }
            }
        }
    }
}

pub fn get_system_font_set() -> typst_embed::FontSet {
    SYSTEM_FONTS
        .get_or_init(|| {
            let mut font_files = Vec::new();

            #[cfg(target_os = "linux")]
            {
                let font_roots = [
                    Path::new("/usr/share/fonts/truetype"),
                    Path::new("/usr/share/fonts/opentype"),
                    Path::new("/usr/share/fonts/dejavu"),
                    Path::new("/usr/local/share/fonts"),
                ];
                for root in &font_roots {
                    scan_dir_for_fonts(root, &mut font_files, 3);
                }
                if let Ok(home) = std::env::var("HOME") {
                    let user_fonts = Path::new(&home).join(".local/share/fonts");
                    scan_dir_for_fonts(&user_fonts, &mut font_files, 2);
                    let user_fonts_old = Path::new(&home).join(".fonts");
                    scan_dir_for_fonts(&user_fonts_old, &mut font_files, 2);
                }
            }

            #[cfg(target_os = "windows")]
            {
                if let Ok(windir) = std::env::var("WINDIR") {
                    let win_fonts = Path::new(&windir).join("Fonts");
                    scan_dir_for_fonts(&win_fonts, &mut font_files, 2);
                } else {
                    scan_dir_for_fonts(Path::new("C:\\Windows\\Fonts"), &mut font_files, 2);
                }
            }

            #[cfg(target_os = "macos")]
            {
                let mac_roots = [
                    Path::new("/System/Library/Fonts"),
                    Path::new("/Library/Fonts"),
                ];
                for root in &mac_roots {
                    scan_dir_for_fonts(root, &mut font_files, 2);
                }
                if let Ok(home) = std::env::var("HOME") {
                    let user_fonts = Path::new(&home).join("Library/Fonts");
                    scan_dir_for_fonts(&user_fonts, &mut font_files, 2);
                }
            }

            typst_embed::FontSet::bundled_plus_font_files(font_files)
        })
        .clone()
}

fn load_project_files_into_builder(
    mut builder: typst_embed::ProjectBuilder,
    base_dir: &Path,
    current_dir: &Path,
    main_filename: &str,
) -> typst_embed::ProjectBuilder {
    if let Ok(entries) = std::fs::read_dir(current_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();

            if name.starts_with('.') && name != ".sciencebatch.json" {
                continue;
            }

            if path.is_dir() {
                builder = load_project_files_into_builder(builder, base_dir, &path, main_filename);
            } else if path.is_file() {
                if let Ok(rel) = path.strip_prefix(base_dir) {
                    let rel_str = rel.to_string_lossy().replace('\\', "/");
                    if rel_str == main_filename || rel_str == format!("./{main_filename}") {
                        continue;
                    }
                    if let Ok(bytes) = std::fs::read(&path) {
                        builder = builder.file(rel_str, bytes);
                    }
                }
            }
        }
    }
    builder
}

/// Executes in-memory compilation of Typst documents using the native typst-embed engine.
pub fn compile_typst_to_pdf(
    typst_source: &str,
    project_dir: Option<&str>,
    main_file: Option<&str>,
) -> CompileResponse {
    let font_set = get_system_font_set();

    let env = match typst_embed::RenderEnvironment::builder()
        .font_set(font_set)
        .build()
    {
        Ok(e) => e,
        Err(err) => {
            return CompileResponse {
                pdf_bytes: Vec::new(),
                success: false,
                errors: vec![DiagnosticItem {
                    severity: "error".into(),
                    message: format!("Typst environment error: {err}"),
                    line: None,
                    file: None,
                    suggestion: Some("Verify Typst embedded environment initialization.".into()),
                    suggestion_code: None,
                    suggestion_params: None,
                }],
                warnings: Vec::new(),
                raw_log: format!("Typst Environment Error: {err}"),
                source_map: None,
            };
        }
    };

    let main_name = main_file.unwrap_or("main.typ");
    let mut builder = typst_embed::Project::builder(main_name)
        .source_file(main_name, typst_source)
        .file("assets/sample.png", SAMPLE_PNG.to_vec())
        .file("sample.png", SAMPLE_PNG.to_vec())
        .file("assets/sample.gif", SAMPLE_GIF.to_vec())
        .file("sample.gif", SAMPLE_GIF.to_vec())
        .file("references.bib", SAMPLE_BIB.to_vec());

    if let Some(dir) = project_dir {
        let base_path = Path::new(dir);
        if base_path.is_dir() {
            builder = load_project_files_into_builder(builder, base_path, base_path, main_name);
        }
    }

    let project = match builder.build() {
        Ok(p) => p,
        Err(err) => {
            return CompileResponse {
                pdf_bytes: Vec::new(),
                success: false,
                errors: vec![DiagnosticItem {
                    severity: "error".into(),
                    message: format!("Typst project error: {err}"),
                    line: None,
                    file: main_file.map(|s| s.to_string()),
                    suggestion: Some("Check Typst entrypoint structure.".into()),
                    suggestion_code: None,
                    suggestion_params: None,
                }],
                warnings: Vec::new(),
                raw_log: format!("Typst Project Error: {err}"),
                source_map: None,
            };
        }
    };

    match crate::compiler::typst_sourcemap::compile_and_extract_typst(&project, &env) {
        Ok((pdf_bytes, source_map)) => CompileResponse {
            pdf_bytes,
            success: true,
            errors: Vec::new(),
            warnings: Vec::new(),
            raw_log: "Typst document compiled successfully in RAM VFS.".to_string(),
            source_map: Some(source_map),
        },
        Err(err) => {
            let (errors, raw_log) = parse_typst_diagnostics(err, main_file);
            CompileResponse {
                pdf_bytes: Vec::new(),
                success: false,
                errors,
                warnings: Vec::new(),
                raw_log,
                source_map: None,
            }
        }
    }
}

fn normalize_snapshot_relative_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().replace('\\', "/");
    let stripped = trimmed.strip_prefix("./").unwrap_or(&trimmed);
    if stripped.is_empty() {
        return Err("Snapshot file path cannot be empty.".into());
    }
    if stripped.starts_with('/')
        || stripped.as_bytes().get(1) == Some(&b':')
        || stripped.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(format!("Snapshot file path '{raw}' must be a clean relative path."));
    }
    Ok(stripped.to_string())
}

fn typst_snapshot_error(message: String, file: Option<String>, suggestion: &str) -> CompileResponse {
    CompileResponse {
        pdf_bytes: Vec::new(),
        success: false,
        errors: vec![DiagnosticItem {
            severity: "error".into(),
            message: message.clone(),
            line: None,
            file,
            suggestion: Some(suggestion.into()),
            suggestion_code: None,
            suggestion_params: None,
        }],
        warnings: Vec::new(),
        raw_log: message,
        source_map: None,
    }
}

/// Compiles a Typst project purely from an in-memory file snapshot without
/// reading from the host filesystem (safe for mobile/sandboxed FFI consumers).
pub fn compile_typst_snapshot(
    main_file: &str,
    files: &std::collections::BTreeMap<String, Vec<u8>>,
) -> CompileResponse {
    let normalized_main = match normalize_snapshot_relative_path(main_file) {
        Ok(path) => path,
        Err(err) => {
            return typst_snapshot_error(
                err,
                Some(main_file.to_string()),
                "Pass a valid relative main Typst file path such as 'main.typ'.",
            );
        }
    };

    let mut normalized_files = std::collections::BTreeMap::<String, Vec<u8>>::new();
    for (raw_path, bytes) in files {
        match normalize_snapshot_relative_path(raw_path) {
            Ok(rel_path) => {
                normalized_files.insert(rel_path, bytes.clone());
            }
            Err(err) => {
                return typst_snapshot_error(
                    err,
                    Some(raw_path.clone()),
                    "Remove absolute paths or '..' segments from the snapshot.",
                );
            }
        }
    }

    let Some(main_bytes) = normalized_files.get(&normalized_main) else {
        return typst_snapshot_error(
            format!("Main Typst file '{normalized_main}' was not found in snapshot."),
            Some(normalized_main),
            "Include the main Typst source file in the snapshot.",
        );
    };

    let main_source = match std::str::from_utf8(main_bytes) {
        Ok(text) => text,
        Err(err) => {
            return typst_snapshot_error(
                format!("Main Typst file '{normalized_main}' is not valid UTF-8: {err}"),
                Some(normalized_main),
                "Ensure the main Typst source file is UTF-8 encoded.",
            );
        }
    };

    let font_set = get_system_font_set();
    let env = match typst_embed::RenderEnvironment::builder()
        .font_set(font_set)
        .build()
    {
        Ok(e) => e,
        Err(err) => {
            return typst_snapshot_error(
                format!("Typst environment error: {err}"),
                None,
                "Verify Typst embedded environment initialization.",
            );
        }
    };

    let mut builder = typst_embed::Project::builder(&normalized_main)
        .source_file(&normalized_main, main_source)
        .file("assets/sample.png", SAMPLE_PNG.to_vec())
        .file("sample.png", SAMPLE_PNG.to_vec())
        .file("assets/sample.gif", SAMPLE_GIF.to_vec())
        .file("sample.gif", SAMPLE_GIF.to_vec())
        .file("references.bib", SAMPLE_BIB.to_vec());

    for (rel_path, bytes) in &normalized_files {
        if rel_path == &normalized_main {
            continue;
        }
        builder = builder.file(rel_path.clone(), bytes.clone());
    }

    let project = match builder.build() {
        Ok(p) => p,
        Err(err) => {
            return typst_snapshot_error(
                format!("Typst project error: {err}"),
                Some(normalized_main),
                "Check Typst entrypoint structure.",
            );
        }
    };

    match crate::compiler::typst_sourcemap::compile_and_extract_typst(&project, &env) {
        Ok((pdf_bytes, source_map)) => CompileResponse {
            pdf_bytes,
            success: true,
            errors: Vec::new(),
            warnings: Vec::new(),
            raw_log: "Typst document compiled successfully in RAM VFS.".to_string(),
            source_map: Some(source_map),
        },
        Err(err) => {
            let (errors, raw_log) = parse_typst_diagnostics(err, Some(&normalized_main));
            CompileResponse {
                pdf_bytes: Vec::new(),
                success: false,
                errors,
                warnings: Vec::new(),
                raw_log,
                source_map: None,
            }
        }
    }
}
