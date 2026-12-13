use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use flate2::read::GzDecoder;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tar::Archive;
use zip::ZipArchive;

use crate::automation::configure_background_command;

use super::docx_ooxml::{post_process_docx, DocxPostProcessOptions};
use super::docx_style::{generate_default_reference_docx, DocxStyleConfig, PdfVisualProfile};
use super::latex_docx_prep::{
    prepare_staged_latex_project, prepare_staged_typst_project, StagedLatexPrepInfo,
};
use super::pandoc_manifest::{
    pinned_release_asset, PandocArchiveKind, PandocReleaseAsset, PANDOC_LICENSE_TEXT,
    PANDOC_MIN_VERSION, PANDOC_MIN_VERSION_STR, PANDOC_NOTICE_TEXT, PANDOC_PINNED_VERSION,
    PANDOC_SOURCE_URL,
};

pub const PANDOC_INSTALL_PROGRESS_EVENT: &str = "pandoc-install-progress";
pub const MAX_PANDOC_ARCHIVE_BYTES: u64 = 128 * 1024 * 1024;
pub const MAX_EXTRACTED_PANDOC_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_STAGING_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_STAGING_ENTRIES: usize = 10_000;

const VERSION_PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);
const EXPORT_TIMEOUT: Duration = Duration::from_secs(120);
const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(100);
const PROGRESS_EMIT_BYTE_STEP: u64 = 256 * 1024;
const OUTPUT_FILENAME: &str = "__sciencebatch_output.docx";
const MAX_WARNING_LINES: usize = 10;
const MAX_ERROR_DETAIL_BYTES: usize = 4096;
const LATEX_MACRO_FALLBACK_WARNING: &str = "Retried with LaTeX macro expansion disabled (-f latex-latex_macros) because custom preamble/package definitions could not be parsed by Pandoc.";

#[cfg(windows)]
pub const PANDOC_EXE: &str = "pandoc.exe";
#[cfg(not(windows))]
pub const PANDOC_EXE: &str = "pandoc";

#[cfg(windows)]
const RESOURCE_PATH_SEP: &str = ";";
#[cfg(not(windows))]
const RESOURCE_PATH_SEP: &str = ":";

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PandocSource {
    Bundled,
    Managed,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PandocStatus {
    pub available: bool,
    pub source: Option<PandocSource>,
    pub version: Option<String>,
    pub executable_path: Option<String>,
    pub managed_installed: bool,
    pub managed_size_bytes: Option<u64>,
    pub detected_unsupported_version: Option<String>,
    pub pinned_version: String,
    pub minimum_version: String,
    pub download_size_bytes: Option<u64>,
    pub can_install_managed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PandocInstallProgress {
    pub job_id: String,
    pub phase: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocxExportRequest {
    pub dest_path: String,
    pub engine: String,
    pub project_dir: Option<String>,
    pub main_file: Option<String>,
    pub source_content: Option<String>,
    pub overlays: Option<BTreeMap<String, String>>,
    pub reference_doc: Option<String>,
    #[serde(default)]
    pub visual_profile: Option<PdfVisualProfile>,
    #[serde(default)]
    pub template_assets: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocxExportResult {
    pub output_path: String,
    pub engine: String,
    pub pandoc_version: String,
    pub pandoc_source: PandocSource,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct PandocInstallSpec {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub size_bytes: Option<u64>,
    pub archive_kind: PandocArchiveKind,
}

impl From<PandocReleaseAsset> for PandocInstallSpec {
    fn from(asset: PandocReleaseAsset) -> Self {
        Self {
            version: asset.version.to_string(),
            url: asset.url.to_string(),
            sha256: asset.sha256.to_string(),
            size_bytes: Some(asset.size_bytes),
            archive_kind: asset.archive_kind,
        }
    }
}

struct TempDirGuard {
    path: PathBuf,
    active: bool,
}

impl TempDirGuard {
    fn create(parent: &Path, prefix: &str) -> Result<Self, String> {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!(
                "export.io_failed: Failed to create parent directory {}: {e}",
                parent.display()
            )
        })?;
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = parent.join(format!("{prefix}-{}-{seq}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| {
            format!(
                "export.io_failed: Failed to create temporary directory {}: {e}",
                dir.display()
            )
        })?;
        Ok(Self {
            path: dir,
            active: true,
        })
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn disarm(&mut self) {
        self.active = false;
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

struct TempFileGuard {
    path: PathBuf,
    active: bool,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, active: true }
    }

    fn disarm(&mut self) {
        self.active = false;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Parses the Pandoc version tuple `(major, minor, patch)` from `pandoc --version` output.
pub fn parse_pandoc_version(output: &str) -> Option<(u32, u32, u32)> {
    parse_pandoc_version_with_raw(output).map(|(tuple, _)| tuple)
}

fn parse_pandoc_version_with_raw(output: &str) -> Option<((u32, u32, u32), String)> {
    for line in output.lines() {
        let mut tokens = line.split_whitespace();
        let Some(cmd) = tokens.next() else {
            continue;
        };
        if !cmd.eq_ignore_ascii_case("pandoc") && !cmd.eq_ignore_ascii_case("pandoc.exe") {
            continue;
        }
        let version_token = tokens.next()?;
        let parts: Vec<&str> = version_token.split('.').collect();
        if parts.len() < 2
            || parts
                .iter()
                .any(|part| part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()))
        {
            return None;
        }
        let major = parts[0].parse::<u32>().ok()?;
        let minor = parts[1].parse::<u32>().ok()?;
        let patch = match parts.get(2) {
            Some(part) => part.parse::<u32>().ok()?,
            None => 0,
        };
        return Some(((major, minor, patch), version_token.to_string()));
    }
    None
}

pub fn is_supported_version(version: (u32, u32, u32)) -> bool {
    version >= PANDOC_MIN_VERSION
}

fn managed_tools_root(app_local_data_dir: &Path) -> PathBuf {
    match std::env::var("SCIENCEBATCH_TOOLS_DIR") {
        Ok(val) if !val.trim().is_empty() => PathBuf::from(val.trim()),
        _ => app_local_data_dir.join("tools"),
    }
}

pub fn managed_pandoc_dir(app_local_data_dir: &Path) -> PathBuf {
    managed_tools_root(app_local_data_dir).join("pandoc")
}

fn bundled_pandoc_executable() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(PANDOC_EXE)))
}

fn system_path_directories() -> Vec<PathBuf> {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).collect())
        .unwrap_or_default()
}

async fn probe_pandoc_version(executable: &Path) -> Result<((u32, u32, u32), String), String> {
    let mut attempt = 0u8;
    let output = loop {
        let mut cmd = tokio::process::Command::new(executable);
        configure_background_command(&mut cmd);
        cmd.arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        match tokio::time::timeout(VERSION_PROBE_TIMEOUT, cmd.output()).await {
            Err(_) => {
                return Err(format!(
                    "export.pandoc_probe_timeout: Timed out probing Pandoc at {}",
                    executable.display()
                ));
            }
            Ok(Ok(out)) => break out,
            // Multi-threaded fork() can briefly hold a freshly extracted binary FD open (ETXTBSY = 26).
            Ok(Err(e)) if e.raw_os_error() == Some(26) && attempt < 4 => {
                attempt += 1;
                tokio::time::sleep(Duration::from_millis(25 * u64::from(attempt))).await;
            }
            Ok(Err(e)) => {
                return Err(format!(
                    "export.pandoc_probe_failed: Failed to execute {}: {e}",
                    executable.display()
                ));
            }
        }
    };

    if !output.status.success() {
        return Err(format!(
            "export.pandoc_probe_failed: Pandoc exited with status {}",
            output.status
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_pandoc_version_with_raw(&stdout).ok_or_else(|| {
        format!(
            "export.pandoc_version_unparsed: Unable to parse Pandoc version from {}",
            executable.display()
        )
    })
}

fn directory_size_bytes(dir: &Path) -> Option<u64> {
    if !dir.is_dir() {
        return None;
    }
    let mut total: u64 = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let entries = std::fs::read_dir(&current).ok()?;
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    Some(total)
}

pub async fn resolve_pandoc_status(app_local_data_dir: &Path) -> PandocStatus {
    let bundled = bundled_pandoc_executable();
    let managed_dir = managed_pandoc_dir(app_local_data_dir);
    let system_dirs = system_path_directories();
    resolve_pandoc_status_with_paths(bundled.as_deref(), &managed_dir, &system_dirs).await
}

pub(crate) async fn resolve_pandoc_status_with_paths(
    bundled_exe: Option<&Path>,
    managed_dir: &Path,
    system_path_dirs: &[PathBuf],
) -> PandocStatus {
    let managed_exe = managed_dir.join(PANDOC_EXE);
    let managed_installed = managed_exe.is_file();
    let managed_size_bytes = if managed_installed {
        directory_size_bytes(managed_dir)
            .or_else(|| std::fs::metadata(&managed_exe).ok().map(|m| m.len()))
    } else {
        None
    };

    let mut candidates: Vec<(PandocSource, PathBuf)> = Vec::new();
    if let Some(bundled) = bundled_exe {
        if bundled.is_file() {
            candidates.push((PandocSource::Bundled, bundled.to_path_buf()));
        }
    }
    if managed_installed {
        candidates.push((PandocSource::Managed, managed_exe));
    }
    for dir in system_path_dirs {
        let candidate = dir.join(PANDOC_EXE);
        if candidate.is_file() {
            candidates.push((PandocSource::System, candidate));
        }
    }

    let mut winner: Option<(PandocSource, String, PathBuf)> = None;
    let mut detected_unsupported_version: Option<String> = None;

    for (source, path) in candidates {
        if let Ok((parsed, raw)) = probe_pandoc_version(&path).await {
            if is_supported_version(parsed) {
                winner = Some((source, raw, path));
                break;
            } else if detected_unsupported_version.is_none() {
                detected_unsupported_version = Some(raw);
            }
        }
    }

    let release = pinned_release_asset();
    match winner {
        Some((source, version, path)) => PandocStatus {
            available: true,
            source: Some(source),
            version: Some(version),
            executable_path: Some(path.to_string_lossy().to_string()),
            managed_installed,
            managed_size_bytes,
            detected_unsupported_version: None,
            pinned_version: PANDOC_PINNED_VERSION.to_string(),
            minimum_version: PANDOC_MIN_VERSION_STR.to_string(),
            download_size_bytes: release.map(|r| r.size_bytes),
            can_install_managed: release.is_some(),
        },
        None => PandocStatus {
            available: false,
            source: None,
            version: None,
            executable_path: None,
            managed_installed,
            managed_size_bytes,
            detected_unsupported_version,
            pinned_version: PANDOC_PINNED_VERSION.to_string(),
            minimum_version: PANDOC_MIN_VERSION_STR.to_string(),
            download_size_bytes: release.map(|r| r.size_bytes),
            can_install_managed: release.is_some(),
        },
    }
}

pub fn validate_download_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return Err("export.pandoc_invalid_url: Invalid Pandoc download URL.".to_string());
    }
    if let Some(rest) = trimmed.strip_prefix("https://") {
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        if host.is_empty() {
            return Err("export.pandoc_invalid_url: Pandoc HTTPS URL is missing a host.".to_string());
        }
        return Ok(trimmed.to_string());
    }
    for prefix in ["http://127.0.0.1", "http://localhost"] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            if rest.is_empty()
                || rest.starts_with(':')
                || rest.starts_with('/')
                || rest.starts_with('?')
            {
                return Ok(trimmed.to_string());
            }
        }
    }
    Err(format!(
        "export.pandoc_invalid_url: Unsupported Pandoc download protocol or host: {trimmed}"
    ))
}

