#[cfg(not(feature = "typst"))]
use crate::types::DiagnosticItem;
use crate::types::{CompileResponse, WorkerRequest};
use std::io::{Read, Write};

#[cfg(not(feature = "typst"))]
fn engine_disabled_response(engine: &str) -> CompileResponse {
    let message = format!("Compilation engine '{engine}' is not enabled in this build.");
    CompileResponse {
        pdf_bytes: Vec::new(),
        success: false,
        errors: vec![DiagnosticItem {
            severity: "error".into(),
            message: message.clone(),
            line: None,
            file: None,
            suggestion: Some("Enable the corresponding crate feature when building sciencebatch-core.".into()),
            suggestion_code: None,
            suggestion_params: None,
        }],
        warnings: Vec::new(),
        raw_log: message,
        source_map: None,
    }
}

/// Standalone entry point executed when the binary is launched with `--compile-worker`.
pub fn run_compiler_worker_with_latex<F>(latex_compiler: F)
where
    F: FnOnce(&str, Option<&str>, Option<&str>) -> CompileResponse,
{
    let mut input = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut input) {
        eprintln!("Error reading compiler worker stdin: {e}");
        std::process::exit(1);
    }

    let response = if let Ok(req) = serde_json::from_str::<WorkerRequest>(&input) {
        if req.engine.eq_ignore_ascii_case("typst") {
            #[cfg(feature = "typst")]
            {
                super::typst::compile_typst_to_pdf(
                    &req.source,
                    req.project_dir.as_deref(),
                    req.main_file.as_deref(),
                )
            }
            #[cfg(not(feature = "typst"))]
            {
                let _ = req;
                engine_disabled_response("typst")
            }
        } else {
            latex_compiler(
                &req.source,
                req.project_dir.as_deref(),
                req.main_file.as_deref(),
            )
        }
    } else {
        latex_compiler(&input, None, None)
    };

    match serde_json::to_vec(&response) {
        Ok(json_bytes) => {
            let mut stdout = std::io::stdout().lock();
            let _ = stdout.write_all(&json_bytes);
            let _ = stdout.flush();
            std::process::exit(0);
        }
        Err(e) => {
            eprintln!("Failed to serialize compile response: {e}");
            std::process::exit(1);
        }
    }
}
