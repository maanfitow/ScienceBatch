use tauri::{command, AppHandle, Emitter, Manager, State};

use crate::commands::workspace::{WorkspaceCompileJobs, WorkspaceJobKind};
use crate::export::pandoc::{
    export_to_docx, install_managed_pandoc as run_install_managed_pandoc,
    remove_managed_pandoc as run_remove_managed_pandoc, resolve_pandoc_status, DocxExportRequest,
    DocxExportResult, PandocStatus, PANDOC_INSTALL_PROGRESS_EVENT,
};
use crate::fs::archive::{
    export_project_to_zip as fs_export_zip,
    import_project_from_zip as fs_import_zip,
};

#[command]
pub async fn export_project_to_zip(
    dest_path: String,
    project_dir: Option<String>,
    source_content: Option<String>,
    engine: Option<String>,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        fs_export_zip(
            &dest_path,
            project_dir.as_deref(),
            source_content.as_deref(),
            engine.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("export.task_failed: {e}"))?
}

#[command]
pub async fn import_project_from_zip(
    zip_path: String,
    parent_dir: String,
    project_name: Option<String>,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        fs_import_zip(&zip_path, &parent_dir, project_name.as_deref())
    })
    .await
    .map_err(|e| format!("export.task_failed: {e}"))?
}

fn app_local_data_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map_err(|e| format!("export.app_dir_unavailable: Failed to resolve local data directory: {e}"))
}

#[command]
pub async fn get_pandoc_status(app: AppHandle) -> Result<PandocStatus, String> {
    let local_data_dir = app_local_data_dir(&app)?;
    Ok(resolve_pandoc_status(&local_data_dir).await)
}

#[command]
pub async fn install_managed_pandoc(
    app: AppHandle,
    jobs: State<'_, WorkspaceCompileJobs>,
    job_id: String,
) -> Result<PandocStatus, String> {
    let trimmed_job_id = job_id.trim();
    if trimmed_job_id.is_empty() || trimmed_job_id.len() > 128 {
        return Err("export.invalid_job_id: Pandoc install job identifier is invalid.".to_string());
    }
    let local_data_dir = app_local_data_dir(&app)?;
    let (cancellation, _job_guard) = jobs.register(trimmed_job_id, WorkspaceJobKind::Resource)?;
    run_install_managed_pandoc(&local_data_dir, trimmed_job_id, &cancellation, |progress| {
        let _ = app.emit(PANDOC_INSTALL_PROGRESS_EVENT, progress);
    })
    .await
}

#[command]
pub async fn cancel_pandoc_install(
    jobs: State<'_, WorkspaceCompileJobs>,
    job_id: String,
) -> Result<bool, String> {
    let trimmed_job_id = job_id.trim();
    if trimmed_job_id.is_empty() {
        return Ok(false);
    }
    jobs.cancel_and_wait(trimmed_job_id).await
}

#[command]
pub async fn remove_managed_pandoc(app: AppHandle) -> Result<PandocStatus, String> {
    let local_data_dir = app_local_data_dir(&app)?;
    run_remove_managed_pandoc(&local_data_dir).await
}

#[command]
pub async fn export_project_to_docx(
    app: AppHandle,
    request: DocxExportRequest,
) -> Result<DocxExportResult, String> {
    let local_data_dir = app_local_data_dir(&app)?;
    export_to_docx(&local_data_dir, request).await
}
