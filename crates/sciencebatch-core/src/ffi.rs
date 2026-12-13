#[cfg(feature = "typst")]
use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::diagnostics::latex_parser::parse_latex_log;
use crate::fs::archive::{export_project_to_zip, import_project_from_zip};
use crate::fs::project::read_dir_recursive;
use crate::types::{CompileResponse, DiagnosticItem, FileItem};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CoreCapabilities {
    pub version: String,
    pub typst: bool,
    pub latex_tectonic: bool,
    pub worker_subprocess: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CoreProjectFile {
    pub path: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CoreCompileRequest {
    pub engine: String,
    pub main_file: String,
    #[serde(default)]
    pub files: Vec<CoreProjectFile>,
}

/// Returns the enabled compile/core capabilities for this build of `sciencebatch-core`.
pub fn core_capabilities() -> CoreCapabilities {
    CoreCapabilities {
        version: env!("CARGO_PKG_VERSION").to_string(),
        typst: cfg!(feature = "typst"),
        latex_tectonic: cfg!(feature = "latex-tectonic"),
        worker_subprocess: cfg!(feature = "worker-subprocess"),
    }
}

/// Serializes [`core_capabilities`] as JSON for FFI/UniFFI consumers.
pub fn core_capabilities_json() -> String {
    serde_json::to_string(&core_capabilities()).unwrap_or_else(|_| "{}".to_string())
}

fn ffi_error_response(message: String, file: Option<String>, suggestion: &str) -> CompileResponse {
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

/// Compiles an in-memory project snapshot without host filesystem dependencies.
pub fn compile_project_snapshot(request: &CoreCompileRequest) -> CompileResponse {
    if request.engine.eq_ignore_ascii_case("typst") {
        #[cfg(feature = "typst")]
        {
            let mut files = BTreeMap::new();
            for entry in &request.files {
                files.insert(entry.path.clone(), entry.bytes.clone());
            }
            crate::compiler::compile_typst_snapshot(&request.main_file, &files)
        }
        #[cfg(not(feature = "typst"))]
        {
            ffi_error_response(
                "Typst engine is not enabled in this sciencebatch-core build.".into(),
                Some(request.main_file.clone()),
                "Rebuild sciencebatch-core with the 'typst' feature enabled.",
            )
        }
    } else if request.engine.eq_ignore_ascii_case("latex") {
        ffi_error_response(
            "In-memory LaTeX compilation requires the desktop host Tectonic driver.".into(),
            Some(request.main_file.clone()),
            "Use Typst for pure-Rust offline compilation or run LaTeX on a desktop host.",
        )
    } else {
        ffi_error_response(
            format!("Unsupported compilation engine '{}'.", request.engine),
            Some(request.main_file.clone()),
            "Specify 'typst' or 'latex' as the compilation engine.",
        )
    }
}

/// Parses a JSON [`CoreCompileRequest`], executes [`compile_project_snapshot`],
/// and returns a serialized [`CompileResponse`] without panicking on invalid input.
pub fn compile_project_snapshot_json(request_json: &str) -> String {
    let response = match serde_json::from_str::<CoreCompileRequest>(request_json) {
        Ok(request) => compile_project_snapshot(&request),
        Err(err) => ffi_error_response(
            format!("Invalid CoreCompileRequest JSON: {err}"),
            None,
            "Provide valid JSON matching CoreCompileRequest.",
        ),
    };
    serde_json::to_string(&response).unwrap_or_else(|err| {
        serde_json::to_string(&ffi_error_response(
            format!("Failed to serialize CompileResponse: {err}"),
            None,
            "Check compiler response serialization.",
        ))
        .unwrap_or_else(|_| "{\"pdf_bytes\":[],\"success\":false,\"errors\":[],\"warnings\":[],\"raw_log\":\"Serialization failure\"}".to_string())
    })
}

/// Parses a raw LaTeX compiler log into structured error and warning diagnostics.
pub fn parse_latex_diagnostics(log: &str) -> (Vec<DiagnosticItem>, Vec<DiagnosticItem>) {
    parse_latex_log(log, 0, "main.tex", None, None)
}

/// Lists the project file tree starting at `root_dir`.
pub fn list_project_tree(root_dir: &str) -> Result<Vec<FileItem>, String> {
    read_dir_recursive(Path::new(root_dir))
        .map_err(|err| format!("fs.io_failed: Failed to list project tree '{root_dir}': {err}"))
}

/// Exports a project directory (or single source document fallback) into a ZIP archive.
pub fn export_project_zip(
    dest_path: &str,
    project_dir: Option<&str>,
    source_content: Option<&str>,
    engine: Option<&str>,
) -> Result<(), String> {
    export_project_to_zip(dest_path, project_dir, source_content, engine)
}

/// Imports a ZIP archive under `dest_dir` and returns the extracted project file tree.
pub fn import_project_zip(zip_path: &str, dest_dir: &str) -> Result<Vec<FileItem>, String> {
    let imported_dir = import_project_from_zip(zip_path, dest_dir, None)?;
    list_project_tree(&imported_dir)
}
