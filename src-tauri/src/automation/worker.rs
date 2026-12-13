use super::{
    AutomationError, ProjectSnapshot, PublicDiagnostic, SnapshotFileKind, MAX_ASSET_BYTES,
    MAX_ENTRIES, MAX_LOG_BYTES, MAX_PDF_BYTES, MAX_PROTOCOL_BYTES, MAX_SNAPSHOT_BYTES,
    MAX_TEXT_BYTES,
};
use crate::types::{CompileResponse, DiagnosticItem};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::OwnedSemaphorePermit;

const MAX_WORKER_ERROR_BYTES: usize = 1024 * 1024;
const PROGRESS_PREFIX: &[u8] = b"SCIENCEBATCH_PROGRESS ";

#[derive(Debug, Clone, Deserialize)]
pub struct WorkerProgressEvent {
    pub code: String,
    pub resource: String,
    pub count: usize,
}

pub type WorkerProgressCallback = Arc<dyn Fn(WorkerProgressEvent) + Send + Sync>;

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
struct WorkerRequest<'a> {
    schema_version: u32,
    engine: &'a str,
    main_file: &'a str,
    files: Vec<WorkerFile<'a>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    allow_resource_download: bool,
}
#[derive(Serialize)]
struct WorkerFile<'a> {
    path: &'a str,
    kind: &'a str,
    data: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkerResponse {
    schema_version: u32,
    success: bool,
    #[serde(default)]
    pdf_base64: String,
    #[serde(default)]
    errors: Vec<DiagnosticItem>,
    #[serde(default)]
    warnings: Vec<DiagnosticItem>,
    #[serde(default)]
    raw_log: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_map: Option<crate::types::PdfSourceMap>,
    #[serde(default)]
    worker_error: Option<WorkerFailure>,
}

#[derive(Deserialize, Serialize)]
struct WorkerFailure {
    code: String,
    message: String,
    exit_code: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    details: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    diagnostics: Vec<PublicDiagnostic>,
}

#[allow(dead_code)]
pub async fn run_worker(
    snapshot: &ProjectSnapshot,
    timeout: Duration,
    cancellation: Arc<AtomicBool>,
    permit: OwnedSemaphorePermit,
) -> Result<CompileResponse, AutomationError> {
    run_worker_with_options(snapshot, timeout, cancellation, permit, false).await
}

pub async fn run_worker_with_options(
    snapshot: &ProjectSnapshot,
    timeout: Duration,
    cancellation: Arc<AtomicBool>,
    permit: OwnedSemaphorePermit,
    allow_resource_download: bool,
) -> Result<CompileResponse, AutomationError> {
    run_worker_with_progress(
        snapshot,
        timeout,
        cancellation,
        permit,
        allow_resource_download,
        None,
    )
    .await
}

pub async fn run_worker_with_progress(
    snapshot: &ProjectSnapshot,
    timeout: Duration,
    cancellation: Arc<AtomicBool>,
    permit: OwnedSemaphorePermit,
    allow_resource_download: bool,
    progress: Option<WorkerProgressCallback>,
) -> Result<CompileResponse, AutomationError> {
    let request = build_request(snapshot, allow_resource_download)?;
    let bytes = serde_json::to_vec(&request).map_err(|e| {
        AutomationError::new(
            "worker.protocol_invalid",
            format!("Cannot encode worker request: {e}"),
            4,
        )
    })?;
    ensure_within_limit(
        bytes.len(),
        MAX_PROTOCOL_BYTES,
        "Encoded worker message exceeds 256 MiB.",
    )?;
    let executable = super::worker_executable()?;
    let cache_lease = if snapshot.engine == "latex" {
        let cache = super::resources::cache_directory()?;
        let digest = super::resource_project::pinned_catalog()?.digest;
        Some(
            tokio::task::spawn_blocking(move || {
                if allow_resource_download {
                    super::resource_prepare::acquire_bundle_lock(
                        &cache,
                        &digest,
                        std::time::Instant::now() + Duration::from_secs(30),
                    )
                    .map(CacheLease::Write)
                } else {
                    super::resource_prepare::acquire_cache_read_lock(
                        &cache,
                        &digest,
                        std::time::Instant::now() + Duration::from_secs(3),
                    )
                    .map(CacheLease::Read)
                }
            })
            .await
            .map_err(|error| {
                AutomationError::new(
                    "internal.unexpected",
                    format!("Cache lease task failed: {error}"),
                    4,
                )
            })??,
        )
    } else {
        None
    };
    run_worker_request(
        executable,
        bytes,
        timeout,
        cancellation,
        permit,
        cache_lease,
        progress,
    )
    .await
}

#[allow(dead_code)]
enum CacheLease {
    Read(super::resource_prepare::CacheReadLock),
    Write(super::resource_prepare::CacheWriterLock),
}

async fn run_worker_request(
    executable: std::path::PathBuf,
    bytes: Vec<u8>,
    timeout: Duration,
    cancellation: Arc<AtomicBool>,
    permit: OwnedSemaphorePermit,
    cache_lease: Option<CacheLease>,
    progress: Option<WorkerProgressCallback>,
) -> Result<CompileResponse, AutomationError> {
    let (cancel_sender, cancel_receiver) = tokio::sync::oneshot::channel();
    let mut guard = DropCancel(Some(cancel_sender));
    let task = tokio::spawn(run_worker_process(
        executable,
        bytes,
        timeout,
        cancellation,
        cancel_receiver,
        permit,
        cache_lease,
        progress,
    ));
    let result = task.await.map_err(|e| {
        AutomationError::new(
            "worker.crashed",
            format!("Compiler worker supervisor failed: {e}"),
            4,
        )
    })?;
    guard.0.take();
    result
}

struct DropCancel(Option<tokio::sync::oneshot::Sender<()>>);
impl Drop for DropCancel {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() {
            let _ = sender.send(());
        }
    }
}

