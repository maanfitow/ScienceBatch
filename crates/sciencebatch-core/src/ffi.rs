#[cfg(feature = "typst")]
use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::comments::{
    self, CommentAuthorKind, CommentThreadStatus, CreateCommentThreadInput,
};
use crate::completion::{
    self, CompletionRequest, CompletionResponse, HoverRequest, HoverResponse,
};
use crate::diagnostics::latex_parser::parse_latex_log;
use crate::fs::archive::{export_project_to_zip, import_project_from_zip};
use crate::fs::project::read_dir_recursive;
use crate::outline::{self, OutlineRequest, OutlineResponse};
use crate::sourcemap::{
    self, FindPdfLocationsRequest, FindSourceLocationRequest, PdfTargetBox, SourceHit,
};
use crate::types::{CompileResponse, FileItem, PdfSourceMap};

use crate::types::DiagnosticItem;

fn default_none<T>() -> Option<T> {
    None
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FfiResult<T> {
    pub ok: bool,
    #[serde(default = "default_none", skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
    #[serde(default = "default_none", skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl<T: Serialize> FfiResult<T> {
    fn from_result(result: Result<T, String>) -> String {
        let payload = match result {
            Ok(data) => Self {
                ok: true,
                data: Some(data),
                error: None,
            },
            Err(error) => Self {
                ok: false,
                data: None,
                error: Some(error),
            },
        };
        serde_json::to_string(&payload).unwrap_or_else(|err| {
            format!(
                "{{\"ok\":false,\"error\":{}}}",
                serde_json::to_string(&format!("ffi.serialization_failed: {err}"))
                    .unwrap_or_else(|_| "\"ffi.serialization_failed\"".to_string())
            )
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CoreCapabilities {
    pub version: String,
    pub typst: bool,
    pub latex_tectonic: bool,
    pub worker_subprocess: bool,
    pub completion: bool,
    pub comments: bool,
    pub sourcemap: bool,
    pub outline: bool,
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
        completion: true,
        comments: true,
        sourcemap: true,
        outline: true,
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

/// Computes context-aware autocompletion items for a LaTeX or Typst document.
pub fn complete_document(request: &CompletionRequest) -> CompletionResponse {
    completion::complete_document(request)
}

/// Parses a JSON [`CompletionRequest`] and returns a serialized [`CompletionResponse`]
/// without panicking on invalid input.
pub fn complete_document_json(request_json: &str) -> String {
    let response = match serde_json::from_str::<CompletionRequest>(request_json) {
        Ok(request) => completion::complete_document(&request),
        Err(_) => CompletionResponse {
            items: Vec::new(),
            trigger_context: "invalid_request".to_string(),
        },
    };
    serde_json::to_string(&response)
        .unwrap_or_else(|_| "{\"items\":[],\"triggerContext\":\"serialization_error\"}".to_string())
}

/// Computes hover documentation for LaTeX commands and environments.
pub fn hover_document(request: &HoverRequest) -> Option<HoverResponse> {
    completion::hover_document(request)
}

/// Parses a JSON [`HoverRequest`] and returns a serialized `Option<HoverResponse>`
/// without panicking on invalid input.
pub fn hover_document_json(request_json: &str) -> String {
    let response = serde_json::from_str::<HoverRequest>(request_json)
        .ok()
        .and_then(|request| completion::hover_document(&request));
    serde_json::to_string(&response).unwrap_or_else(|_| "null".to_string())
}

/// Extracts custom LaTeX macro names from `.cls`, `.sty`, or source text.
pub fn extract_latex_macros(source: &str) -> Vec<String> {
    completion::extract_latex_macros(source)
}

/// Extracts BibTeX entry keys from `.bib` or document source text.
pub fn extract_bibtex_keys(source: &str) -> Vec<String> {
    completion::extract_bibtex_keys(source)
}

// ---------------------------------------------------------------------------
// Comments FFI façade (Package A)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListCommentsFfiRequest {
    pub project_root: String,
    #[serde(default)]
    pub file_path: Option<String>,
    #[serde(default)]
    pub status: Option<CommentThreadStatus>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateCommentThreadFfiRequest {
    pub project_root: String,
    pub input: CreateCommentThreadInput,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplyCommentThreadFfiRequest {
    pub project_root: String,
    pub thread_id: String,
    pub author: String,
    pub author_kind: CommentAuthorKind,
    pub body: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditCommentMessageFfiRequest {
    pub project_root: String,
    pub thread_id: String,
    pub message_id: String,
    pub body: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetCommentThreadStatusFfiRequest {
    pub project_root: String,
    pub thread_id: String,
    pub status: CommentThreadStatus,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteCommentThreadFfiRequest {
    pub project_root: String,
    pub thread_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteCommentMessageFfiRequest {
    pub project_root: String,
    pub thread_id: String,
    pub message_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileCommentsFfiRequest {
    pub project_root: String,
    pub file_path: String,
    pub content: String,
    #[serde(default)]
    pub persist: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameCommentPathsFfiRequest {
    pub project_root: String,
    pub old_path: String,
    pub new_path: String,
}

pub fn list_project_comments_json(request_json: &str) -> String {
    let res = serde_json::from_str::<ListCommentsFfiRequest>(request_json)
        .map_err(|err| format!("comments.invalid_request: {err}"))
        .and_then(|req| {
            comments::list_comments(Path::new(&req.project_root), req.file_path.as_deref(), req.status)
        });
    FfiResult::from_result(res)
}

pub fn create_comment_thread_json(request_json: &str) -> String {
    let res = serde_json::from_str::<CreateCommentThreadFfiRequest>(request_json)
        .map_err(|err| format!("comments.invalid_request: {err}"))
        .and_then(|req| comments::add_comment_thread(Path::new(&req.project_root), req.input));
    FfiResult::from_result(res)
}

pub fn reply_comment_thread_json(request_json: &str) -> String {
    let res = serde_json::from_str::<ReplyCommentThreadFfiRequest>(request_json)
        .map_err(|err| format!("comments.invalid_request: {err}"))
        .and_then(|req| {
            comments::reply_comment_thread(
                Path::new(&req.project_root),
                &req.thread_id,
                &req.author,
                req.author_kind,
                &req.body,
            )
        });
    FfiResult::from_result(res)
}

pub fn edit_comment_message_json(request_json: &str) -> String {
    let res = serde_json::from_str::<EditCommentMessageFfiRequest>(request_json)
        .map_err(|err| format!("comments.invalid_request: {err}"))
        .and_then(|req| {
            comments::edit_comment_message(
                Path::new(&req.project_root),
                &req.thread_id,
                &req.message_id,
                &req.body,
            )
        });
    FfiResult::from_result(res)
}

pub fn set_comment_thread_status_json(request_json: &str) -> String {
    let res = serde_json::from_str::<SetCommentThreadStatusFfiRequest>(request_json)
        .map_err(|err| format!("comments.invalid_request: {err}"))
        .and_then(|req| {
            comments::set_comment_thread_status(
                Path::new(&req.project_root),
                &req.thread_id,
                req.status,
            )
        });
    FfiResult::from_result(res)
}

pub fn delete_comment_thread_json(request_json: &str) -> String {
    let res = serde_json::from_str::<DeleteCommentThreadFfiRequest>(request_json)
        .map_err(|err| format!("comments.invalid_request: {err}"))
        .and_then(|req| comments::delete_comment_thread(Path::new(&req.project_root), &req.thread_id));
    FfiResult::from_result(res)
}

pub fn delete_comment_message_json(request_json: &str) -> String {
    let res = serde_json::from_str::<DeleteCommentMessageFfiRequest>(request_json)
        .map_err(|err| format!("comments.invalid_request: {err}"))
        .and_then(|req| {
            comments::delete_comment_message(
                Path::new(&req.project_root),
                &req.thread_id,
                &req.message_id,
            )
        });
    FfiResult::from_result(res)
}

pub fn reconcile_project_comments_json(request_json: &str) -> String {
    let res = serde_json::from_str::<ReconcileCommentsFfiRequest>(request_json)
        .map_err(|err| format!("comments.invalid_request: {err}"))
        .and_then(|req| {
            comments::reconcile_comments_for_file(
                Path::new(&req.project_root),
                &req.file_path,
                &req.content,
                req.persist,
            )
        });
    FfiResult::from_result(res)
}

pub fn rename_comment_file_paths_json(request_json: &str) -> String {
    let res = serde_json::from_str::<RenameCommentPathsFfiRequest>(request_json)
        .map_err(|err| format!("comments.invalid_request: {err}"))
        .and_then(|req| {
            comments::rename_comment_file_paths(
                Path::new(&req.project_root),
                &req.old_path,
                &req.new_path,
            )
        });
    FfiResult::from_result(res)
}

// ---------------------------------------------------------------------------
// Bidirectional PDF <-> source map FFI façade (Package B)
// ---------------------------------------------------------------------------

pub fn find_source_location(
    source_map: &PdfSourceMap,
    page_num: usize,
    x_pt: f64,
    y_pt: f64,
) -> Option<SourceHit> {
    sourcemap::find_source_location(source_map, page_num, x_pt, y_pt)
}

pub fn find_source_location_json(request_json: &str) -> String {
    let hit = serde_json::from_str::<FindSourceLocationRequest>(request_json)
        .ok()
        .and_then(|req| {
            sourcemap::find_source_location(&req.source_map, req.page_num, req.x_pt, req.y_pt)
        });
    serde_json::to_string(&hit).unwrap_or_else(|_| "null".to_string())
}

pub fn find_pdf_locations(
    source_map: &PdfSourceMap,
    file: &str,
    line: usize,
) -> Vec<PdfTargetBox> {
    sourcemap::find_pdf_locations(source_map, file, line)
}

pub fn find_pdf_locations_json(request_json: &str) -> String {
    let boxes = serde_json::from_str::<FindPdfLocationsRequest>(request_json)
        .ok()
        .map(|req| sourcemap::find_pdf_locations(&req.source_map, &req.file, req.line))
        .unwrap_or_default();
    serde_json::to_string(&boxes).unwrap_or_else(|_| "[]".to_string())
}

// ---------------------------------------------------------------------------
// Document outline parser FFI façade (Package C)
// ---------------------------------------------------------------------------

pub fn parse_document_outline(request: &OutlineRequest) -> OutlineResponse {
    outline::build_outline_response(request)
}

pub fn parse_document_outline_json(request_json: &str) -> String {
    let response = match serde_json::from_str::<OutlineRequest>(request_json) {
        Ok(request) => outline::build_outline_response(&request),
        Err(_) => OutlineResponse {
            items: Vec::new(),
            tree: Vec::new(),
            active_id: None,
        },
    };
    serde_json::to_string(&response)
        .unwrap_or_else(|_| "{\"items\":[],\"tree\":[]}".to_string())
}
