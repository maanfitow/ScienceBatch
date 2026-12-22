# Changelog

All notable changes to ScienceBatch are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.9.0] - 2026-12-22

### Added
- **Document comments & review annotations:** Added file-anchored comment threads (`CommentsPanel`) and MCP tools (`sciencebatch_comments_list`, `sciencebatch_comments_add`, `sciencebatch_comments_resolve`).
- **Integrated desktop terminal & AI coding assistant setup:** Added an embedded `portable-pty` + `xterm.js` terminal with WebGL atlas synchronization across tabs and `AssistantSetupModal` detection/setup for Antigravity, Claude Code, Codex, OpenCode, Pi, and Grok.
- **Expanded `sciencebatch-core` pure-Rust modules:** Moved completion, hover, macro/BibTeX extraction, document outline, sourcemap lookup, and comments FFI into `sciencebatch-core` with a Tauri IPC bridge.
- **Unified tooltips, Compile split-button & diagnostics states:** Added global portal-based `AppTooltipLayer` replacing native OS tooltips across themes, introduced a Compile split-button with a portaled Compile-on-Save (`Ctrl+S`) dropdown, and refined `Not Compiled` / `Compiling` / `Failed` states in `DiagnosticsView`.
- **Automated Rust target pruning:** Added `scripts/prune-rust-target.mjs` and git hooks to keep local Rust `target/` disk usage bounded.