async fn run_worker_process(
    executable: std::path::PathBuf,
    bytes: Vec<u8>,
    timeout: Duration,
    cancellation: Arc<AtomicBool>,
    drop_cancel: tokio::sync::oneshot::Receiver<()>,
    permit: OwnedSemaphorePermit,
    cache_lease: Option<CacheLease>,
    progress: Option<WorkerProgressCallback>,
) -> Result<CompileResponse, AutomationError> {
    run_worker_process_with_limits(
        executable,
        bytes,
        timeout,
        cancellation,
        drop_cancel,
        Some(permit),
        cache_lease,
        progress,
        MAX_PROTOCOL_BYTES,
        MAX_LOG_BYTES,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn run_worker_process_with_limits(
    executable: std::path::PathBuf,
    bytes: Vec<u8>,
    timeout: Duration,
    cancellation: Arc<AtomicBool>,
    drop_cancel: tokio::sync::oneshot::Receiver<()>,
    permit: Option<OwnedSemaphorePermit>,
    _cache_lease: Option<CacheLease>,
    progress: Option<WorkerProgressCallback>,
    output_limit: usize,
    log_limit: usize,
) -> Result<CompileResponse, AutomationError> {
    let mut command = Command::new(executable);
    command
        .arg("--automation-worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    super::configure_background_command(&mut command);
    let mut child = command.spawn().map_err(|e| {
        AutomationError::new(
            "worker.crashed",
            format!("Cannot start isolated compiler worker: {e}"),
            4,
        )
    })?;
    let stdin = child.stdin.take().ok_or_else(|| {
        AutomationError::new("worker.crashed", "Compiler worker stdin is unavailable.", 4)
    })?;
    let stdout = child.stdout.take().ok_or_else(|| {
        AutomationError::new(
            "worker.crashed",
            "Compiler worker stdout is unavailable.",
            4,
        )
    })?;
    let stderr = child.stderr.take().ok_or_else(|| {
        AutomationError::new(
            "worker.crashed",
            "Compiler worker stderr is unavailable.",
            4,
        )
    })?;
    let writer = tokio::spawn(async move {
        let mut stdin = stdin;
        stdin.write_all(&bytes).await?;
        stdin.shutdown().await
    });
    let (overflow_sender, mut overflow_receiver) = tokio::sync::mpsc::unbounded_channel();
    let out_reader = tokio::spawn(read_bounded(stdout, output_limit, overflow_sender.clone()));
    let err_reader = tokio::spawn(read_stderr_with_progress(
        stderr,
        log_limit,
        overflow_sender,
        progress,
    ));
    let deadline = timeout
        .max(Duration::from_millis(1))
        .min(Duration::from_secs(900));
    let started = tokio::time::Instant::now();
    tokio::pin!(drop_cancel);
    let mut permit = permit;
    let status = loop {
        if cancellation.load(Ordering::Relaxed) {
            stop_and_reap(&mut child).await;
            drop(permit.take());
            let _ = writer.await;
            let _ = out_reader.await;
            let _ = err_reader.await;
            return Err(AutomationError::new(
                "operation.interrupted",
                "Compilation was cancelled and the worker was reaped.",
                130,
            ));
        }
        let remaining = deadline.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            stop_and_reap(&mut child).await;
            drop(permit.take());
            let _ = writer.await;
            let _ = out_reader.await;
            let _ = err_reader.await;
            return Err(AutomationError::new(
                "operation.timeout",
                "Compilation exceeded the requested timeout; the worker was reaped.",
                124,
            ));
        }
        tokio::select! {
            status = child.wait() => match status {
                Ok(status) => {
                    drop(permit.take());
                    break status;
                }
                Err(error) => {
                    stop_and_reap(&mut child).await;
                    drop(permit.take());
                    return Err(AutomationError::new(
                        "worker.crashed",
                        format!("Cannot wait for compiler worker: {error}"),
                        4,
                    ));
                }
            },
            Some(()) = overflow_receiver.recv() => {
                stop_and_reap(&mut child).await;
                drop(permit.take());
                let _ = writer.await;
                let _ = out_reader.await;
                let _ = err_reader.await;
                return Err(AutomationError::new(
                    "resource.limit_exceeded",
                    "Compiler worker output exceeded its protocol or log limit; the worker was reaped.",
                    3,
                ));
            }
            _ = &mut drop_cancel => {
                stop_and_reap(&mut child).await;
                drop(permit.take());
                let _ = writer.await;
                let _ = out_reader.await;
                let _ = err_reader.await;
                return Err(AutomationError::new(
                    "operation.interrupted",
                    "Compilation request was dropped and its worker was reaped.",
                    130,
                ));
            }
            _ = tokio::time::sleep(Duration::from_millis(30)) => {}
        }
    };
    let write_result = writer.await.map_err(|e| {
        AutomationError::new(
            "worker.crashed",
            format!("Worker stdin task failed: {e}"),
            4,
        )
    })?;
    let (stdout, stdout_overflow) = out_reader
        .await
        .map_err(|e| {
            AutomationError::new(
                "worker.crashed",
                format!("Worker stdout task failed: {e}"),
                4,
            )
        })?
        .map_err(|e| {
            AutomationError::new(
                "worker.crashed",
                format!("Cannot read worker response: {e}"),
                4,
            )
        })?;
    let (stderr, stderr_overflow) = err_reader
        .await
        .map_err(|e| {
            AutomationError::new(
                "worker.crashed",
                format!("Worker stderr task failed: {e}"),
                4,
            )
        })?
        .map_err(|e| {
            AutomationError::new(
                "worker.crashed",
                format!("Cannot read worker diagnostics: {e}"),
                4,
            )
        })?;
    if stdout_overflow || stderr_overflow {
        return Err(AutomationError::new(
            "resource.limit_exceeded",
            "Compiler worker output exceeded its protocol or log limit.",
            3,
        ));
    }
    if let Err(e) = write_result {
        return Err(AutomationError::new(
            "worker.crashed",
            format!("Cannot send snapshot to compiler worker: {e}"),
            4,
        ));
    }
    if !status.success() {
        return Err(AutomationError::new(
            "worker.crashed",
            format!(
                "Compiler worker exited with status {}: {}",
                status,
                String::from_utf8_lossy(&stderr)
            ),
            4,
        ));
    }
    let response: WorkerResponse = serde_json::from_slice(&stdout).map_err(|e| {
        AutomationError::new(
            "worker.protocol_invalid",
            format!("Compiler worker returned invalid JSON: {e}"),
            4,
        )
    })?;
    if response.schema_version != 1 {
        return Err(AutomationError::new(
            "worker.protocol_invalid",
            "Compiler worker protocol version is unsupported.",
            4,
        ));
    }
    if let Some(error) = validate_worker_failure(&response)? {
        return Err(error);
    }
    ensure_within_limit(
        response.raw_log.len(),
        MAX_LOG_BYTES,
        "Compiler log exceeds 1 MiB.",
    )?;
    let pdf = base64::engine::general_purpose::STANDARD
        .decode(response.pdf_base64)
        .map_err(|e| {
            AutomationError::new(
                "worker.protocol_invalid",
                format!("Compiler worker returned invalid PDF encoding: {e}"),
                4,
            )
        })?;
    ensure_within_limit(pdf.len(), MAX_PDF_BYTES, "Compiler PDF exceeds 64 MiB.")?;
    if response.success && pdf.is_empty() {
        return Err(AutomationError::new(
            "worker.protocol_invalid",
            "Successful worker response did not contain a PDF.",
            4,
        ));
    }
    if response.success
        && (!pdf.starts_with(b"%PDF-")
            || !pdf
                .windows(5)
                .rev()
                .take(4096)
                .any(|window| window == b"%%EOF"))
    {
        return Err(AutomationError::new(
            "worker.protocol_invalid",
            "Worker PDF failed its structural checks.",
            4,
        ));
    }
    Ok(CompileResponse {
        pdf_bytes: pdf,
        success: response.success,
        errors: response.errors,
        warnings: response.warnings,
        raw_log: response.raw_log,
        source_map: response.source_map,
    })
}

async fn stop_and_reap(child: &mut Child) {
    let _ = child.kill().await;
    let _ = child.wait().await;
}

async fn read_bounded<R: AsyncRead + Unpin>(
    mut reader: R,
    limit: usize,
    overflow_sender: tokio::sync::mpsc::UnboundedSender<()>,
) -> std::io::Result<(Vec<u8>, bool)> {
    let mut output = Vec::with_capacity(limit.min(1024 * 1024));
    let mut overflow = false;
    let mut buffer = [0u8; 16384];
    loop {
        let count = reader.read(&mut buffer).await?;
        if count == 0 {
            break;
        }
        let remaining = limit.saturating_sub(output.len());
        if count > remaining {
            output.extend_from_slice(&buffer[..remaining]);
            overflow = true;
            let _ = overflow_sender.send(());
        } else {
            output.extend_from_slice(&buffer[..count]);
        }
    }
    Ok((output, overflow))
}

fn append_bounded(
    chunk: &[u8],
    limit: usize,
    output: &mut Vec<u8>,
    overflow: &mut bool,
    overflow_sender: &tokio::sync::mpsc::UnboundedSender<()>,
) {
    let remaining = limit.saturating_sub(output.len());
    if chunk.len() > remaining {
        output.extend_from_slice(&chunk[..remaining]);
        *overflow = true;
        let _ = overflow_sender.send(());
    } else {
        output.extend_from_slice(chunk);
    }
}

async fn read_stderr_with_progress<R: AsyncRead + Unpin>(
    reader: R,
    limit: usize,
    overflow_sender: tokio::sync::mpsc::UnboundedSender<()>,
    progress: Option<WorkerProgressCallback>,
) -> std::io::Result<(Vec<u8>, bool)> {
    const MAX_PROGRESS_LINE: usize = 8192;
    let mut buf_reader = BufReader::new(reader);
    let mut output = Vec::with_capacity(limit.min(64 * 1024));
    let mut overflow = false;
    let mut pending = Vec::new();
    let mut in_non_progress_line = false;
    loop {
        let available = buf_reader.fill_buf().await?;
        if available.is_empty() {
            if !pending.is_empty() {
                if !in_non_progress_line {
                    let trimmed = pending
                        .strip_suffix(b"\r")
                        .unwrap_or(pending.as_slice());
                    if let Some(payload) = trimmed.strip_prefix(PROGRESS_PREFIX) {
                        if let Ok(event) = serde_json::from_slice::<WorkerProgressEvent>(payload) {
                            if let Some(callback) = &progress {
                                callback(event);
                            }
                            pending.clear();
                            break;
                        }
                    }
                }
                append_bounded(&pending, limit, &mut output, &mut overflow, &overflow_sender);
                pending.clear();
            }
            break;
        }
        let chunk_len = available.len();
        if let Some(rel_nl) = available.iter().position(|&b| b == b'\n') {
            if in_non_progress_line {
                append_bounded(
                    &available[..=rel_nl],
                    limit,
                    &mut output,
                    &mut overflow,
                    &overflow_sender,
                );
                buf_reader.consume(rel_nl + 1);
                in_non_progress_line = false;
                continue;
            }
            pending.extend_from_slice(&available[..=rel_nl]);
            buf_reader.consume(rel_nl + 1);
            let line = pending
                .strip_suffix(b"\n")
                .unwrap_or(pending.as_slice());
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if let Some(payload) = line.strip_prefix(PROGRESS_PREFIX) {
                if let Ok(event) = serde_json::from_slice::<WorkerProgressEvent>(payload) {
                    if let Some(callback) = &progress {
                        callback(event);
                    }
                    pending.clear();
                    continue;
                }
            }
            append_bounded(&pending, limit, &mut output, &mut overflow, &overflow_sender);
            pending.clear();
        } else if in_non_progress_line {
            append_bounded(available, limit, &mut output, &mut overflow, &overflow_sender);
            buf_reader.consume(chunk_len);
        } else {
            pending.extend_from_slice(available);
            buf_reader.consume(chunk_len);
            let could_be_progress = (pending.len() < PROGRESS_PREFIX.len()
                && PROGRESS_PREFIX.starts_with(&pending))
                || (pending.starts_with(PROGRESS_PREFIX) && pending.len() <= MAX_PROGRESS_LINE);
            if !could_be_progress {
                append_bounded(&pending, limit, &mut output, &mut overflow, &overflow_sender);
                pending.clear();
                in_non_progress_line = true;
            }
        }
    }
    Ok((output, overflow))
}

fn build_request(
    snapshot: &ProjectSnapshot,
    allow_resource_download: bool,
) -> Result<WorkerRequest<'_>, AutomationError> {
    if snapshot.files.len() > MAX_ENTRIES || snapshot.total_bytes > MAX_SNAPSHOT_BYTES {
        return Err(AutomationError::new(
            "resource.limit_exceeded",
            "Snapshot exceeds configured bounds.",
            3,
        ));
    }
    let mut files = Vec::with_capacity(snapshot.files.len());
    let mut total = 0usize;
    for (path, file) in &snapshot.files {
        if super::normalize_project_path(path).is_err() {
            return Err(AutomationError::new(
                "worker.protocol_invalid",
                "Snapshot contains an invalid relative path.",
                4,
            ));
        }
        let kind = match file.kind {
            SnapshotFileKind::Text => "text",
            SnapshotFileKind::Asset => "asset",
        };
        let cap = if kind == "text" {
            MAX_TEXT_BYTES
        } else {
            MAX_ASSET_BYTES
        };
        ensure_within_limit(
            file.bytes.len(),
            cap,
            &format!("Snapshot file '{path}' exceeds its limit."),
        )?;
        total = total.checked_add(file.bytes.len()).ok_or_else(|| {
            AutomationError::new("resource.limit_exceeded", "Snapshot size overflow.", 3)
        })?;
        files.push(WorkerFile {
            path,
            kind,
            data: base64::engine::general_purpose::STANDARD.encode(&file.bytes),
        });
    }
    ensure_within_limit(total, MAX_SNAPSHOT_BYTES, "Snapshot exceeds 128 MiB.")?;
    let request = WorkerRequest {
        schema_version: 1,
        engine: &snapshot.engine,
        main_file: &snapshot.main_file,
        files,
        allow_resource_download,
    };
    let encoded = serde_json::to_vec(&request).map_err(|e| {
        AutomationError::new(
            "worker.protocol_invalid",
            format!("Cannot encode worker request: {e}"),
            4,
        )
    })?;
    ensure_within_limit(
        encoded.len(),
        MAX_PROTOCOL_BYTES,
        "Encoded worker message exceeds 256 MiB.",
    )?;
    Ok(request)
}

fn ensure_within_limit(actual: usize, limit: usize, message: &str) -> Result<(), AutomationError> {
    if actual > limit {
        Err(AutomationError::new("resource.limit_exceeded", message, 3))
    } else {
        Ok(())
    }
}

fn validate_worker_failure(
    response: &WorkerResponse,
) -> Result<Option<AutomationError>, AutomationError> {
    let Some(error) = response.worker_error.as_ref() else {
        return Ok(None);
    };
    ensure_within_limit(
        serde_json::to_vec(error).map_or(usize::MAX, |bytes| bytes.len()),
        MAX_WORKER_ERROR_BYTES,
        "Compiler worker error details exceed 1 MiB.",
    )
    .map_err(|_| {
        AutomationError::new(
            "worker.protocol_invalid",
            "Compiler worker error details exceed the 1 MiB protocol limit.",
            4,
        )
    })?;
    let (code, expected_exit) = match error.code.as_str() {
        "path.outside_project" => ("path.outside_project", 2),
        "path.symlink_rejected" => ("path.symlink_rejected", 2),
        "cache.unavailable_offline" => ("cache.unavailable_offline", 3),
        "resources.bundle_identity_mismatch" => ("resources.bundle_identity_mismatch", 3),
        "resources.cache_invalid" => ("resources.cache_invalid", 3),
        "resources.catalog_missing_resource" => ("resources.catalog_missing_resource", 3),
        "resources.catalog_invalid" => ("resources.catalog_invalid", 4),
        "dependency.external_tool_unsupported" => ("dependency.external_tool_unsupported", 1),
        "resource.limit_exceeded" => ("resource.limit_exceeded", 3),
        "operation.timeout" => ("operation.timeout", 124),
        "operation.interrupted" => ("operation.interrupted", 130),
        "internal.unexpected" => ("internal.unexpected", 4),
        _ => {
            return Err(AutomationError::new(
                "worker.protocol_invalid",
                "Worker returned an unknown structured error code.",
                4,
            ))
        }
    };
    if error.exit_code != expected_exit
        || response.success
        || !response.pdf_base64.is_empty()
        || !response.errors.is_empty()
        || !response.warnings.is_empty()
        || !response.raw_log.is_empty()
        || response.source_map.is_some()
    {
        return Err(AutomationError::new(
            "worker.protocol_invalid",
            "Worker returned a contradictory structured error response.",
            4,
        ));
    }
    let mut automation_error = AutomationError::new(code, error.message.clone(), expected_exit);
    if let Some(details) = error.details.clone() {
        automation_error = automation_error.with_details(details);
    }
    Ok(Some(
        automation_error.with_diagnostics(error.diagnostics.clone()),
    ))
}

pub fn run_automation_worker() {
    let mut input = Vec::new();
    if let Err(e) = std::io::stdin()
        .take((MAX_PROTOCOL_BYTES + 1) as u64)
        .read_to_end(&mut input)
    {
        eprintln!("Cannot read automation worker request: {e}");
        std::process::exit(4);
    }
    if input.len() > MAX_PROTOCOL_BYTES {
        eprintln!("Automation worker request exceeds 256 MiB.");
        std::process::exit(4);
    }
    let request: IncomingRequest = match serde_json::from_slice(&input) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Invalid automation worker request: {e}");
            std::process::exit(4)
        }
    };
    if request.schema_version != 1 {
        eprintln!("Unsupported automation worker request version.");
        std::process::exit(4);
    }
    let mut files = BTreeMap::new();
    let mut total = 0usize;
    if request.files.len() > MAX_ENTRIES {
        eprintln!("Snapshot entry limit exceeded.");
        std::process::exit(3);
    }
    for f in request.files {
        let path = match super::normalize_project_path(&f.path) {
            Ok(p) => p,
            Err(_) => {
                eprintln!("Snapshot path escapes root.");
                std::process::exit(4)
            }
        };
        if path != f.path {
            eprintln!("Snapshot path is not normalized.");
            std::process::exit(4);
        }
        if path.split('/').count() > super::MAX_DEPTH {
            eprintln!("Snapshot path depth limit exceeded.");
            std::process::exit(3);
        }
        let kind = match f.kind.as_str() {
            "text" => SnapshotFileKind::Text,
            "asset" => SnapshotFileKind::Asset,
            _ => {
                eprintln!("Unknown snapshot file kind.");
                std::process::exit(4)
            }
        };
        if f.data.len() % 4 != 0 {
            eprintln!("Malformed base64 length.");
            std::process::exit(4);
        }
        let padding = f
            .data
            .as_bytes()
            .iter()
            .rev()
            .take_while(|b| **b == b'=')
            .count()
            .min(2);
        let decoded_len = f.data.len().saturating_mul(3) / 4 - padding;
        let cap = if kind == SnapshotFileKind::Text {
            MAX_TEXT_BYTES
        } else {
            MAX_ASSET_BYTES
        };
        if decoded_len > cap {
            eprintln!("Snapshot file limit exceeded.");
            std::process::exit(3);
        }
        let bytes = match base64::engine::general_purpose::STANDARD.decode(f.data) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("Invalid base64 in snapshot: {e}");
                std::process::exit(4)
            }
        };
        if bytes.len() > cap {
            eprintln!("Snapshot file limit exceeded.");
            std::process::exit(3);
        }
        if kind == SnapshotFileKind::Text && std::str::from_utf8(&bytes).is_err() {
            eprintln!("Snapshot text file is not UTF-8.");
            std::process::exit(4);
        }
        total = total.saturating_add(bytes.len());
        if files
            .insert(path, super::SnapshotFile { bytes, kind })
            .is_some()
        {
            eprintln!("Duplicate snapshot path.");
            std::process::exit(4);
        }
    }
    if total > MAX_SNAPSHOT_BYTES {
        eprintln!("Snapshot total limit exceeded.");
        std::process::exit(3);
    }
    let main_file = match super::normalize_project_path(&request.main_file) {
        Ok(p) => p,
        Err(_) => {
            eprintln!("Invalid main path.");
            std::process::exit(4)
        }
    };
    if !files.contains_key(&main_file) {
        eprintln!("Snapshot has no main source.");
        std::process::exit(4);
    }
    let extension = std::path::Path::new(&main_file)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(
        (request.engine.as_str(), extension.as_str()),
        ("latex", "tex") | ("typst", "typ")
    ) {
        eprintln!("Snapshot engine and main path do not match.");
        std::process::exit(4);
    }
    let snapshot = ProjectSnapshot {
        engine: request.engine,
        root: PathBuf::new(),
        main_file,
        files,
        total_bytes: total,
    };
    let response = match super::compiler::compile_in_memory_with_options(
        &snapshot,
        request.allow_resource_download,
    ) {
        Ok(response) => response,
        Err(error) => {
            emit_worker_response(OutgoingResponse {
                schema_version: 1,
                success: false,
                pdf_base64: String::new(),
                errors: vec![],
                warnings: vec![],
                raw_log: String::new(),
                source_map: None,
                worker_error: Some(bounded_worker_failure(error)),
            });
            return;
        }
    };
    if response.raw_log.len() > MAX_LOG_BYTES {
        eprintln!("Compiler log limit exceeded.");
        std::process::exit(3);
    }
    if response.pdf_bytes.len() > MAX_PDF_BYTES {
        eprintln!("Compiler PDF limit exceeded.");
        std::process::exit(3);
    }
    let outgoing = OutgoingResponse {
        schema_version: 1,
        success: response.success,
        pdf_base64: base64::engine::general_purpose::STANDARD.encode(response.pdf_bytes),
        errors: response.errors,
        warnings: response.warnings,
        raw_log: response.raw_log,
        source_map: response.source_map,
        worker_error: None,
    };
    emit_worker_response(outgoing);
}