pub async fn install_managed_pandoc<F>(
    app_local_data_dir: &Path,
    job_id: &str,
    cancellation: &AtomicBool,
    on_progress: F,
) -> Result<PandocStatus, String>
where
    F: FnMut(PandocInstallProgress),
{
    let asset = pinned_release_asset().ok_or_else(|| {
        "export.pandoc_unsupported_platform: Managed Pandoc installation is not available for this platform.".to_string()
    })?;
    let spec = PandocInstallSpec::from(asset);
    install_managed_pandoc_from_asset(app_local_data_dir, &spec, job_id, cancellation, on_progress)
        .await
}

pub async fn install_managed_pandoc_from_asset<F>(
    app_local_data_dir: &Path,
    asset: &PandocInstallSpec,
    job_id: &str,
    cancellation: &AtomicBool,
    mut on_progress: F,
) -> Result<PandocStatus, String>
where
    F: FnMut(PandocInstallProgress),
{
    let validated_url = validate_download_url(&asset.url)?;
    if cancellation.load(Ordering::SeqCst) {
        return Err("export.pandoc_cancelled: Pandoc download was cancelled.".to_string());
    }

    let tools_dir = managed_tools_root(app_local_data_dir);
    let mut staging_guard = TempDirGuard::create(&tools_dir, ".pandoc-staging")?;
    let download_guard = TempDirGuard::create(&tools_dir, ".pandoc-download")?;
    let archive_path = download_guard.path().join("pandoc-archive");

    let client = reqwest::Client::builder()
        .timeout(DOWNLOAD_TIMEOUT)
        .user_agent(format!("ScienceBatch/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("export.pandoc_http_client: Failed to initialize HTTP client: {e}"))?;

    let mut response = client
        .get(&validated_url)
        .send()
        .await
        .map_err(|e| format!("export.pandoc_download_failed: Failed to download Pandoc: {e}"))?
        .error_for_status()
        .map_err(|e| {
            format!("export.pandoc_download_failed: Pandoc download returned HTTP error: {e}")
        })?;

    let total_bytes = asset.size_bytes.or_else(|| response.content_length());
    on_progress(PandocInstallProgress {
        job_id: job_id.to_string(),
        phase: "downloading".to_string(),
        downloaded_bytes: 0,
        total_bytes,
        message: format!("Downloading Pandoc {}...", asset.version),
    });

    let mut archive_file = std::fs::File::create(&archive_path).map_err(|e| {
        format!("export.io_failed: Failed to create temporary download file: {e}")
    })?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_emit_at = Instant::now();
    let mut last_emit_bytes: u64 = 0;

    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("export.pandoc_download_failed: Download stream failed: {e}"))?
    {
        if cancellation.load(Ordering::SeqCst) {
            return Err("export.pandoc_cancelled: Pandoc download was cancelled.".to_string());
        }
        let next_total = downloaded.saturating_add(chunk.len() as u64);
        if next_total > MAX_PANDOC_ARCHIVE_BYTES {
            return Err(format!(
                "export.pandoc_archive_too_large: Pandoc archive exceeds maximum allowed size of {} bytes.",
                MAX_PANDOC_ARCHIVE_BYTES
            ));
        }
        archive_file
            .write_all(&chunk)
            .map_err(|e| format!("export.io_failed: Failed writing downloaded chunk: {e}"))?;
        hasher.update(&chunk);
        downloaded = next_total;

        let elapsed = last_emit_at.elapsed();
        if downloaded.saturating_sub(last_emit_bytes) >= PROGRESS_EMIT_BYTE_STEP
            || elapsed >= PROGRESS_EMIT_INTERVAL
        {
            on_progress(PandocInstallProgress {
                job_id: job_id.to_string(),
                phase: "downloading".to_string(),
                downloaded_bytes: downloaded,
                total_bytes,
                message: format!("Downloading Pandoc {}...", asset.version),
            });
            last_emit_at = Instant::now();
            last_emit_bytes = downloaded;
        }
    }

    archive_file
        .flush()
        .map_err(|e| format!("export.io_failed: Failed flushing downloaded archive: {e}"))?;
    drop(archive_file);

    if cancellation.load(Ordering::SeqCst) {
        return Err("export.pandoc_cancelled: Pandoc download was cancelled.".to_string());
    }

    on_progress(PandocInstallProgress {
        job_id: job_id.to_string(),
        phase: "verifying".to_string(),
        downloaded_bytes: downloaded,
        total_bytes: Some(downloaded),
        message: "Verifying Pandoc archive checksum...".to_string(),
    });

    let actual_sha256 = format!("{:x}", hasher.finalize());
    let expected_sha256 = asset.sha256.trim().to_ascii_lowercase();
    if actual_sha256 != expected_sha256 {
        return Err(format!(
            "export.pandoc_checksum_mismatch: Expected SHA-256 {expected_sha256}, got {actual_sha256}."
        ));
    }

    on_progress(PandocInstallProgress {
        job_id: job_id.to_string(),
        phase: "extracting".to_string(),
        downloaded_bytes: downloaded,
        total_bytes: Some(downloaded),
        message: "Extracting Pandoc binary...".to_string(),
    });

    let staging_exe = staging_guard.path().join(PANDOC_EXE);
    let archive_path_for_extract = archive_path.clone();
    let staging_exe_for_extract = staging_exe.clone();
    let archive_kind = asset.archive_kind;

    tokio::task::spawn_blocking(move || {
        extract_pandoc_binary(
            &archive_path_for_extract,
            &staging_exe_for_extract,
            archive_kind,
        )
    })
    .await
    .map_err(|e| format!("export.task_failed: Pandoc extraction task failed: {e}"))??;

    // Clean up the downloaded archive early before verification/activation.
    drop(download_guard);

    if cancellation.load(Ordering::SeqCst) {
        return Err("export.pandoc_cancelled: Pandoc installation was cancelled.".to_string());
    }

    let (parsed_version, raw_version) = probe_pandoc_version(&staging_exe).await.map_err(|e| {
        format!("export.pandoc_invalid_binary: Extracted Pandoc binary failed verification: {e}")
    })?;
    if !is_supported_version(parsed_version) {
        return Err(format!(
            "export.pandoc_unsupported_version: Extracted Pandoc version {raw_version} is older than minimum {PANDOC_MIN_VERSION_STR}."
        ));
    }

    std::fs::write(
        staging_guard.path().join("PANDOC-GPL-2.0.txt"),
        PANDOC_LICENSE_TEXT,
    )
    .map_err(|e| format!("export.io_failed: Failed writing Pandoc license file: {e}"))?;
    std::fs::write(
        staging_guard.path().join("PANDOC-NOTICE.txt"),
        PANDOC_NOTICE_TEXT,
    )
    .map_err(|e| format!("export.io_failed: Failed writing Pandoc notice file: {e}"))?;

    let installed_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let metadata = serde_json::json!({
        "version": asset.version,
        "detectedVersion": raw_version,
        "sha256": expected_sha256,
        "url": validated_url,
        "sourceUrl": PANDOC_SOURCE_URL,
        "installedAt": installed_at,
    });
    let metadata_bytes = serde_json::to_vec_pretty(&metadata)
        .map_err(|e| format!("export.io_failed: Failed serializing Pandoc metadata: {e}"))?;
    std::fs::write(staging_guard.path().join("metadata.json"), metadata_bytes)
        .map_err(|e| format!("export.io_failed: Failed writing Pandoc metadata file: {e}"))?;

    let managed_dir = managed_pandoc_dir(app_local_data_dir);
    replace_directory_atomically(staging_guard.path(), &managed_dir, &tools_dir)?;
    staging_guard.disarm();

    on_progress(PandocInstallProgress {
        job_id: job_id.to_string(),
        phase: "ready".to_string(),
        downloaded_bytes: downloaded,
        total_bytes: Some(downloaded),
        message: format!("Pandoc {} is ready.", asset.version),
    });

    Ok(resolve_pandoc_status(app_local_data_dir).await)
}

fn replace_directory_atomically(
    staging_dir: &Path,
    target_dir: &Path,
    tools_dir: &Path,
) -> Result<(), String> {
    let mut backup_guard: Option<TempDirGuard> = None;
    let backup_path = if target_dir.exists() {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = tools_dir.join(format!(".pandoc-backup-{}-{seq}", std::process::id()));
        std::fs::rename(target_dir, &path).map_err(|e| {
            format!(
                "export.io_failed: Failed preparing existing managed Pandoc directory for replacement: {e}"
            )
        })?;
        backup_guard = Some(TempDirGuard {
            path: path.clone(),
            active: true,
        });
        Some(path)
    } else {
        None
    };

    if let Err(err) = std::fs::rename(staging_dir, target_dir) {
        if let Some(ref backup) = backup_path {
            if std::fs::rename(backup, target_dir).is_ok() {
                if let Some(ref mut guard) = backup_guard {
                    guard.disarm();
                }
            }
        }
        return Err(format!(
            "export.io_failed: Failed installing managed Pandoc directory into {}: {err}",
            target_dir.display()
        ));
    }

    drop(backup_guard);
    Ok(())
}

fn extract_pandoc_binary(
    archive_path: &Path,
    dest_exe: &Path,
    archive_kind: PandocArchiveKind,
) -> Result<(), String> {
    match archive_kind {
        PandocArchiveKind::TarGz => extract_pandoc_from_tar_gz(archive_path, dest_exe),
        PandocArchiveKind::Zip => extract_pandoc_from_zip(archive_path, dest_exe),
    }
}

fn normalize_archive_entry_path(path: &Path) -> Result<String, String> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(seg) => parts.push(seg.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!(
                    "export.pandoc_unsafe_archive: Archive entry contains unsafe path: {}",
                    path.display()
                ));
            }
        }
    }
    Ok(parts.join("/"))
}