### Fixed
- **Windows ConPTY, path normalization & test parity:** Fixed the Windows ConPTY exit deadlock in `terminal.rs` using a `terminal-waiter` thread that drops the session (`ClosePseudoConsole`) on child exit, stripped Windows verbatim (`\\?\` / `\\?\UNC\`) path prefixes after `canonicalize` in `assistants.rs` and `terminal.rs`, added `spawn_write_resize_exit_and_kill_lifecycle_on_conpty`, and hardened cross-platform MCP/CLI tests (`automation_mcp.rs`, `scripts/test-automation-cli.mjs`).
- **Linux HarfBuzz interposition safety:** Linked external HarfBuzz on Linux to prevent GTK/Pango/Tectonic ELF symbol interposition crashes.
- **Automation host font allowlist:** Allowed `.t1` and `.otc` system font probes during automation compilation.

## [0.8.0] - 2026-12-13

### Added
- **Decoupled `sciencebatch-core` Cargo workspace crate (`crates/sciencebatch-core`):**
  - Converted the repository into a Cargo workspace (`Cargo.toml` at root with `crates/sciencebatch-core` and `src-tauri`) and extracted pure-Rust compiler (`typst`, `typst_sourcemap`, `synctex`, `embedded`, `starter`, `worker`), `diagnostics`, `fs`, and `types` modules into `sciencebatch-core`.
  - Added explicit feature flags (`typst` as the pure-Rust mobile-safe default, `latex-tectonic` for desktop Tectonic assets/starter bundle, and `worker-subprocess`), pure in-memory `compile_typst_snapshot`, and an FFI/UniFFI-ready `ffi` façade (`core_capabilities`, `compile_project_snapshot`, `compile_project_snapshot_json`, `parse_latex_diagnostics`, `list_project_tree`, `export_project_zip`, `import_project_zip`).
  - Centralized pure-core unit tests in `crates/sciencebatch-core/src/tests.rs` and deduplicated embedded `simpleicons` assets across `sciencebatch-core` and `src-tauri`.
- **Single bilingual Windows NSIS installer with language selector:**
  - Configured `English` and `Spanish` installer languages with `displayLanguageSelector: true` (`MUI_LANGDLL_ALWAYSSHOW`) and full custom NSIS language bundles (`src-tauri/nsis/languages/English.nsh` and `Spanish.nsh`).
  - Localized the optional Pandoc 3.14 post-install prompt in `src-tauri/nsis/hooks.nsh` and guarded interactive language/Pandoc dialogs during silent (`/S`), passive (`/P`), and auto-update (`/UPDATE`) runs.
- **Complete Windows & Linux installer/package icon coverage:**
  - Regenerated `src-tauri/icons/icon.ico` with spec-compliant uncompressed 32-bit DIB BMP frames (`16`–`128px`) plus a `256px` PNG frame, and wired `installerIcon` and `uninstallerIcon` in `src-tauri/tauri.conf.json`.
  - Added non-retina `src-tauri/icons/256x256.png` and included `64x64.png`, `256x256.png`, and `icon.png` (`512x512`) in `bundle.icon` for full Linux `hicolor` theme coverage across `.deb` and `.AppImage`.

### Changed
- **Streamlined NSIS in-place upgrade wizard:** Custom `src-tauri/nsis/installer.nsi` now defaults to updating existing ScienceBatch files in place while preserving user settings and projects when upgrading an existing NSIS installation, rather than prompting to uninstall the previous version first.
- **Cleaner GitHub Releases:** Excluded standalone `.sig` signature files from published GitHub Release assets and `SHA256SUMS.txt` in `.github/workflows/release.yml` while keeping Ed25519 signatures embedded in `latest.json` for signed in-app auto-updates.

## [0.7.1] - 2026-12-13

### Added
- **Signed in-app automatic updates (`tauri-plugin-updater` + `tauri-plugin-process`):**
  - Integrated Ed25519 signature verification against GitHub Releases (`latest.json` generated in CI via `scripts/generate-updater-manifest.mjs`) and user-authorized download, progress bar, installation, and restart controls directly inside `UpdateModal`.
  - Kept release updater artifact signing in `src-tauri/tauri.updater.conf.json` so local/PR builds work without signing keys while tagged releases sign `.exe` (NSIS), `.msi`, and `.AppImage` bundles.
- **Separate compile shortcut and Compile-on-Save toggle:**
  - Changed the default compile shortcut to `Ctrl+Enter` (`Cmd+Enter` on macOS) across the Toolbar, Monaco Editor, and menus, leaving `Ctrl+S` as save-only by default.
  - Added a compact **On save (`Ctrl+S`)** switch directly next to the Compile button (and in Settings), defaulting to disabled.
- **Guided ZIP import workflow:** Added a step-by-step `NewProjectModal` ZIP import view allowing users to confirm or rename the project folder and inspect the final extraction path.

### Changed
- **PDF default zoom:** Initial PDF preview renders now automatically fit the viewer width (`applyAutoFitZoom`) instead of defaulting to a fixed `100%`.
- **Frontend polish & accessibility (`impeccable`):** Removed internal compilation job UUIDs from status pills, prevented toolbar pill wrapping/overflow down to `900px`, fixed active language button contrast on pastel themes, and flattened Welcome Screen card nesting.

### Fixed
- **Single-pass LaTeX dependency resolution & offline cache stability:** Fixed Tectonic `path.outside_project` host font probe handling, reused persistent keep-alive HTTP connections during dependency preparation, prevented infinite dependency refresh loops, and added a **Download & Recompile** recovery action in Diagnostics.
- **Windows workspace tab deduplication & CLI worker shutdown:** Normalized Windows drive-letter casing in file paths (`Main.tex` vs `main.tex`) to prevent duplicate editor tabs, and eliminated a Tokio runtime-drop panic in `sciencebatch-cli` automation workers.

## [0.7.0] - 2026-12-13

### Added
- **PDF-guided editable Word (`.docx`) export via Pandoc 3.14:**
  - Discovery precedence (`Bundled` > `Managed` > system `PATH`, validating Pandoc `>= 3.1.2`).
  - SHA-256-verified managed Pandoc 3.14 installer (`install_managed_pandoc`, `cancel_pandoc_install`, `remove_managed_pandoc`) and **Export Tools** management inside Project Resources and Settings.
  - High-fidelity LaTeX and Typst `.docx` conversion (`export_project_to_docx`) with isolated PDF reference compile, bibliography/CSL support, and RAII staging with zero workspace intermediates.
  - Mandatory Pandoc 3.14 bundling + GPLv2+ license notices (`THIRD_PARTY_LICENSES/`) in portable builds (Linux `.AppImage` and Windows portable `.zip`) and optional Windows NSIS post-install download prompt (`src-tauri/nsis/hooks.nsh`), keeping `.deb` and `.msi` installers at `+0 MB` base bloat.
- **Actionable export success toasts:** Redesigned `ExportSuccessToast` showing filename and recessed output directory path with **Open file** (`open_exported_file`) and **Show in folder** (`reveal_in_file_manager`) actions across PDF, ZIP, and DOCX exports.
- **Left Activity Bar `Remote & Accounts` panel (`RemotePanel.tsx`):**
  - Dedicated Activity Bar tool alongside Files, Search, Git, Dependencies, and Outline.
  - 1-click browser redirect for GitHub Device Flow (auto-copying the device code, opening verification URL once, with separate **Copy code** and **Open** controls) and GitLab OAuth2 PKCE (listening on deterministic loopback `127.0.0.1:47621/callback`), with built-in public desktop Client IDs, OS `keyring` persistence, repository creation/linking, and clickable browser links.
- **Finalized ScienceBatch brand icons:** Replaced placeholder icons across `src-tauri/icons/`, `public/icon.png` favicon, and the `WelcomeScreen` hero logo, upgrading Tauri's embedded X11 runtime icon to `128x128`.
- **Reorganized pre-1.0 roadmap (`docs/ROADMAP.md`):** Scheduled `v0.8.0` (`sciencebatch-core` decoupled workspace crate for a separate Android/Kotlin repository), `v0.9.0` (embedded side-panel agent terminal/MCP hub + inline document comments), and `v0.10.0` (Google Drive differential sync + storage abstraction) ahead of `v1.0.0`.

### Fixed
- **Viewport overflow & missing muted CSS in Git modals:** Constrained `CloneRepositoryModal` height with internal body scrolling (`cloneRepository.css`), added `.git-workflow-muted` styling (`gitWorkflows.css`), collapsed the advanced OAuth Client ID disclosure by default, and added clickable setup links.
- **Windows Git workflow test parity:** Canonicalized temporary repository paths in Rust Git workflow tests (`c47b9b7`) for Windows 8.3 short-path parity.
- **Export & localization hardening:** Complete `en` and `es` localization parity (`2,410` keys across `8` namespaces) and Windows `/select` verbatim path handling in `reveal_in_file_manager`.

### Known Platform Limits
- **macOS / iOS:** Not currently scheduled (no active plans or ETA at this time).
- **Windows native QA:** Post-release interactive verification on Windows hardware remains tracked for WebView2 zoom/PDF virtualization (`0.6.1`), NSIS Pandoc hook + portable `.zip` `.docx` export, and hosted GitHub/GitLab OAuth operations.

## [0.6.1] - 2026-12-04

*(Retagged from `v1.0.0-beta.2`.)*

### Added
- **PDF preview resource control:** Capped `window.devicePixelRatio` at `2.0` in `PdfView.tsx` and `ImageViewerModal.tsx` and added `IntersectionObserver`-based lazy page virtualization with bounded adjacent buffers and off-screen canvas backing-store teardown (`pdfRenderingHelpers.ts`).
- **Starter LaTeX template polish:** Adjusted starter LaTeX tables to fit cleanly within page bounds.

### Fixed
- **Windows release pipeline:** Skipped WiX `.msi` bundling on non-numeric prerelease tags and resolved Windows compiler warnings.

## [0.6.0] - 2026-12-04

*(Retagged from `v1.0.0-beta.1`.)*

### Added
- **100% offline UI hardening & strict Tauri CSP:** Bundled `@fontsource/inter` and `@fontsource/jetbrains-mono`, local Monaco Editor workers, and local PDF.js CMaps under explicit CSP in `tauri.conf.json`.
- **Bilingual English & Spanish localization (`en` / `es`):** Full Layers A–C coverage across React UI, structured Rust IPC progress/error/diagnostic codes, editor linter/completions, offline Monaco NLS, and bilingual starter templates.
- **Unified App Settings, custom keymaps & OS font discovery:** Centralized settings modal, customizable shortcuts, UI zoom controls, and system font listing.
- **GitHub Releases update notifier & multi-OS CI/release workflows:** Offline-respecting Rust backend update check (`updates.rs`) plus GitHub Actions CI and release workflows for Linux (`.deb`, `.AppImage`) and Windows (`.exe`, `.msi`, portable `.zip`).
- **GitHub & GitLab OAuth foundation (`git_auth.rs`):** OS `keyring` session storage, ephemeral loopback credential helper (`sciencebatch-cli --git-credential`), secret redaction, and repository picker/creator UI.
- **Linux production build & native Tauri QA sign-off:** Validated `.deb` and `.AppImage` offline smoke tests, PDF preview zoom continuity, Writing Ribbon, Git push lock handling, and Project Resources progress/cancel/resume/cache pruning on Linux.
- **Core desktop & automation foundation:** Local multi-file LaTeX (Tectonic) and Typst RAM VFS compilation, central workspace tabs, local Git staging/branches/commits/remotes/transfer, headless `sciencebatch-cli`, local stdio MCP server, and 8 versioned Agent Skills.

[0.7.1]: https://github.com/maanfitow/ScienceBatch/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/maanfitow/ScienceBatch/compare/v0.6.1...v0.7.0
[0.6.1]: https://github.com/maanfitow/ScienceBatch/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/maanfitow/ScienceBatch/releases/tag/v0.6.0
