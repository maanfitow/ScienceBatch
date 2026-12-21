pub mod automation;
pub mod commands;
pub mod compiler;
pub mod export;

pub use sciencebatch_core::{comments, completion, diagnostics, ffi, fs, outline, sourcemap, types};

pub use commands::compile::CompilerManager;
pub use compiler::run_compiler_worker;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .setup(|app| {
            use tauri::Manager;
            #[cfg(desktop)]
            app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            let workspace_bridge =
                crate::automation::bridge::WorkspaceBridge::start(app.handle().clone())
                    .map_err(std::io::Error::other)?;
            app.manage(workspace_bridge);
            if let Some(window) = app.get_webview_window("main") {
                let _ = commands::files::set_webview_zoom(window, 1.0);
            }
            Ok(())
        })
        .manage(CompilerManager::new())
        .manage(commands::workspace::WorkspaceCompileJobs::default())
        .manage(commands::terminal::TerminalManager::new())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![
            commands::compile::compile_document,
            commands::compile::compile_latex,
            commands::compile::cancel_compilation,
            commands::compile::save_pdf_to_file,
            commands::completion::editor_complete,
            commands::completion::editor_hover,
            commands::completion::editor_extract_latex_macros,
            commands::completion::editor_extract_bibtex_keys,
            commands::completion::editor_parse_outline,
            commands::workspace::workspace_automation_ready,
            commands::workspace::workspace_automation_reply,
            commands::workspace::workspace_validate_root,
            commands::workspace::acquire_workspace_repository_lock,
            commands::workspace::release_workspace_repository_lock,
            commands::workspace::workspace_apply_disk,
            commands::workspace::workspace_read_disk,
            commands::workspace::workspace_export_pdf,
            commands::workspace::compile_workspace_snapshot,
            commands::workspace::cancel_workspace_compilation,
            commands::resources::resources_workspace_operation,
            commands::resources::cancel_project_resources,
            commands::files::list_project_files,
            commands::files::read_file_content,
            commands::files::existing_file_paths,
            commands::files::read_binary_file,
            commands::files::write_file_content,
            commands::files::create_project_folder,
            commands::files::create_project_file,
            commands::files::create_project_directory,
            commands::files::rename_project_path,
            commands::files::delete_project_path,
            commands::files::duplicate_project_path,
            commands::files::reveal_in_file_manager,
            commands::files::open_exported_file,
            commands::files::import_file_to_project,
            commands::files::validate_recent_paths,
            commands::files::open_external_url,
            commands::files::set_webview_zoom,
            commands::files::reset_webview_zoom,
            commands::settings::load_app_settings,
            commands::settings::save_app_settings,
            commands::settings::get_app_settings_path,
            commands::fonts::list_system_fonts,
            commands::updates::check_for_updates,
            commands::export::import_project_from_zip,
            commands::export::export_project_to_zip,
            commands::export::get_pandoc_status,
            commands::export::install_managed_pandoc,
            commands::export::cancel_pandoc_install,
            commands::export::remove_managed_pandoc,
            commands::export::export_project_to_docx,
            commands::git::get_git_status,
            commands::git::get_git_diff,
            commands::git::initialize_git_repository,
            commands::git::list_git_branches,
            commands::git::switch_git_branch,
            commands::git::stage_git_files,
            commands::git::unstage_git_files,
            commands::git::get_git_repository_info,
            commands::git::set_git_identity,
            commands::git::commit_git_changes,
            commands::git::set_git_remote,
            commands::git::clone_git_repository,
            commands::git::fetch_git_remote,
            commands::git::pull_git_remote,
            commands::git::push_git_remote,
            commands::git_auth::get_git_accounts,
            commands::git_auth::sign_out_git_account,
            commands::git_auth::start_github_device_flow,
            commands::git_auth::poll_github_device_flow,
            commands::git_auth::start_gitlab_pkce_flow,
            commands::git_auth::list_git_provider_repositories,
            commands::git_auth::create_git_provider_repository,
            commands::comments::list_project_comments,
            commands::comments::create_comment_thread,
            commands::comments::reply_comment_thread,
            commands::comments::edit_comment_message,
            commands::comments::set_comment_thread_status,
            commands::comments::delete_comment_thread,
            commands::comments::delete_comment_message,
            commands::comments::reconcile_project_comments,
            commands::comments::get_default_comment_author,
            commands::terminal::terminal_spawn,
            commands::terminal::terminal_write,
            commands::terminal::terminal_resize,
            commands::terminal::terminal_kill,
            commands::terminal::terminal_kill_for_project,
            commands::assistants::assistant_detect_environment,
            commands::assistants::assistant_preview_setup,
            commands::assistants::assistant_apply_setup,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build ScienceBatch application");
    app.run(|app_handle, event| {
        if let tauri::RunEvent::ExitRequested { api, .. } = event {
            use tauri::Manager;

            app_handle
                .state::<commands::terminal::TerminalManager>()
                .kill_all();
            let jobs = app_handle
                .state::<commands::workspace::WorkspaceCompileJobs>()
                .inner()
                .clone();
            let compiler = app_handle.state::<CompilerManager>().inner().clone();
            if jobs.is_shutdown_complete() && compiler.is_shutdown_complete() {
                return;
            }
            api.prevent_exit();
            if jobs.start_shutdown() {
                compiler.start_shutdown();
                let app = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = tokio::join!(jobs.cancel_all_and_wait(), compiler.cancel_and_wait());
                    app.exit(0);
                });
            }
        }
    });
}

#[cfg(test)]
mod tests;