fn copy_bounded<R: Read, W: Write>(
    reader: R,
    writer: &mut W,
    max_bytes: u64,
) -> Result<u64, String> {
    let mut bounded = reader.take(max_bytes + 1);
    let mut total: u64 = 0;
    let mut buf = [0u8; 32 * 1024];
    loop {
        let n = bounded
            .read(&mut buf)
            .map_err(|e| format!("export.pandoc_extract_failed: Failed reading archive entry: {e}"))?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        if total > max_bytes {
            return Err(format!(
                "export.pandoc_extract_failed: Extracted Pandoc binary exceeds {} byte limit.",
                max_bytes
            ));
        }
        writer
            .write_all(&buf[..n])
            .map_err(|e| format!("export.io_failed: Failed writing extracted binary: {e}"))?;
    }
    Ok(total)
}

fn extract_pandoc_from_tar_gz(archive_path: &Path, dest_exe: &Path) -> Result<(), String> {
    let file = std::fs::File::open(archive_path)
        .map_err(|e| format!("export.io_failed: Failed opening downloaded archive: {e}"))?;
    let gz = GzDecoder::new(file);
    let mut archive = Archive::new(gz);
    let entries = archive
        .entries()
        .map_err(|e| format!("export.pandoc_extract_failed: Invalid tar.gz archive: {e}"))?;

    for entry_res in entries {
        let entry = entry_res.map_err(|e| {
            format!("export.pandoc_extract_failed: Failed reading tar.gz entry: {e}")
        })?;
        let entry_path = entry.path().map_err(|e| {
            format!("export.pandoc_extract_failed: Invalid entry path in tar.gz: {e}")
        })?;
        let normalized = normalize_archive_entry_path(&entry_path)?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        if normalized == "pandoc"
            || normalized == "bin/pandoc"
            || normalized.ends_with("/bin/pandoc")
        {
            if entry.size() > MAX_EXTRACTED_PANDOC_BYTES {
                return Err(format!(
                    "export.pandoc_extract_failed: Extracted Pandoc binary exceeds {} byte limit.",
                    MAX_EXTRACTED_PANDOC_BYTES
                ));
            }
            let mut out = std::fs::File::create(dest_exe).map_err(|e| {
                format!("export.io_failed: Failed creating staging Pandoc binary: {e}")
            })?;
            copy_bounded(entry, &mut out, MAX_EXTRACTED_PANDOC_BYTES)?;
            out.flush()
                .map_err(|e| format!("export.io_failed: Failed flushing Pandoc binary: {e}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(dest_exe, std::fs::Permissions::from_mode(0o755)).map_err(
                    |e| {
                        format!(
                            "export.io_failed: Failed setting executable permissions on Pandoc: {e}"
                        )
                    },
                )?;
            }
            return Ok(());
        }
    }

    Err("export.pandoc_extract_failed: Pandoc executable was not found in tar.gz archive.".to_string())
}

fn extract_pandoc_from_zip(archive_path: &Path, dest_exe: &Path) -> Result<(), String> {
    let file = std::fs::File::open(archive_path)
        .map_err(|e| format!("export.io_failed: Failed opening downloaded archive: {e}"))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("export.pandoc_extract_failed: Invalid ZIP archive: {e}"))?;

    for idx in 0..archive.len() {
        let entry = archive.by_index(idx).map_err(|e| {
            format!("export.pandoc_extract_failed: Failed reading ZIP entry: {e}")
        })?;
        let Some(enclosed) = entry.enclosed_name() else {
            return Err(format!(
                "export.pandoc_unsafe_archive: ZIP archive entry contains unsafe path: {}",
                entry.name()
            ));
        };
        if entry.is_dir() || entry.is_symlink() {
            continue;
        }
        let normalized = normalize_archive_entry_path(&enclosed)?;
        if normalized == "pandoc.exe" || normalized.ends_with("/pandoc.exe") {
            if entry.size() > MAX_EXTRACTED_PANDOC_BYTES {
                return Err(format!(
                    "export.pandoc_extract_failed: Extracted Pandoc binary exceeds {} byte limit.",
                    MAX_EXTRACTED_PANDOC_BYTES
                ));
            }
            let mut out = std::fs::File::create(dest_exe).map_err(|e| {
                format!("export.io_failed: Failed creating staging Pandoc binary: {e}")
            })?;
            copy_bounded(entry, &mut out, MAX_EXTRACTED_PANDOC_BYTES)?;
            out.flush()
                .map_err(|e| format!("export.io_failed: Failed flushing Pandoc binary: {e}"))?;
            return Ok(());
        }
    }

    Err("export.pandoc_extract_failed: pandoc.exe was not found in ZIP archive.".to_string())
}

pub async fn remove_managed_pandoc(app_local_data_dir: &Path) -> Result<PandocStatus, String> {
    let managed_dir = managed_pandoc_dir(app_local_data_dir);
    if managed_dir.exists() {
        std::fs::remove_dir_all(&managed_dir).map_err(|e| {
            format!("export.pandoc_remove_failed: Failed to remove managed Pandoc installation: {e}")
        })?;
    }
    Ok(resolve_pandoc_status(app_local_data_dir).await)
}

fn validate_relative_path(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err(format!("export.invalid_path: Invalid relative path '{raw}'."));
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') {
        return Err(format!(
            "export.invalid_path: Absolute path is not allowed: '{raw}'."
        ));
    }
    let mut out = PathBuf::new();
    for segment in trimmed.split(['/', '\\']) {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." || segment.contains(':') {
            return Err(format!(
                "export.invalid_path: Path traversal is not allowed: '{raw}'."
            ));
        }
        out.push(segment);
    }
    if out.as_os_str().is_empty() {
        return Err(format!("export.invalid_path: Invalid relative path '{raw}'."));
    }
    Ok(out)
}

fn stage_project_directory(
    project_dir: &Path,
    staging_dir: &Path,
    canonical_dest: Option<&Path>,
) -> Result<(), String> {
    let mut total_bytes: u64 = 0;
    let mut entry_count: usize = 0;

    fn copy_dir(
        current: &Path,
        dest: &Path,
        canonical_dest: Option<&Path>,
        total_bytes: &mut u64,
        entry_count: &mut usize,
    ) -> Result<(), String> {
        let entries = std::fs::read_dir(current).map_err(|e| {
            format!(
                "export.io_failed: Failed reading project directory {}: {e}",
                current.display()
            )
        })?;

        for entry_res in entries {
            let entry = entry_res.map_err(|e| {
                format!("export.io_failed: Failed iterating project directory: {e}")
            })?;
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if name_str.starts_with('.') || name_str == "target" || name_str == "node_modules" {
                continue;
            }
            let file_type = entry.file_type().map_err(|e| {
                format!("export.io_failed: Failed inspecting entry type: {e}")
            })?;
            if file_type.is_symlink() {
                continue;
            }
            let src_path = entry.path();
            if let Some(dest_canon) = canonical_dest {
                if let Ok(src_canon) = src_path.canonicalize() {
                    if src_canon == dest_canon {
                        continue;
                    }
                }
            }

            *entry_count += 1;
            if *entry_count > MAX_STAGING_ENTRIES {
                return Err(format!(
                    "export.staging_limit_exceeded: Project exceeds maximum staged entry limit of {MAX_STAGING_ENTRIES}."
                ));
            }

            let target_path = dest.join(&name);
            if file_type.is_dir() {
                std::fs::create_dir_all(&target_path).map_err(|e| {
                    format!(
                        "export.io_failed: Failed creating staging directory {}: {e}",
                        target_path.display()
                    )
                })?;
                copy_dir(
                    &src_path,
                    &target_path,
                    canonical_dest,
                    total_bytes,
                    entry_count,
                )?;
            } else if file_type.is_file() {
                let meta = entry.metadata().map_err(|e| {
                    format!(
                        "export.io_failed: Failed reading metadata for {}: {e}",
                        src_path.display()
                    )
                })?;
                *total_bytes = total_bytes.saturating_add(meta.len());
                if *total_bytes > MAX_STAGING_BYTES {
                    return Err(format!(
                        "export.staging_limit_exceeded: Project exceeds maximum staged size of {MAX_STAGING_BYTES} bytes."
                    ));
                }
                std::fs::copy(&src_path, &target_path).map_err(|e| {
                    format!(
                        "export.io_failed: Failed staging file {}: {e}",
                        src_path.display()
                    )
                })?;
            }
        }
        Ok(())
    }

    copy_dir(
        project_dir,
        staging_dir,
        canonical_dest,
        &mut total_bytes,
        &mut entry_count,
    )
}

fn strip_latex_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for line in source.lines() {
        let mut escaped = false;
        for ch in line.chars() {
            if escaped {
                out.push(ch);
                escaped = false;
            } else if ch == '\\' {
                out.push(ch);
                escaped = true;
            } else if ch == '%' {
                break;
            } else {
                out.push(ch);
            }
        }
        out.push('\n');
    }
    out
}

fn strip_typst_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let chars: Vec<char> = source.chars().collect();
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;
    let mut block_depth: usize = 0;

    while i < chars.len() {
        let ch = chars[i];
        if block_depth > 0 {
            if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
                block_depth += 1;
                i += 2;
                continue;
            }
            if ch == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                block_depth -= 1;
                i += 2;
                continue;
            }
            if ch == '\n' {
                out.push('\n');
            }
            i += 1;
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
            i += 1;
            continue;
        }

        if ch == '"' {
            in_string = true;
            out.push(ch);
            i += 1;
        } else if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            block_depth = 1;
            i += 2;
        } else {
            out.push(ch);
            i += 1;
        }
    }
    out
}

fn resolve_staged_candidate(
    staging_dir: &Path,
    main_rel_parent: &Path,
    raw_ref: &str,
) -> Option<String> {
    let trimmed = raw_ref.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return None;
    }

    let normalize_under_base = |base: &Path, rel: &str| -> Option<PathBuf> {
        if rel.starts_with('/') || rel.starts_with('\\') {
            return None;
        }
        let mut rel_parts: Vec<String> = base
            .components()
            .filter_map(|c| match c {
                Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect();
        for seg in rel.split(['/', '\\']) {
            if seg.is_empty() || seg == "." {
                continue;
            }
            if seg.contains(':') {
                return None;
            }
            if seg == ".." {
                rel_parts.pop()?;
            } else {
                rel_parts.push(seg.to_string());
            }
        }
        if rel_parts.is_empty() {
            return None;
        }
        let mut pb = PathBuf::new();
        for part in rel_parts {
            pb.push(part);
        }
        Some(pb)
    };

    if !main_rel_parent.as_os_str().is_empty() {
        if let Some(rel_path) = normalize_under_base(main_rel_parent, trimmed) {
            if staging_dir.join(&rel_path).is_file() {
                return Some(rel_path.to_string_lossy().replace('\\', "/"));
            }
        }
    }

    if let Some(rel_path) = normalize_under_base(Path::new(""), trimmed) {
        if staging_dir.join(&rel_path).is_file() {
            return Some(rel_path.to_string_lossy().replace('\\', "/"));
        }
    }

    None
}

fn collect_root_files_with_extension(staging_dir: &Path, ext: &str) -> Vec<String> {
    let mut matches = Vec::new();
    let Ok(entries) = std::fs::read_dir(staging_dir) else {
        return matches;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_file() {
            continue;
        }
        let path = entry.path();
        if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case(ext))
            .unwrap_or(false)
        {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                matches.push(name.to_string());
            }
        }
    }
    matches.sort();
    matches
}