fn bounded_worker_failure(error: AutomationError) -> WorkerFailure {
    let mut failure = WorkerFailure {
        code: error.code.into(),
        message: error.message,
        exit_code: error.exit_code,
        details: error.details,
        diagnostics: error.diagnostics,
    };
    let encoded_size = || serde_json::to_vec(&failure).map_or(usize::MAX, |bytes| bytes.len());
    if encoded_size() > MAX_WORKER_ERROR_BYTES {
        let diagnostics_omitted = failure.diagnostics.len();
        let details_omitted = failure.details.is_some();
        failure.diagnostics.clear();
        failure.details = Some(json!({
            "payloadTruncated": true,
            "detailsOmitted": details_omitted,
            "diagnosticsOmitted": diagnostics_omitted,
            "limitBytes": MAX_WORKER_ERROR_BYTES,
        }));
        failure.message = failure.message.chars().take(2_048).collect();
    }
    failure
}

fn emit_worker_response(outgoing: OutgoingResponse) {
    match serde_json::to_vec(&outgoing) {
        Ok(bytes) if bytes.len() <= MAX_PROTOCOL_BYTES => {
            use std::io::Write;
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(&bytes);
            let _ = out.write_all(b"\n");
            let _ = out.flush();
        }
        Ok(_) => {
            eprintln!("Automation worker response exceeds 256 MiB.");
            std::process::exit(3);
        }
        Err(e) => {
            eprintln!("Cannot encode automation worker response: {e}");
            std::process::exit(4);
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IncomingRequest {
    schema_version: u32,
    engine: String,
    main_file: String,
    files: Vec<IncomingFile>,
    #[serde(default)]
    allow_resource_download: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IncomingFile {
    path: String,
    kind: String,
    data: String,
}
#[derive(Serialize)]
struct OutgoingResponse {
    schema_version: u32,
    success: bool,
    pdf_base64: String,
    errors: Vec<DiagnosticItem>,
    warnings: Vec<DiagnosticItem>,
    raw_log: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_map: Option<crate::types::PdfSourceMap>,
    worker_error: Option<WorkerFailure>,
}

#[cfg(all(test, unix))]
mod supervisor_tests {
    use super::*;
    use std::os::unix::fs::DirBuilderExt;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::AtomicU64;

    static SCRIPT_ID: AtomicU64 = AtomicU64::new(1);

    struct TestScript {
        directory: PathBuf,
        path: PathBuf,
    }

    impl Drop for TestScript {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.directory);
        }
    }

    fn script(body: &str) -> TestScript {
        let directory = loop {
            let id = SCRIPT_ID.fetch_add(1, Ordering::Relaxed);
            let directory = std::env::temp_dir().join(format!(
                "sciencebatch-worker-test-{}-{id}",
                std::process::id(),
            ));
            match std::fs::DirBuilder::new().mode(0o700).create(&directory) {
                Ok(()) => break directory,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("Cannot create isolated worker test directory: {error}"),
            }
        };

        let temporary_path = directory.join("worker.sh.tmp");
        let path = directory.join("worker.sh");
        std::fs::write(&temporary_path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&temporary_path, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::rename(&temporary_path, &path).unwrap();
        TestScript { directory, path }
    }

    #[test]
    fn numeric_size_limits_accept_boundary_and_reject_first_overflow_byte() {
        for limit in [
            MAX_TEXT_BYTES,
            MAX_ASSET_BYTES,
            MAX_SNAPSHOT_BYTES,
            MAX_PDF_BYTES,
            MAX_PROTOCOL_BYTES,
            MAX_LOG_BYTES,
        ] {
            assert!(ensure_within_limit(limit, limit, "boundary").is_ok());
            let error = ensure_within_limit(limit + 1, limit, "overflow").unwrap_err();
            assert_eq!(error.code, "resource.limit_exceeded");
            assert_eq!(error.exit_code, 3);
        }
        assert!(MAX_ENTRIES == 10_000);
        assert!(crate::automation::MAX_DEPTH == 64);
    }

    #[test]
    fn strict_worker_errors_reject_unknown_codes_wrong_exits_and_contradictions() {
        let unknown: WorkerResponse = serde_json::from_str(
            r#"{"schema_version":1,"success":false,"worker_error":{"code":"mystery","message":"bad","exit_code":0}}"#,
        )
        .unwrap();
        assert_eq!(
            validate_worker_failure(&unknown).unwrap_err().code,
            "worker.protocol_invalid"
        );

        let wrong_exit: WorkerResponse = serde_json::from_str(
            r#"{"schema_version":1,"success":false,"worker_error":{"code":"path.outside_project","message":"bad","exit_code":0}}"#,
        )
        .unwrap();
        assert_eq!(
            validate_worker_failure(&wrong_exit).unwrap_err().code,
            "worker.protocol_invalid"
        );

        let contradictory: WorkerResponse = serde_json::from_str(
            r#"{"schema_version":1,"success":true,"pdf_base64":"JVBERi0=","worker_error":{"code":"resource.limit_exceeded","message":"bad","exit_code":3}}"#,
        )
        .unwrap();
        assert_eq!(
            validate_worker_failure(&contradictory).unwrap_err().code,
            "worker.protocol_invalid"
        );

        let valid: WorkerResponse = serde_json::from_str(
            r#"{"schema_version":1,"success":false,"worker_error":{"code":"path.outside_project","message":"denied","exit_code":2}}"#,
        )
        .unwrap();
        let error = validate_worker_failure(&valid).unwrap().unwrap();
        assert_eq!(error.code, "path.outside_project");
        assert_eq!(error.exit_code, 2);
    }

    #[tokio::test]
    async fn worker_error_roundtrip_preserves_resource_details_and_diagnostics() {
        let response = serde_json::json!({
            "schema_version": 1,
            "success": false,
            "worker_error": {
                "code": "resources.cache_invalid",
                "message": "Cached resource failed verification.",
                "exit_code": 3,
                "details": {"path": "article.cls", "expectedSha256": "pinned"},
                "diagnostics": [{
                    "severity": "error",
                    "code": "compile.engine_error",
                    "message": "The document class could not be loaded.",
                    "origin": "compiler",
                    "file": "main.tex",
                    "line": 1,
                    "column": null,
                    "suggestion": null
                }]
            }
        });
        let error = run_fake_response(&response.to_string()).await.unwrap_err();
        assert_eq!(error.code, "resources.cache_invalid");
        assert_eq!(error.exit_code, 3);
        assert_eq!(error.details.as_ref().unwrap()["path"], "article.cls");
        assert_eq!(error.diagnostics.len(), 1);
        assert_eq!(
            error.diagnostics[0].message,
            "The document class could not be loaded."
        );
    }

    #[tokio::test]
    async fn worker_source_map_roundtrip_preserves_boxes_and_rejects_failure_with_source_map() {
        let source_map = crate::types::PdfSourceMap {
            files: vec!["main.tex".to_string()],
            pages: vec![crate::types::PdfSourcePage {
                page: 1,
                width_pt: 612.0,
                height_pt: 792.0,
                boxes: vec![crate::types::PdfSourceBox {
                    x: 72.0,
                    y: 72.0,
                    w: 120.0,
                    h: 12.0,
                    file_idx: 0,
                    line: 3,
                    column: Some(5),
                    level: 0,
                }],
            }],
        };

        let outgoing = OutgoingResponse {
            schema_version: 1,
            success: true,
            pdf_base64: base64::engine::general_purpose::STANDARD.encode(b"%PDF-1.7\n%%EOF\n"),
            errors: vec![],
            warnings: vec![],
            raw_log: "ok".to_string(),
            source_map: Some(source_map.clone()),
            worker_error: None,
        };
        let encoded = serde_json::to_string(&outgoing).unwrap();
        let decoded: WorkerResponse = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.source_map.as_ref(), Some(&source_map));

        let compiled = run_fake_response(&encoded).await.unwrap();
        assert!(compiled.success);
        assert_eq!(compiled.source_map, Some(source_map));

        let contradictory = serde_json::json!({
            "schema_version": 1,
            "success": false,
            "source_map": {
                "files": ["main.tex"],
                "pages": []
            },
            "worker_error": {
                "code": "internal.unexpected",
                "message": "bad",
                "exit_code": 4
            }
        });
        let err = run_fake_response(&contradictory.to_string())
            .await
            .unwrap_err();
        assert_eq!(err.code, "worker.protocol_invalid");
    }

    #[test]
    fn oversized_worker_error_becomes_an_explicit_bounded_overflow() {
        let error = AutomationError::new(
            "cache.unavailable_offline",
            "Offline resources are missing.",
            3,
        )
        .with_details(json!({"large": "x".repeat(MAX_WORKER_ERROR_BYTES + 1)}));
        let failure = bounded_worker_failure(error);
        let encoded = serde_json::to_vec(&failure).unwrap();
        assert!(encoded.len() <= MAX_WORKER_ERROR_BYTES);
        assert_eq!(failure.code, "cache.unavailable_offline");
        assert_eq!(failure.details.as_ref().unwrap()["payloadTruncated"], true);
        assert_eq!(failure.details.as_ref().unwrap()["detailsOmitted"], true);
    }

    async fn run_fake_response(response: &str) -> Result<CompileResponse, AutomationError> {
        let payload = serde_json::to_string(response).unwrap();
        let fixture = script(&format!("cat >/dev/null; printf '%s\\n' {payload}"));
        let (_sender, receiver) = tokio::sync::oneshot::channel();
        let result = run_worker_process_with_limits(
            fixture.path.clone(),
            b"{}".to_vec(),
            Duration::from_secs(2),
            Arc::new(AtomicBool::new(false)),
            receiver,
            None,
            None,
            None,
            4096,
            4096,
        )
        .await;
        result
    }

    #[cfg(target_os = "linux")]
    #[tokio::test(flavor = "current_thread")]
    async fn dropped_compile_request_keeps_its_permit_until_worker_is_reaped() {
        let fixture = script("exec sleep 30");
        let pid_file = fixture.directory.join("worker.pid");
        std::fs::write(
            &fixture.path,
            format!(
                "#!/bin/sh\nprintf '%s' \"$$\" > '{}'\nexec sleep 30\n",
                pid_file.display()
            ),
        )
        .unwrap();
        let semaphore = Arc::new(tokio::sync::Semaphore::new(1));
        let permit = semaphore.clone().try_acquire_owned().unwrap();
        let temporary = tempfile::tempdir().unwrap();
        let cache = temporary.path().join("bundles");
        let pinned = super::super::resource_project::pinned_catalog().unwrap();
        let cache_lease = super::super::resource_prepare::acquire_cache_read_lock(
            &cache,
            &pinned.digest,
            std::time::Instant::now() + Duration::from_secs(1),
        )
        .unwrap();

        let request = tokio::spawn(run_worker_request(
            fixture.path.clone(),
            b"{}".to_vec(),
            Duration::from_secs(60),
            Arc::new(AtomicBool::new(false)),
            permit,
            Some(CacheLease::Read(cache_lease)),
            None,
        ));
        let worker_pid = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if let Ok(pid) = std::fs::read_to_string(&pid_file) {
                    if let Ok(pid) = pid.trim().parse::<u32>() {
                        break pid;
                    }
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("worker should start and publish its PID");
        assert!(semaphore.clone().try_acquire_owned().is_err());
        let writer_cache = cache.clone();
        let writer_url = pinned.url.clone();
        let writer_blocked = tokio::task::spawn_blocking(move || {
            super::super::resource_prepare::acquire_bundle_lock_for_url(
                &writer_cache,
                &writer_url,
                std::time::Instant::now() + Duration::from_millis(100),
            )
            .is_err()
        })
        .await
        .unwrap();
        assert!(
            writer_blocked,
            "compiler supervisor should hold the shared cache lease"
        );

        request.abort();
        request
            .await
            .expect_err("the MCP request future was dropped");
        assert!(
            semaphore.clone().try_acquire_owned().is_err(),
            "the detached supervisor must keep the permit while the child is still running"
        );

        tokio::time::timeout(Duration::from_secs(2), async {
            while std::path::Path::new(&format!("/proc/{worker_pid}")).exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("cancelled worker should be reaped");
        let writer_cache = cache.clone();
        let writer_url = pinned.url.clone();
        let writer_acquired = tokio::task::spawn_blocking(move || {
            super::super::resource_prepare::acquire_bundle_lock_for_url(
                &writer_cache,
                &writer_url,
                std::time::Instant::now() + Duration::from_secs(1),
            )
            .is_ok()
        })
        .await
        .unwrap();
        assert!(
            writer_acquired,
            "shared cache lease should be released after the child is reaped"
        );
        assert!(
            semaphore.clone().try_acquire_owned().is_ok(),
            "the permit should be released as soon as the worker is reaped"
        );
    }

    #[tokio::test]
    async fn fake_worker_responses_cannot_choose_error_exit_codes() {
        let unknown = r#"{"schema_version":1,"success":false,"worker_error":{"code":"mystery","message":"bad","exit_code":0}}"#;
        let error = run_fake_response(unknown).await.unwrap_err();
        assert_eq!(error.code, "worker.protocol_invalid");
        assert_eq!(error.exit_code, 4);

        let wrong_exit = r#"{"schema_version":1,"success":false,"worker_error":{"code":"path.outside_project","message":"bad","exit_code":0}}"#;
        let error = run_fake_response(wrong_exit).await.unwrap_err();
        assert_eq!(error.code, "worker.protocol_invalid");
        assert_eq!(error.exit_code, 4);
    }

    async fn run_script(
        fixture: TestScript,
        timeout: Duration,
        cancellation: Arc<AtomicBool>,
        output_limit: usize,
        log_limit: usize,
    ) -> Result<CompileResponse, AutomationError> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        let result = run_worker_process_with_limits(
            fixture.path.clone(),
            b"{}".to_vec(),
            timeout,
            cancellation,
            receiver,
            None,
            None,
            None,
            output_limit,
            log_limit,
        )
        .await;
        drop(sender);
        result
    }

    #[tokio::test]
    async fn process_supervisor_reports_crash_protocol_overflow_timeout_and_cancellation() {
        let crash = run_script(
            script("exit 7"),
            Duration::from_secs(2),
            Arc::new(AtomicBool::new(false)),
            1024,
            1024,
        )
        .await
        .unwrap_err();
        assert_eq!(crash.code, "worker.crashed");
        assert_eq!(crash.exit_code, 4);

        let malformed = run_script(
            script("cat >/dev/null; printf '%s' '{\"schema_version\":1,\"secret\":true}'"),
            Duration::from_secs(2),
            Arc::new(AtomicBool::new(false)),
            1024,
            1024,
        )
        .await
        .unwrap_err();
        assert_eq!(
            malformed.code, "worker.protocol_invalid",
            "{}",
            malformed.message
        );

        let log_overflow = run_script(
            script("printf '0123456789' >&2; exec sleep 10"),
            Duration::from_secs(5),
            Arc::new(AtomicBool::new(false)),
            1024,
            4,
        )
        .await
        .unwrap_err();
        assert_eq!(log_overflow.code, "resource.limit_exceeded");

        let timed_out = run_script(
            script("exec sleep 10"),
            Duration::from_millis(200),
            Arc::new(AtomicBool::new(false)),
            1024,
            1024,
        )
        .await
        .unwrap_err();
        assert_eq!(timed_out.exit_code, 124, "{}", timed_out.message);

        let path = script("exec sleep 10");
        let cancellation = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(run_worker_process_with_limits(
            path.path.clone(),
            b"{}".to_vec(),
            Duration::from_secs(5),
            cancellation.clone(),
            receiver,
            None,
            None,
            None,
            1024,
            1024,
        ));
        tokio::time::sleep(Duration::from_millis(50)).await;
        cancellation.store(true, Ordering::Relaxed);
        let cancelled = task.await.unwrap().unwrap_err();
        drop(sender);
        assert_eq!(cancelled.exit_code, 130);
    }
}

#[cfg(test)]
mod progress_tests {
    use super::*;

    #[tokio::test]
    async fn read_stderr_with_progress_parses_markers_without_polluting_stderr() {
        let input = b"ordinary line\nSCIENCEBATCH_PROGRESS {\"code\":\"compiler.downloading_resource\",\"resource\":\"xcolor.sty\",\"count\":1}\nSCIENCEBATCH_PROGRESS {\"code\":\"compiler.downloading_resource\",\"resource\":\"tikz.sty\",\"count\":2}\r\ntrailing warning\n";
        let events = Arc::new(std::sync::Mutex::new(Vec::<WorkerProgressEvent>::new()));
        let captured = events.clone();
        let cb: WorkerProgressCallback = Arc::new(move |evt| {
            captured.lock().unwrap().push(evt);
        });
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let (bytes, overflow) = read_stderr_with_progress(
            std::io::Cursor::new(input.as_slice()),
            64,
            tx,
            Some(cb),
        )
        .await
        .unwrap();
        assert!(!overflow);
        assert!(rx.try_recv().is_err());
        assert_eq!(String::from_utf8_lossy(&bytes), "ordinary line\ntrailing warning\n");
        let events = events.lock().unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].code, "compiler.downloading_resource");
        assert_eq!(events[0].resource, "xcolor.sty");
        assert_eq!(events[0].count, 1);
        assert_eq!(events[1].resource, "tikz.sty");
        assert_eq!(events[1].count, 2);
    }

    #[tokio::test]
    async fn unterminated_stderr_overflow_signals_immediately() {
        use tokio::io::AsyncWriteExt;

        let (mut writer, reader) = tokio::io::duplex(64);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let reader_task = tokio::spawn(read_stderr_with_progress(reader, 4, tx, None));

        writer.write_all(b"0123456789").await.unwrap();
        tokio::time::timeout(Duration::from_millis(500), rx.recv())
            .await
            .expect("overflow should signal without waiting for newline or EOF")
            .expect("overflow channel should emit a signal");

        drop(writer);
        let (output, overflow) = reader_task.await.unwrap().unwrap();
        assert!(overflow);
        assert_eq!(output, b"0123");
    }

    #[tokio::test]
    async fn split_progress_prefix_and_midline_markers_behave_accurately() {
        use tokio::io::AsyncWriteExt;

        let (mut writer, reader) = tokio::io::duplex(256);
        let events = Arc::new(std::sync::Mutex::new(Vec::<WorkerProgressEvent>::new()));
        let captured = events.clone();
        let cb: WorkerProgressCallback = Arc::new(move |evt| {
            captured.lock().unwrap().push(evt);
        });
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let reader_task = tokio::spawn(read_stderr_with_progress(reader, 256, tx, Some(cb)));

        // Split valid progress marker across two chunks before newline
        writer.write_all(b"SCIENCEBATCH_").await.unwrap();
        tokio::task::yield_now().await;
        writer
            .write_all(b"PROGRESS {\"code\":\"compiler.downloading_resource\",\"resource\":\"amsmath.sty\",\"count\":1}\n")
            .await
            .unwrap();
        // Mid-line prefix after ordinary text must remain in stderr rather than firing progress
        writer.write_all(b"warn: ").await.unwrap();
        tokio::task::yield_now().await;
        writer
            .write_all(b"SCIENCEBATCH_PROGRESS {\"code\":\"compiler.downloading_resource\",\"resource\":\"ignored.sty\",\"count\":9}\n")
            .await
            .unwrap();

        drop(writer);
        let (output, overflow) = reader_task.await.unwrap().unwrap();
        assert!(!overflow);
        assert!(rx.try_recv().is_err());
        assert_eq!(
            String::from_utf8_lossy(&output),
            "warn: SCIENCEBATCH_PROGRESS {\"code\":\"compiler.downloading_resource\",\"resource\":\"ignored.sty\",\"count\":9}\n"
        );
        let recorded = events.lock().unwrap();
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].resource, "amsmath.sty");
    }
}