#[derive(Debug, Default, PartialEq, Eq)]
struct DetectedResources {
    bibliographies: Vec<String>,
    csl: Option<String>,
}

fn push_unique_bib(
    bibliographies: &mut Vec<String>,
    seen_bibs: &mut HashSet<String>,
    resolved: String,
) {
    if seen_bibs.insert(resolved.clone()) {
        bibliographies.push(resolved);
    }
}

fn any_staged_tex_file_matches_cite(staging_dir: &Path, cite_re: &Regex) -> bool {
    const MAX_FILES: usize = 128;
    const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
    let mut stack = vec![staging_dir.to_path_buf()];
    let mut scanned = 0usize;

    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if ft.is_dir() {
                stack.push(path);
            } else if ft.is_file()
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("tex"))
            {
                if scanned >= MAX_FILES {
                    return false;
                }
                scanned += 1;
                if let Ok(meta) = entry.metadata() {
                    if meta.len() > MAX_FILE_BYTES {
                        continue;
                    }
                }
                if let Ok(raw) = std::fs::read_to_string(&path) {
                    let stripped = strip_latex_comments(&raw);
                    if cite_re.is_match(&stripped) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn typst_contains_cite_key(stripped: &str, key: &str) -> bool {
    if key.is_empty() {
        return false;
    }
    let needle = format!("@{key}");
    let mut cursor = 0usize;
    while let Some(rel_idx) = stripped[cursor..].find(&needle) {
        let match_start = cursor + rel_idx;
        let after_idx = match_start + needle.len();
        let prev_ok = stripped[..match_start]
            .chars()
            .next_back()
            .map_or(true, |c| !(c.is_ascii_alphanumeric() || c == '_'));
        let next_ok = match stripped[after_idx..].chars().next() {
            None => true,
            Some(c) if c.is_ascii_alphanumeric() || c == '_' => false,
            Some(c @ (':' | '-')) => !stripped[after_idx + c.len_utf8()..]
                .chars()
                .next()
                .is_some_and(|after_sep| after_sep.is_ascii_alphanumeric() || after_sep == '_'),
            Some(_) => true,
        };
        if prev_ok && next_ok {
            return true;
        }
        cursor = match_start + 1;
    }
    false
}

fn localized_references_title(lang: &str) -> &'static str {
    let lower = lang.trim().to_ascii_lowercase();
    let primary = lower.split(['-', '_']).next().unwrap_or("");
    match primary {
        "es" => "Referencias",
        "fr" => "Références",
        "de" => "Literatur",
        "pt" => "Referências",
        "it" => "Riferimenti",
        _ => "References",
    }
}

fn detect_bibliography_and_csl(
    engine: &str,
    staging_dir: &Path,
    main_rel_path: &Path,
    main_source: &str,
) -> DetectedResources {
    static LATEX_BIB_RE: OnceLock<Regex> = OnceLock::new();
    static LATEX_ADDBIB_RE: OnceLock<Regex> = OnceLock::new();
    static LATEX_CITE_RE: OnceLock<Regex> = OnceLock::new();
    static TYPST_BIB_SINGLE_RE: OnceLock<Regex> = OnceLock::new();
    static TYPST_BIB_ARRAY_RE: OnceLock<Regex> = OnceLock::new();
    static TYPST_QUOTED_RE: OnceLock<Regex> = OnceLock::new();
    static TYPST_CSL_RE: OnceLock<Regex> = OnceLock::new();
    static BIB_ENTRY_KEY_RE: OnceLock<Regex> = OnceLock::new();

    let main_rel_parent = main_rel_path.parent().unwrap_or_else(|| Path::new(""));
    let mut bibliographies = Vec::new();
    let mut seen_bibs = HashSet::new();
    let mut explicit_csl: Option<String> = None;

    if engine == "latex" {
        let stripped = strip_latex_comments(main_source);
        let bib_re = LATEX_BIB_RE
            .get_or_init(|| Regex::new(r"\\bibliography\s*\{([^}]+)\}").expect("valid regex"));
        let addbib_re = LATEX_ADDBIB_RE.get_or_init(|| {
            Regex::new(r"\\addbibresource(?:\[[^\]]*\])?\s*\{([^}]+)\}").expect("valid regex")
        });
        let cite_re = LATEX_CITE_RE.get_or_init(|| {
            Regex::new(
                r"\\(?:cite|citep|citet|citealt|citealp|citeauthor|citeyear|parencite|textcite|autocite|nocite)(?:\s|\*|\{|\[)",
            )
            .expect("valid regex")
        });

        for cap in bib_re.captures_iter(&stripped) {
            for item in cap[1].split(',') {
                let entry = item.trim();
                if entry.is_empty() {
                    continue;
                }
                let has_bib_ext = Path::new(entry)
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("bib"))
                    .unwrap_or(false);
                if has_bib_ext {
                    if let Some(found) = resolve_staged_candidate(staging_dir, main_rel_parent, entry)
                    {
                        push_unique_bib(&mut bibliographies, &mut seen_bibs, found);
                    }
                } else {
                    let with_ext = format!("{entry}.bib");
                    if let Some(found) =
                        resolve_staged_candidate(staging_dir, main_rel_parent, &with_ext)
                            .or_else(|| resolve_staged_candidate(staging_dir, main_rel_parent, entry))
                    {
                        push_unique_bib(&mut bibliographies, &mut seen_bibs, found);
                    }
                }
            }
        }

        for cap in addbib_re.captures_iter(&stripped) {
            let entry = cap[1].trim();
            if !entry.is_empty() {
                if let Some(found) = resolve_staged_candidate(staging_dir, main_rel_parent, entry) {
                    push_unique_bib(&mut bibliographies, &mut seen_bibs, found);
                }
            }
        }

        if bibliographies.is_empty() {
            let root_bibs = collect_root_files_with_extension(staging_dir, "bib");
            if !root_bibs.is_empty()
                && (cite_re.is_match(&stripped)
                    || any_staged_tex_file_matches_cite(staging_dir, cite_re))
            {
                for root_bib in root_bibs {
                    push_unique_bib(&mut bibliographies, &mut seen_bibs, root_bib);
                }
            }
        }
    } else if engine == "typst" {
        let stripped = strip_typst_comments(main_source);
        let single_re = TYPST_BIB_SINGLE_RE.get_or_init(|| {
            Regex::new(r#"#bibliography\s*\(\s*"([^"]+)"[^)]*\)"#).expect("valid regex")
        });
        let array_re = TYPST_BIB_ARRAY_RE.get_or_init(|| {
            Regex::new(r#"#bibliography\s*\(\s*\(([^)]+)\)[^)]*\)"#).expect("valid regex")
        });
        let quoted_re =
            TYPST_QUOTED_RE.get_or_init(|| Regex::new(r#""([^"]+)""#).expect("valid regex"));
        let csl_re = TYPST_CSL_RE.get_or_init(|| {
            Regex::new(r#"style\s*:\s*"([^"]+\.csl)""#).expect("valid regex")
        });

        for cap in single_re.captures_iter(&stripped) {
            if let Some(found) = resolve_staged_candidate(staging_dir, main_rel_parent, &cap[1]) {
                push_unique_bib(&mut bibliographies, &mut seen_bibs, found);
            }
        }

        for cap in array_re.captures_iter(&stripped) {
            for item_cap in quoted_re.captures_iter(&cap[1]) {
                if let Some(found) =
                    resolve_staged_candidate(staging_dir, main_rel_parent, &item_cap[1])
                {
                    push_unique_bib(&mut bibliographies, &mut seen_bibs, found);
                }
            }
        }

        for cap in csl_re.captures_iter(&stripped) {
            if let Some(found) = resolve_staged_candidate(staging_dir, main_rel_parent, &cap[1]) {
                explicit_csl = Some(found);
                break;
            }
        }

        if bibliographies.is_empty() {
            let root_bibs = collect_root_files_with_extension(staging_dir, "bib");
            if !root_bibs.is_empty() {
                let bib_key_re = BIB_ENTRY_KEY_RE.get_or_init(|| {
                    Regex::new(r"@(\w+)\s*\{\s*([^,\s]+)").expect("valid regex")
                });
                for root_bib in root_bibs {
                    let bib_path = staging_dir.join(&root_bib);
                    let Ok(bib_content) = std::fs::read_to_string(&bib_path) else {
                        continue;
                    };
                    let matched = bib_key_re.captures_iter(&bib_content).any(|cap| {
                        if matches!(
                            cap[1].to_ascii_lowercase().as_str(),
                            "comment" | "preamble" | "string"
                        ) {
                            return false;
                        }
                        typst_contains_cite_key(&stripped, &cap[2])
                    });
                    if matched {
                        push_unique_bib(&mut bibliographies, &mut seen_bibs, root_bib);
                    }
                }
            }
        }
    }

    let csl = explicit_csl.or_else(|| {
        let root_csl = collect_root_files_with_extension(staging_dir, "csl");
        if root_csl.len() == 1 {
            Some(root_csl[0].clone())
        } else {
            None
        }
    });

    DetectedResources {
        bibliographies,
        csl,
    }
}

fn stage_template_assets(
    staging_dir: &Path,
    engine: &str,
    template_assets: Option<&str>,
) -> Result<(), String> {
    let allowed = matches!(
        (engine, template_assets.map(str::trim)),
        ("latex", Some("starter-latex")) | ("typst", Some("starter-typst"))
    );
    if !allowed {
        return Ok(());
    }

    let starter_files: [(&str, &[u8]); 3] = [
        ("references.bib", crate::compiler::embedded::SAMPLE_BIB),
        ("assets/sample.png", crate::compiler::embedded::SAMPLE_PNG),
        ("assets/sample.gif", crate::compiler::embedded::SAMPLE_GIF),
    ];

    for (rel_path, bytes) in starter_files {
        let dest = staging_dir.join(rel_path);
        if dest.exists() {
            continue;
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "export.io_failed: Failed creating starter asset parent directory {}: {e}",
                    parent.display()
                )
            })?;
        }
        std::fs::write(&dest, bytes).map_err(|e| {
            format!(
                "export.io_failed: Failed staging starter asset {}: {e}",
                dest.display()
            )
        })?;
    }

    Ok(())
}

pub async fn export_to_docx(
    app_local_data_dir: &Path,
    request: DocxExportRequest,
) -> Result<DocxExportResult, String> {
    let bundled = bundled_pandoc_executable();
    let managed_dir = managed_pandoc_dir(app_local_data_dir);
    let system_dirs = system_path_directories();
    export_to_docx_with_paths(bundled.as_deref(), &managed_dir, &system_dirs, request).await
}

pub(crate) async fn export_to_docx_with_paths(
    bundled_exe: Option<&Path>,
    managed_dir: &Path,
    system_path_dirs: &[PathBuf],
    request: DocxExportRequest,
) -> Result<DocxExportResult, String> {
    if request.engine != "latex" && request.engine != "typst" {
        return Err(format!(
            "export.invalid_engine: Unsupported export engine '{}'; expected 'latex' or 'typst'.",
            request.engine
        ));
    }

    let dest_trimmed = request.dest_path.trim();
    if dest_trimmed.is_empty() {
        return Err("export.invalid_dest_path: Destination path must not be empty.".to_string());
    }
    let dest_path = PathBuf::from(dest_trimmed);

    let validated_ref_doc = match request
        .reference_doc
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw_ref) => {
            let ref_path = PathBuf::from(raw_ref);
            let is_docx = ref_path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("docx"))
                .unwrap_or(false);
            if !ref_path.is_file() || !is_docx {
                return Err(format!(
                    "export.invalid_reference_doc: Reference document must be an existing .docx file: {raw_ref}"
                ));
            }
            Some(ref_path)
        }
        None => None,
    };

    let status = resolve_pandoc_status_with_paths(bundled_exe, managed_dir, system_path_dirs).await;
    if !status.available {
        if let Some(unsupported) = status.detected_unsupported_version {
            return Err(format!(
                "export.pandoc_unsupported_version: Detected Pandoc {unsupported}, but ScienceBatch requires Pandoc {PANDOC_MIN_VERSION_STR} or newer."
            ));
        }
        return Err("export.pandoc_not_found: Pandoc is not installed or could not be found.".to_string());
    }

    let pandoc_exe = status
        .executable_path
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| "export.pandoc_not_found: Pandoc executable path is missing.".to_string())?;
    let pandoc_version = status
        .version
        .clone()
        .unwrap_or_else(|| PANDOC_MIN_VERSION_STR.to_string());
    let pandoc_source = status.source.unwrap_or(PandocSource::System);

    let default_main = if request.engine == "typst" {
        "main.typ"
    } else {
        "main.tex"
    };
    let raw_main = request
        .main_file
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_main);
    let main_rel_path = validate_relative_path(raw_main)?;

    let mut validated_overlays = Vec::new();
    if let Some(overlays) = &request.overlays {
        for (rel, content) in overlays {
            let clean_rel = validate_relative_path(rel)?;
            validated_overlays.push((clean_rel, content.clone()));
        }
    }

    let project_dir_opt = request
        .project_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    if let Some(ref proj_dir) = project_dir_opt {
        if !proj_dir.is_dir() {
            return Err(format!(
                "export.project_dir_not_found: Project directory does not exist: {}",
                proj_dir.display()
            ));
        }
    }

    let staging_guard = TempDirGuard::create(&std::env::temp_dir(), "sciencebatch-docx-export")?;
    let staging_dir = staging_guard.path().to_path_buf();
    let canonical_dest = dest_path.canonicalize().ok();
    let project_dir_for_stage = project_dir_opt.clone();
    let source_content = request.source_content.clone();
    let main_rel_for_stage = main_rel_path.clone();
    let engine_for_detect = request.engine.clone();
    let template_assets = request.template_assets.clone();

    let (detected, latex_prep) = tokio::task::spawn_blocking(
        move || -> Result<(DetectedResources, StagedLatexPrepInfo), String> {
            if let Some(ref proj_dir) = project_dir_for_stage {
                stage_project_directory(proj_dir, &staging_dir, canonical_dest.as_deref())?;
            }

            let mut overlay_paths = HashSet::new();
            for (rel_path, content) in validated_overlays {
                let target = staging_dir.join(&rel_path);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| {
                        format!(
                            "export.io_failed: Failed creating overlay parent directory {}: {e}",
                            parent.display()
                        )
                    })?;
                }
                std::fs::write(&target, content.as_bytes()).map_err(|e| {
                    format!(
                        "export.io_failed: Failed writing overlay file {}: {e}",
                        target.display()
                    )
                })?;
                overlay_paths.insert(rel_path);
            }

            if let Some(content) = source_content {
                if !overlay_paths.contains(&main_rel_for_stage) {
                    let target = staging_dir.join(&main_rel_for_stage);
                    if let Some(parent) = target.parent() {
                        std::fs::create_dir_all(parent).map_err(|e| {
                            format!(
                                "export.io_failed: Failed creating main file parent directory {}: {e}",
                                parent.display()
                            )
                        })?;
                    }
                    std::fs::write(&target, content.as_bytes()).map_err(|e| {
                        format!(
                            "export.io_failed: Failed writing main file {}: {e}",
                            target.display()
                        )
                    })?;
                }
            }

            stage_template_assets(&staging_dir, &engine_for_detect, template_assets.as_deref())?;

            let staged_main = staging_dir.join(&main_rel_for_stage);
            if !staged_main.is_file() {
                return Err(format!(
                    "export.main_file_missing: Main document '{}' was not found.",
                    main_rel_for_stage.to_string_lossy()
                ));
            }

            let main_text = std::fs::read_to_string(&staged_main).map_err(|e| {
                format!(
                    "export.io_failed: Failed reading staged main document {}: {e}",
                    staged_main.display()
                )
            })?;
            let detected = detect_bibliography_and_csl(
                &engine_for_detect,
                &staging_dir,
                &main_rel_for_stage,
                &main_text,
            );
            let latex_prep = if engine_for_detect == "latex" {
                prepare_staged_latex_project(&staging_dir, &main_rel_for_stage)?
            } else if engine_for_detect == "typst" {
                prepare_staged_typst_project(&staging_dir, &main_rel_for_stage)?
            } else {
                StagedLatexPrepInfo::default()
            };
            Ok((detected, latex_prep))
        },
    )
    .await
    .map_err(|e| format!("export.task_failed: Staging task failed: {e}"))??;

    let staging_dir = staging_guard.path();
    let has_custom_ref_doc = validated_ref_doc.is_some();
    let effective_ref_doc = match validated_ref_doc {
        Some(path) => Some(path),
        None => {
            let style_config = DocxStyleConfig {
                accent_hex: latex_prep.accent_color.as_deref(),
                is_curve: latex_prep.is_curve,
                detected_language: &latex_prep.detected_language,
                visual_profile: request.visual_profile.as_ref(),
                source_body_font: latex_prep.source_body_font.as_deref(),
                source_heading_font: latex_prep.source_heading_font.as_deref(),
                source_heading_is_sans: latex_prep.source_heading_is_sans,
                header_contact_line_count: latex_prep.header_contact_line_count,
                source_justify: latex_prep.source_justify,
                source_line_spacing_multiple: latex_prep.source_line_spacing_multiple,
                source_first_line_indent_pt: latex_prep.source_first_line_indent_pt,
                source_paragraph_spacing_pt: latex_prep.source_paragraph_spacing_pt,
            };
            generate_default_reference_docx(&pandoc_exe, staging_dir, &style_config).await
        }
    };

    let mut resource_paths: Vec<PathBuf> = Vec::new();
    let mut push_resource_path = |path: PathBuf| {
        if !resource_paths.contains(&path) {
            resource_paths.push(path);
        }
    };
    let main_parent_non_empty = main_rel_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty());

    push_resource_path(staging_dir.to_path_buf());
    if let Some(main_parent) = main_parent_non_empty {
        let staged_main_dir = staging_dir.join(main_parent);
        if staged_main_dir.is_dir() {
            push_resource_path(staged_main_dir);
        }
    }
    if let Some(ref proj_dir) = project_dir_opt {
        push_resource_path(proj_dir.to_path_buf());
        if let Some(main_parent) = main_parent_non_empty {
            let proj_main_dir = proj_dir.join(main_parent);
            if proj_main_dir.is_dir() {
                push_resource_path(proj_main_dir);
            }
        }
    }
    let resource_path = resource_paths
        .into_iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(RESOURCE_PATH_SEP);

    let mut args = vec![
        "-f".to_string(),
        request.engine.clone(),
        "-t".to_string(),
        "docx".to_string(),
        format!("--resource-path={resource_path}"),
    ];
    if latex_prep.use_numbered_sections {
        args.push("--number-sections".to_string());
    }
    if !latex_prep.detected_language.is_empty() {
        args.push(format!("--metadata=lang:{}", latex_prep.detected_language));
    }
    if let Some(ref filter_path) = latex_prep.lua_filter_path {
        args.push(format!("--lua-filter={}", filter_path.display()));
    }
    if !detected.bibliographies.is_empty() {
        args.push("--citeproc".to_string());
        for bib in &detected.bibliographies {
            args.push(format!("--bibliography={bib}"));
        }
        if !latex_prep.is_curve && !latex_prep.has_explicit_references_heading {
            args.push(format!(
                "--metadata=reference-section-title:{}",
                localized_references_title(&latex_prep.detected_language)
            ));
        }
    }
    if let Some(ref csl) = detected.csl {
        args.push(format!("--csl={csl}"));
    }
    if let Some(ref ref_doc) = effective_ref_doc {
        args.push(format!("--reference-doc={}", ref_doc.display()));
    }
    args.push("-o".to_string());
    args.push(OUTPUT_FILENAME.to_string());
    args.push(main_rel_path.to_string_lossy().replace('\\', "/"));

    let mut output = run_pandoc_export_command(&pandoc_exe, staging_dir, &args).await?;
    let mut used_latex_macro_fallback = false;
    if !output.status.success() && request.engine == "latex" && output.status.code() == Some(64) {
        let mut fallback_args = args.clone();
        fallback_args[1] = "latex-latex_macros".to_string();
        let fallback_output =
            run_pandoc_export_command(&pandoc_exe, staging_dir, &fallback_args).await?;
        if fallback_output.status.success() {
            used_latex_macro_fallback = true;
        }
        output = fallback_output;
    }

    let stderr_text = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        let code_label = output
            .status
            .code()
            .map(|c| c.to_string())
            .unwrap_or_else(|| "unknown".to_string());
        let details = truncate_utf8(stderr_text.trim(), MAX_ERROR_DETAIL_BYTES);
        if details.is_empty() {
            return Err(format!(
                "export.pandoc_failed: Pandoc exited with status {code_label}."
            ));
        }
        return Err(format!(
            "export.pandoc_failed: Pandoc exited with status {code_label}: {details}"
        ));
    }

    let staged_output = staging_dir.join(OUTPUT_FILENAME);
    let out_meta = std::fs::metadata(&staged_output).map_err(|_| {
        "export.pandoc_empty_output: Pandoc did not produce an output .docx file.".to_string()
    })?;
    if out_meta.len() == 0 {
        return Err("export.pandoc_empty_output: Pandoc produced an empty .docx file.".to_string());
    }

    let should_post_process =
        latex_prep.is_curve || latex_prep.has_inline_icons || is_valid_docx_archive(&staged_output);
    if should_post_process {
        let header_rect = request
            .visual_profile
            .as_ref()
            .and_then(|vp| vp.header_image_rect_pt.as_ref());
        let content_width_twips =
            super::docx_style::compute_content_width_twips(request.visual_profile.as_ref());
        let post_options = DocxPostProcessOptions {
            is_curve: latex_prep.is_curve,
            has_header_photo: latex_prep.photo_rel_path.is_some(),
            header_photo_width_pt: header_rect.map(|r| r.width_pt),
            header_photo_height_pt: header_rect.map(|r| r.height_pt),
            center_figures: !latex_prep.is_curve,
            polish_academic_tables: !latex_prep.is_curve,
            apply_booktabs_borders: !latex_prep.is_curve && !has_custom_ref_doc,
            content_width_twips: Some(content_width_twips),
        };
        post_process_docx(&staged_output, &post_options)?;
    }

    write_file_atomically(&staged_output, &dest_path)?;

    let mut warnings = Vec::new();
    if used_latex_macro_fallback {
        warnings.push(LATEX_MACRO_FALLBACK_WARNING.to_string());
    }
    warnings.extend(
        stderr_text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .take(MAX_WARNING_LINES.saturating_sub(warnings.len()))
            .map(ToOwned::to_owned),
    );

    Ok(DocxExportResult {
        output_path: dest_path.to_string_lossy().to_string(),
        engine: request.engine,
        pandoc_version,
        pandoc_source,
        warnings,
    })
}

fn is_valid_docx_archive(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(mut archive) = ZipArchive::new(std::io::BufReader::new(file)) else {
        return false;
    };
    let has_document_xml = archive.by_name("word/document.xml").is_ok();
    has_document_xml
}

async fn run_pandoc_export_command(
    pandoc_exe: &Path,
    staging_dir: &Path,
    args: &[String],
) -> Result<std::process::Output, String> {
    let mut cmd = tokio::process::Command::new(pandoc_exe);
    configure_background_command(&mut cmd);
    cmd.args(args)
        .current_dir(staging_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    tokio::time::timeout(EXPORT_TIMEOUT, cmd.output())
        .await
        .map_err(|_| {
            "export.pandoc_timeout: Pandoc conversion timed out after 120 seconds.".to_string()
        })?
        .map_err(|e| format!("export.pandoc_failed: Failed to run Pandoc: {e}"))
}

fn truncate_utf8(input: &str, max_bytes: usize) -> &str {
    if input.len() <= max_bytes {
        return input;
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    &input[..end]
}

fn write_file_atomically(source_file: &Path, dest_path: &Path) -> Result<(), String> {
    if let Some(parent) = dest_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!(
                "export.io_failed: Failed creating destination directory {}: {e}",
                parent.display()
            )
        })?;
    }

    let parent_dir = dest_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp_dest = parent_dir.join(format!(".sciencebatch-docx-{}-{seq}.tmp", std::process::id()));
    let mut temp_guard = TempFileGuard::new(temp_dest.clone());

    std::fs::copy(source_file, &temp_dest).map_err(|e| {
        format!(
            "export.io_failed: Failed writing temporary output file {}: {e}",
            temp_dest.display()
        )
    })?;
    if let Ok(file) = std::fs::OpenOptions::new().read(true).write(true).open(&temp_dest) {
        let _ = file.sync_all();
    }

    match std::fs::rename(&temp_dest, dest_path) {
        Ok(()) => {
            temp_guard.disarm();
            Ok(())
        }
        Err(rename_err) => {
            std::fs::copy(&temp_dest, dest_path).map_err(|copy_err| {
                format!(
                    "export.io_failed: Failed finalizing output file {} (rename: {rename_err}; copy: {copy_err})",
                    dest_path.display()
                )
            })?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use flate2::write::GzEncoder;
    #[cfg(unix)]
    use flate2::Compression;
    use tempfile::TempDir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn parses_and_validates_pandoc_versions() {
        assert_eq!(parse_pandoc_version("pandoc 3.14\nFeatures: +server"), Some((3, 14, 0)));
        assert_eq!(parse_pandoc_version("pandoc.exe 3.1.2\r\n"), Some((3, 1, 2)));
        assert_eq!(parse_pandoc_version("pandoc 3.7.0.2\n"), Some((3, 7, 0)));
        assert_eq!(parse_pandoc_version("pandoc 2.19.2\n"), Some((2, 19, 2)));
        assert_eq!(parse_pandoc_version("pandoc 3.1.1"), Some((3, 1, 1)));
        assert_eq!(parse_pandoc_version("pandoc 3"), None);
        assert_eq!(parse_pandoc_version("not pandoc 3.14"), None);
        assert_eq!(parse_pandoc_version(""), None);

        assert!(is_supported_version((3, 1, 2)));
        assert!(is_supported_version((3, 14, 0)));
        assert!(is_supported_version((3, 7, 0)));
        assert!(!is_supported_version((3, 1, 1)));
        assert!(!is_supported_version((2, 19, 2)));
    }

    #[test]
    fn detects_latex_and_typst_bibliographies_and_csl() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("refs.bib"), "@article{a, title={A}}").unwrap();
        std::fs::write(dir.path().join("extra.bib"), "@article{b, title={B}}").unwrap();
        std::fs::write(dir.path().join("custom.csl"), "<style/>").unwrap();

        let latex_src = r#"
% \bibliography{commented}
\newcommand{\pct}{100\%}% \addbibresource{commented2.bib}
\bibliography{refs, missing}
\addbibresource[location=local]{extra.bib}
"#;
        let detected_latex =
            detect_bibliography_and_csl("latex", dir.path(), Path::new("main.tex"), latex_src);
        assert_eq!(
            detected_latex.bibliographies,
            vec!["refs.bib".to_string(), "extra.bib".to_string()]
        );
        assert_eq!(detected_latex.csl.as_deref(), Some("custom.csl"));

        // Fallback root .bib detection when \cite* is present without explicit \bibliography
        for cite_cmd in [
            r"\parencite{a}",
            r"\citep{a}",
            r"\citet[p. 2]{a}",
            r"\citealt*{a}",
            r"\citealp{a}",
            r"\citeauthor{a}",
            r"\citeyear{a}",
            r"\nocite{*}",
        ] {
            let fallback_src = format!(r"\section{{Intro}} See {cite_cmd}.");
            let detected_fallback =
                detect_bibliography_and_csl("latex", dir.path(), Path::new("main.tex"), &fallback_src);
            assert_eq!(
                detected_fallback.bibliographies,
                vec!["extra.bib".to_string(), "refs.bib".to_string()],
                "failed for {cite_cmd}"
            );
        }

        // Staged .tex include fallback when main_source has no cite command
        std::fs::create_dir_all(dir.path().join("sections")).unwrap();
        std::fs::write(
            dir.path().join("sections/ch1.tex"),
            r"\section{Ch1} Prior work~\citep{a}.",
        )
        .unwrap();
        std::fs::create_dir_all(dir.path().join(".hidden")).unwrap();
        std::fs::write(dir.path().join(".hidden/skip.tex"), r"\cite{a}").unwrap();
        let detected_staged_fallback = detect_bibliography_and_csl(
            "latex",
            dir.path(),
            Path::new("main.tex"),
            r"\section{Intro}\input{sections/ch1}",
        );
        assert_eq!(
            detected_staged_fallback.bibliographies,
            vec!["extra.bib".to_string(), "refs.bib".to_string()]
        );
        std::fs::remove_dir_all(dir.path().join("sections")).unwrap();

        // No fallback when neither explicit directive nor citation command is present
        let no_cite_src = r"\section{Intro} Plain text.";
        let detected_none =
            detect_bibliography_and_csl("latex", dir.path(), Path::new("main.tex"), no_cite_src);
        assert!(detected_none.bibliographies.is_empty());

        // Typst fallback matches actual BibTeX keys and ignores @sec:intro / @fig:1
        let typst_no_bib_cite = "= Intro\nSee @sec:intro and @fig:1.";
        let detected_typst_no_match = detect_bibliography_and_csl(
            "typst",
            dir.path(),
            Path::new("main.typ"),
            typst_no_bib_cite,
        );
        assert!(detected_typst_no_match.bibliographies.is_empty());

        let typst_with_key = "= Intro\nSee @sec:intro and @a.";
        let detected_typst_key = detect_bibliography_and_csl(
            "typst",
            dir.path(),
            Path::new("main.typ"),
            typst_with_key,
        );
        assert_eq!(detected_typst_key.bibliographies, vec!["refs.bib".to_string()]);

        // Multiple root CSL files should not be auto-selected unless explicitly referenced
        std::fs::write(dir.path().join("apa.csl"), "<style/>").unwrap();
        let typst_src = r#"
// #bibliography("commented.bib")
#bibliography(("refs.bib", "extra.bib"), style: "apa.csl")
"#;
        let detected_typst =
            detect_bibliography_and_csl("typst", dir.path(), Path::new("main.typ"), typst_src);
        assert_eq!(
            detected_typst.bibliographies,
            vec!["refs.bib".to_string(), "extra.bib".to_string()]
        );
        assert_eq!(detected_typst.csl.as_deref(), Some("apa.csl"));

        let typst_single = r#"#bibliography("refs.bib")"#;
        let detected_typst_single =
            detect_bibliography_and_csl("typst", dir.path(), Path::new("main.typ"), typst_single);
        assert_eq!(
            detected_typst_single.bibliographies,
            vec!["refs.bib".to_string()]
        );
        assert_eq!(detected_typst_single.csl, None);
    }

    #[cfg(unix)]
    fn write_executable_script(path: &Path, body: &str) {
        use std::os::unix::fs::PermissionsExt;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn discovery_precedence_and_unsupported_version_tracking() {
        let root = TempDir::new().unwrap();
        let bundled = root.path().join("bundled").join(PANDOC_EXE);
        let managed_dir = root.path().join("managed");
        let managed_exe = managed_dir.join(PANDOC_EXE);
        let system_dir = root.path().join("sys");
        let system_exe = system_dir.join(PANDOC_EXE);

        write_executable_script(&bundled, r#"echo "pandoc 3.14""#);
        write_executable_script(&managed_exe, r#"echo "pandoc 3.1.2""#);
        write_executable_script(&system_exe, r#"echo "pandoc 3.2.0""#);

        // Bundled > Managed > System
        let status = resolve_pandoc_status_with_paths(
            Some(&bundled),
            &managed_dir,
            std::slice::from_ref(&system_dir),
        )
        .await;
        assert!(status.available);
        assert_eq!(status.source, Some(PandocSource::Bundled));
        assert_eq!(status.version.as_deref(), Some("3.14"));
        assert!(status.managed_installed);
        assert!(status.managed_size_bytes.unwrap_or(0) > 0);
        assert_eq!(status.detected_unsupported_version, None);

        // Unsupported bundled falls through to Managed
        write_executable_script(&bundled, r#"echo "pandoc 2.19.2""#);
        let status = resolve_pandoc_status_with_paths(
            Some(&bundled),
            &managed_dir,
            std::slice::from_ref(&system_dir),
        )
        .await;
        assert!(status.available);
        assert_eq!(status.source, Some(PandocSource::Managed));
        assert_eq!(status.version.as_deref(), Some("3.1.2"));
        assert_eq!(status.detected_unsupported_version, None);

        // Remove managed -> System wins
        std::fs::remove_dir_all(&managed_dir).unwrap();
        let status = resolve_pandoc_status_with_paths(
            Some(&bundled),
            &managed_dir,
            std::slice::from_ref(&system_dir),
        )
        .await;
        assert!(status.available);
        assert_eq!(status.source, Some(PandocSource::System));
        assert_eq!(status.version.as_deref(), Some("3.2.0"));
        assert!(!status.managed_installed);
        assert_eq!(status.managed_size_bytes, None);

        // Only unsupported system candidate -> unavailable with detected_unsupported_version
        write_executable_script(&system_exe, r#"echo "pandoc 2.19.2""#);
        let status = resolve_pandoc_status_with_paths(
            None,
            &managed_dir,
            std::slice::from_ref(&system_dir),
        )
        .await;
        assert!(!status.available);
        assert_eq!(status.source, None);
        assert_eq!(status.detected_unsupported_version.as_deref(), Some("2.19.2"));
    }

    #[cfg(unix)]
    fn build_fake_pandoc_tar_gz(script_body: &str) -> (Vec<u8>, String) {
        let mut tar_buf = Vec::new();
        {
            let gz = GzEncoder::new(&mut tar_buf, Compression::default());
            let mut builder = tar::Builder::new(gz);
            let script = format!("#!/bin/sh\n{script_body}\n");
            let bytes = script.as_bytes();
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder
                .append_data(&mut header, "pandoc-3.14/bin/pandoc", bytes)
                .unwrap();
            let gz = builder.into_inner().unwrap();
            gz.finish().unwrap();
        }
        let digest = format!("{:x}", Sha256::digest(&tar_buf));
        (tar_buf, digest)
    }

    async fn spawn_one_shot_http_server(payload: Vec<u8>) -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://127.0.0.1:{}/pandoc.tar.gz", addr.port());
        let handle = tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut req_buf = [0u8; 2048];
                let _ = stream.read(&mut req_buf).await;
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = stream.write_all(header.as_bytes()).await;
                let _ = stream.write_all(&payload).await;
                let _ = stream.shutdown().await;
            }
        });
        (url, handle)
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn managed_install_verifies_sha256_writes_notices_and_removes_cleanly() {
        let app_data = TempDir::new().unwrap();
        let (tar_bytes, valid_sha) = build_fake_pandoc_tar_gz(r#"echo "pandoc 3.14""#);

        // Checksum mismatch rejects installation
        let (bad_url, bad_srv) = spawn_one_shot_http_server(tar_bytes.clone()).await;
        let bad_spec = PandocInstallSpec {
            version: "3.14".to_string(),
            url: bad_url,
            sha256: "0".repeat(64),
            size_bytes: Some(tar_bytes.len() as u64),
            archive_kind: PandocArchiveKind::TarGz,
        };
        let cancel = AtomicBool::new(false);
        let mut events = Vec::new();
        let err = install_managed_pandoc_from_asset(
            app_data.path(),
            &bad_spec,
            "job-bad",
            &cancel,
            |ev| events.push(ev),
        )
        .await
        .unwrap_err();
        let _ = bad_srv.await;
        assert!(err.starts_with("export.pandoc_checksum_mismatch:"), "err={err}");
        assert!(!managed_pandoc_dir(app_data.path()).exists());

        // Valid install succeeds and writes license, notice, and metadata
        let (ok_url, ok_srv) = spawn_one_shot_http_server(tar_bytes.clone()).await;
        let ok_spec = PandocInstallSpec {
            version: "3.14".to_string(),
            url: ok_url,
            sha256: valid_sha,
            size_bytes: Some(tar_bytes.len() as u64),
            archive_kind: PandocArchiveKind::TarGz,
        };
        events.clear();
        let status = install_managed_pandoc_from_asset(
            app_data.path(),
            &ok_spec,
            "job-ok",
            &cancel,
            |ev| events.push(ev),
        )
        .await
        .unwrap();
        let _ = ok_srv.await;

        assert!(status.available);
        assert_eq!(status.source, Some(PandocSource::Managed));
        assert_eq!(status.version.as_deref(), Some("3.14"));
        assert!(status.managed_installed);

        let managed_dir = managed_pandoc_dir(app_data.path());
        assert!(managed_dir.join(PANDOC_EXE).is_file());
        assert!(managed_dir.join("PANDOC-GPL-2.0.txt").is_file());
        assert!(managed_dir.join("PANDOC-NOTICE.txt").is_file());
        assert!(managed_dir.join("metadata.json").is_file());
        assert!(events.iter().any(|e| e.phase == "downloading"));
        assert!(events.iter().any(|e| e.phase == "verifying"));
        assert!(events.iter().any(|e| e.phase == "extracting"));
        assert_eq!(events.last().map(|e| e.phase.as_str()), Some("ready"));

        // Removal cleans managed directory
        let after_remove = remove_managed_pandoc(app_data.path()).await.unwrap();
        assert!(!managed_dir.exists());
        assert!(!after_remove.managed_installed);
        assert_eq!(after_remove.managed_size_bytes, None);
    }

    #[tokio::test]
    async fn managed_install_verifies_http_download_and_rejects_checksum_mismatch() {
        use std::io::Cursor;
        use zip::write::SimpleFileOptions;

        let app_data = TempDir::new().unwrap();
        let mut zip_bytes = Vec::new();
        {
            let mut zw = zip::ZipWriter::new(Cursor::new(&mut zip_bytes));
            zw.start_file("pandoc-3.14/pandoc.exe", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"MZ-fake-pandoc").unwrap();
            zw.finish().unwrap();
        }

        let (bad_url, bad_srv) = spawn_one_shot_http_server(zip_bytes.clone()).await;
        let bad_spec = PandocInstallSpec {
            version: "3.14".to_string(),
            url: bad_url,
            sha256: "0".repeat(64),
            size_bytes: Some(zip_bytes.len() as u64),
            archive_kind: PandocArchiveKind::Zip,
        };
        let cancel = AtomicBool::new(false);
        let mut events = Vec::new();
        let err = install_managed_pandoc_from_asset(
            app_data.path(),
            &bad_spec,
            "job-zip-bad",
            &cancel,
            |ev| events.push(ev),
        )
        .await
        .unwrap_err();
        let _ = bad_srv.await;

        assert!(
            err.starts_with("export.pandoc_checksum_mismatch:"),
            "err={err}"
        );
        assert!(events.iter().any(|e| e.phase == "downloading"));
        assert!(events.iter().any(|e| e.phase == "verifying"));
        assert!(!managed_pandoc_dir(app_data.path()).exists());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn export_to_docx_stages_overlays_passes_args_and_leaves_project_dir_clean() {
        let workspace = TempDir::new().unwrap();
        let managed_dir = workspace.path().join("managed");
        let project_dir = workspace.path().join("project");
        let out_dir = workspace.path().join("output");
        std::fs::create_dir_all(&project_dir).unwrap();
        std::fs::create_dir_all(&out_dir).unwrap();

        let ref_doc = workspace.path().join("template.docx");
        std::fs::write(&ref_doc, b"fake-ref-docx").unwrap();

        let args_log_latex = workspace.path().join("args-latex.txt");
        let args_log_typst = workspace.path().join("args-typst.txt");
        let staged_main_copy = workspace.path().join("staged-main.txt");

        let pandoc_script = format!(
            r#"
if [ "$1" = "--version" ]; then
  echo "pandoc 3.14"
  exit 0
fi
if [ "$1" = "--print-default-data-file" ]; then
  exit 1
fi
if [ "$2" = "latex" ]; then
  printf '%s\n' "$@" > "{}"
  cp "main.tex" "{}"
else
  printf '%s\n' "$@" > "{}"
fi
printf 'PK\003\004fake-docx-payload' > "__sciencebatch_output.docx"
echo "Warning: test warning line" >&2
exit 0
"#,
            args_log_latex.display(),
            staged_main_copy.display(),
            args_log_typst.display(),
        );
        write_executable_script(&managed_dir.join(PANDOC_EXE), &pandoc_script);

        std::fs::write(project_dir.join("main.tex"), r"\section{On Disk}").unwrap();
        std::fs::write(project_dir.join("refs.bib"), "@article{k, title={K}}").unwrap();
        std::fs::write(project_dir.join("style.csl"), "<style/>").unwrap();
        std::fs::write(project_dir.join(".hidden"), "ignored").unwrap();

        let mut overlays = BTreeMap::new();
        overlays.insert(
            "main.tex".to_string(),
            r"\bibliography{refs}\section{From Overlay}".to_string(),
        );

        let dest_latex = out_dir.join("paper.docx");
        let result_latex = export_to_docx_with_paths(
            None,
            &managed_dir,
            &[],
            DocxExportRequest {
                dest_path: dest_latex.to_string_lossy().to_string(),
                engine: "latex".to_string(),
                project_dir: Some(project_dir.to_string_lossy().to_string()),
                main_file: Some("main.tex".to_string()),
                source_content: Some("ignored because overlay wins".to_string()),
                overlays: Some(overlays),
                reference_doc: Some(ref_doc.to_string_lossy().to_string()),
                visual_profile: None,
                template_assets: None,
            },
        )
        .await
        .unwrap();

        assert_eq!(result_latex.engine, "latex");
        assert_eq!(result_latex.pandoc_version, "3.14");
        assert_eq!(result_latex.pandoc_source, PandocSource::Managed);
        assert_eq!(result_latex.warnings, vec!["Warning: test warning line"]);
        assert!(dest_latex.is_file());
        assert!(std::fs::read(&dest_latex).unwrap().starts_with(b"PK"));

        // Overlay applied in staging without modifying project_dir on disk
        assert_eq!(
            std::fs::read_to_string(&staged_main_copy).unwrap(),
            r"\bibliography{refs}\section{From Overlay}"
        );
        assert_eq!(
            std::fs::read_to_string(project_dir.join("main.tex")).unwrap(),
            r"\section{On Disk}"
        );

        let recorded_latex = std::fs::read_to_string(&args_log_latex).unwrap();
        let latex_lines: Vec<&str> = recorded_latex.lines().collect();
        assert!(latex_lines.contains(&"-f"));
        assert!(latex_lines.contains(&"latex"));
        assert!(latex_lines.contains(&"-t"));
        assert!(latex_lines.contains(&"docx"));
        assert!(latex_lines.contains(&"--citeproc"));
        assert!(latex_lines.contains(&"--bibliography=refs.bib"));
        assert!(latex_lines.contains(&"--csl=style.csl"));
        assert!(latex_lines
            .iter()
            .any(|l| l.starts_with("--reference-doc=")));
        assert!(latex_lines.contains(&"__sciencebatch_output.docx"));
        assert!(latex_lines.contains(&"main.tex"));

        // Typst export without project_dir (scratchpad mode via source_content)
        let dest_typst = out_dir.join("notes.docx");
        let result_typst = export_to_docx_with_paths(
            None,
            &managed_dir,
            &[],
            DocxExportRequest {
                dest_path: dest_typst.to_string_lossy().to_string(),
                engine: "typst".to_string(),
                project_dir: None,
                main_file: None,
                source_content: Some("= Hello Typst".to_string()),
                overlays: None,
                reference_doc: None,
                visual_profile: None,
                template_assets: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(result_typst.engine, "typst");
        assert!(dest_typst.is_file());
        let recorded_typst = std::fs::read_to_string(&args_log_typst).unwrap();
        let typst_lines: Vec<&str> = recorded_typst.lines().collect();
        assert!(typst_lines.contains(&"typst"));
        assert!(typst_lines.contains(&"main.typ"));
        assert!(!typst_lines.contains(&"--citeproc"));

        // Ensure zero intermediate artifacts were written into project_dir
        let project_entries: Vec<String> = std::fs::read_dir(&project_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(project_entries.len(), 4);
        assert!(!project_dir.join("__sciencebatch_output.docx").exists());
    }

    #[test]
    fn extracts_pandoc_from_zip_and_rejects_path_traversal() {
        use std::io::Cursor;
        use zip::write::SimpleFileOptions;

        let dir = TempDir::new().unwrap();
        let good_zip = dir.path().join("good.zip");
        {
            let mut buf = Vec::new();
            let mut zw = zip::ZipWriter::new(Cursor::new(&mut buf));
            zw.start_file("pandoc-3.14/pandoc.exe", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"MZ-fake-pandoc").unwrap();
            zw.finish().unwrap();
            std::fs::write(&good_zip, buf).unwrap();
        }
        let out_exe = dir.path().join("pandoc.exe");
        extract_pandoc_from_zip(&good_zip, &out_exe).unwrap();
        assert_eq!(std::fs::read(&out_exe).unwrap(), b"MZ-fake-pandoc");

        let bad_zip = dir.path().join("bad.zip");
        {
            let mut buf = Vec::new();
            let mut zw = zip::ZipWriter::new(Cursor::new(&mut buf));
            zw.start_file("../evil.exe", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"bad").unwrap();
            zw.finish().unwrap();
            std::fs::write(&bad_zip, buf).unwrap();
        }
        let err = extract_pandoc_from_zip(&bad_zip, &dir.path().join("nope.exe")).unwrap_err();
        assert!(err.starts_with("export.pandoc_unsafe_archive:"), "err={err}");
    }

    #[tokio::test]
    async fn export_and_install_validate_cancellation_and_errors() {
        let dir = TempDir::new().unwrap();
        let cancel = AtomicBool::new(true);
        let spec = PandocInstallSpec {
            version: "3.14".to_string(),
            url: "http://127.0.0.1:9/pandoc.tar.gz".to_string(),
            sha256: "0".repeat(64),
            size_bytes: None,
            archive_kind: PandocArchiveKind::TarGz,
        };
        let err = install_managed_pandoc_from_asset(dir.path(), &spec, "job-cancel", &cancel, |_| {})
            .await
            .unwrap_err();
        assert!(err.starts_with("export.pandoc_cancelled:"), "err={err}");

        let managed_dir = dir.path().join("managed");
        let err = export_to_docx_with_paths(
            None,
            &managed_dir,
            &[],
            DocxExportRequest {
                dest_path: dir.path().join("out.docx").to_string_lossy().to_string(),
                engine: "markdown".to_string(),
                project_dir: None,
                main_file: None,
                source_content: Some("hi".to_string()),
                overlays: None,
                reference_doc: None,
                visual_profile: None,
                template_assets: None,
            },
        )
        .await
        .unwrap_err();
        assert!(err.starts_with("export.invalid_engine:"), "err={err}");

        let err = export_to_docx_with_paths(
            None,
            &managed_dir,
            &[],
            DocxExportRequest {
                dest_path: dir.path().join("out.docx").to_string_lossy().to_string(),
                engine: "latex".to_string(),
                project_dir: None,
                main_file: None,
                source_content: Some("hi".to_string()),
                overlays: None,
                reference_doc: None,
                visual_profile: None,
                template_assets: None,
            },
        )
        .await
        .unwrap_err();
        assert!(err.starts_with("export.pandoc_not_found:"), "err={err}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn latex_exit_64_retries_without_latex_macros_and_formats_clean_errors() {
        let workspace = TempDir::new().unwrap();
        let managed_dir = workspace.path().join("managed");
        let out_dir = workspace.path().join("out");
        std::fs::create_dir_all(&managed_dir).unwrap();
        std::fs::create_dir_all(&out_dir).unwrap();

        let fallback_script = r#"
if [ "$1" = "--version" ]; then
  echo "pandoc 3.14"
  exit 0
fi
if [ "$1" = "--print-default-data-file" ]; then
  exit 1
fi
if [ "$2" = "latex" ]; then
  echo 'Error at "main.tex" (line 10, column 1): unexpected ()' >&2
  exit 64
fi
if [ "$2" = "latex-latex_macros" ]; then
  printf 'PK\003\004fallback-docx' > "__sciencebatch_output.docx"
  exit 0
fi
exit 1
"#;
        write_executable_script(&managed_dir.join(PANDOC_EXE), fallback_script);

        let dest_ok = out_dir.join("fallback.docx");
        let res = export_to_docx_with_paths(
            None,
            &managed_dir,
            &[],
            DocxExportRequest {
                dest_path: dest_ok.to_string_lossy().to_string(),
                engine: "latex".to_string(),
                project_dir: None,
                main_file: None,
                source_content: Some(r"\begin{document}hi\end{document}".to_string()),
                overlays: None,
                reference_doc: None,
                visual_profile: None,
                template_assets: None,
            },
        )
        .await
        .unwrap();
        assert!(dest_ok.is_file());
        assert_eq!(res.warnings, vec![LATEX_MACRO_FALLBACK_WARNING]);

        let always_fail_script = r#"
if [ "$1" = "--version" ]; then
  echo "pandoc 3.14"
  exit 0
fi
if [ "$1" = "--print-default-data-file" ]; then
  exit 1
fi
echo 'Error at "main.tex" (line 1, column 1): syntax failure' >&2
exit 64
"#;
        write_executable_script(&managed_dir.join(PANDOC_EXE), always_fail_script);

        let err = export_to_docx_with_paths(
            None,
            &managed_dir,
            &[],
            DocxExportRequest {
                dest_path: out_dir.join("fail.docx").to_string_lossy().to_string(),
                engine: "latex".to_string(),
                project_dir: None,
                main_file: None,
                source_content: Some("broken".to_string()),
                overlays: None,
                reference_doc: None,
                visual_profile: None,
                template_assets: None,
            },
        )
        .await
        .unwrap_err();
        assert!(
            err.starts_with("export.pandoc_failed: Pandoc exited with status 64: Error at"),
            "err={err}"
        );
        assert!(!err.contains("exit status:"), "err={err}");
    }

    #[test]
    fn stage_template_assets_materializes_missing_starter_files_without_overwriting() {
        let dir = TempDir::new().unwrap();

        // Ignored when None or mismatched engine grant
        stage_template_assets(dir.path(), "latex", None).unwrap();
        stage_template_assets(dir.path(), "latex", Some("starter-typst")).unwrap();
        stage_template_assets(dir.path(), "typst", Some("starter-latex")).unwrap();
        stage_template_assets(dir.path(), "latex", Some("unknown")).unwrap();
        assert!(!dir.path().join("references.bib").exists());
        assert!(!dir.path().join("assets").exists());

        // Pre-existing user files must never be overwritten
        let user_bib = b"@article{custom, title={User Bib}}";
        let user_png = b"USER-PNG-BYTES";
        std::fs::write(dir.path().join("references.bib"), user_bib).unwrap();
        std::fs::create_dir_all(dir.path().join("assets")).unwrap();
        std::fs::write(dir.path().join("assets/sample.png"), user_png).unwrap();

        stage_template_assets(dir.path(), "latex", Some(" starter-latex ")).unwrap();
        assert_eq!(std::fs::read(dir.path().join("references.bib")).unwrap(), user_bib);
        assert_eq!(std::fs::read(dir.path().join("assets/sample.png")).unwrap(), user_png);
        assert_eq!(
            std::fs::read(dir.path().join("assets/sample.gif")).unwrap(),
            crate::compiler::embedded::SAMPLE_GIF
        );

        // Fresh directory for Typst starter grant materializes all 3 starter files
        let typst_dir = TempDir::new().unwrap();
        stage_template_assets(typst_dir.path(), "typst", Some("starter-typst")).unwrap();
        assert_eq!(
            std::fs::read(typst_dir.path().join("references.bib")).unwrap(),
            crate::compiler::embedded::SAMPLE_BIB
        );
        assert_eq!(
            std::fs::read(typst_dir.path().join("assets/sample.png")).unwrap(),
            crate::compiler::embedded::SAMPLE_PNG
        );
        assert_eq!(
            std::fs::read(typst_dir.path().join("assets/sample.gif")).unwrap(),
            crate::compiler::embedded::SAMPLE_GIF
        );
    }

    #[test]
    fn localized_references_title_maps_supported_languages() {
        assert_eq!(localized_references_title("es"), "Referencias");
        assert_eq!(localized_references_title("es-ES"), "Referencias");
        assert_eq!(localized_references_title("FR-fr"), "Références");
        assert_eq!(localized_references_title("de-DE"), "Literatur");
        assert_eq!(localized_references_title("pt_BR"), "Referências");
        assert_eq!(localized_references_title("it-IT"), "Riferimenti");
        assert_eq!(localized_references_title("en-US"), "References");
        assert_eq!(localized_references_title(""), "References");
    }
}
