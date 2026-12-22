<div align="center">

<img src="src/assets/sciencebatch-icon.png" alt="ScienceBatch" width="84" />

# ScienceBatch
### High-Performance, Offline Desktop LaTeX & Typst Editor

[![Version](https://img.shields.io/badge/Release-v0.9.0-0ea5e9?style=flat-square)](https://github.com/maanfitow/ScienceBatch/releases/latest)
[![Tauri v2](https://img.shields.io/badge/Tauri-v2-blue?style=flat-square&logo=tauri)](https://tauri.app/)
[![Rust](https://img.shields.io/badge/Rust-1.88+-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![React](https://img.shields.io/badge/React-18+-61DAFB?style=flat-square&logo=react)](https://react.dev/)
[![TypeScript](https://img.shields.io/badge/TypeScript-5.0+-3178C6?style=flat-square&logo=typescript)](https://www.typescriptlang.org/)
[![License](https://img.shields.io/badge/License-Apache_2.0-blue?style=flat-square)](LICENSE)

*An ultra-fast, local-first desktop alternative to cloud-based LaTeX and Typst editors. Features in-memory VFS compilation with Tectonic and Typst, Monaco Editor with contextual IntelliSense, PDF-guided Word (`.docx`) export via Pandoc 3.14, 1-click GitHub/GitLab OAuth integration, and bilingual English/Spanish UI.*

[Download & Installation](#download--installation) • [Key Features](#key-features) • [Architecture](#system-architecture) • [Roadmap](#roadmap) • [Getting Started](#getting-started) • [License](#license)

---

</div>

## Download & Installation

Prebuilt desktop installers and portable bundles are published on the [GitHub Releases](https://github.com/maanfitow/ScienceBatch/releases/latest) page together with `SHA256SUMS.txt` checksums:

- **Debian / Ubuntu / Linux Mint (x64):**
  - **`.deb` installer:** Lightweight offline-clean system package; optional Pandoc 3.14 setup is available inside the app (*Project Resources → Export Tools*).
  - **`.AppImage` portable:** Self-contained portable binary with **Pandoc 3.14 bundled out of the box** for instant `.docx` export.
- **Windows (x64):**
  - **NSIS `.exe` installer:** Single bilingual (English/Spanish) installer with a language selector, in-place upgrade support, and an optional localized post-install prompt to download and SHA-256-verify Pandoc 3.14 (skipped on silent `/S`, passive `/P`, and updater `/UPDATE` installs).
  - **WiX `.msi` installer:** Standard enterprise/system installer without bundled Pandoc bloat.
  - **Portable `.zip`:** Extract-and-run bundle containing `sciencebatch.exe`, `sciencebatch-cli.exe`, and **Pandoc 3.14** pre-bundled.
- **macOS:** Not currently scheduled (no planned release date at this time).

---

## Key Features

- **In-Memory RAM Compilation (Zero Disk Pollution):** Zero intermediate auxiliary files (`.aux`, `.log`, `.toc`, `.out`) written to your local disk. Powered by an isolated [Tectonic](https://tectonic-typesetting.github.io/) engine and native [Typst](https://typst.app/) compiler in RAM that pipes PDF binary data directly to the frontend.
- **Polyglot Studio (LaTeX & Typst):** Seamlessly switch between LaTeX (Tectonic/XeTeX) and Typst compilation engines with per-engine syntax highlighting, writing ribbon tools (symbols, tables, matrices, Bold/Italic), math numbering, and live diagnostics.
- **PDF-Guided Editable Word (`.docx`) Export via Pandoc 3.14:** Export both LaTeX and Typst projects to `.docx` with isolated reference compilation, zero workspace intermediates, optional SHA-256-verified managed Pandoc 3.14 installation in standard installers (bundled out of the box in portables), and actionable export success toasts (**Open file** & **Show in folder**) across PDF, ZIP, and DOCX exports.
- **Resource-Bounded PDF Preview:** PDF.js worker rendering capped at `DPR <= 2.0` with `IntersectionObserver` lazy page virtualization, scroll and zoom continuity across recompilations, text/annotation layers, and SyncTeX click-to-source navigation. See [PDF preview engineering notes](docs/PDF_PREVIEW.md).
- **Local Git Workflows & 1-Click GitHub / GitLab OAuth (`Remote` Panel):** Inspect diffs, stage/unstage files, switch/create branches, commit, fetch, pull, and push—plus a dedicated **Remote & Accounts** panel in the left Activity Bar with 1-click GitHub (Device Flow) and GitLab (PKCE) sign-in backed by the OS credential store (`keyring`), repository creation/listing/cloning, and system Git Credential Manager / SSH fallback.
- **Bilingual UI (English & Spanish):** Full EN/ES localization across menus, dialogs, structured Rust diagnostics/progress events, editor linter/completions, offline Monaco UI strings, and bilingual starter templates.
- **Selective Offline Resource Management:** Built-in offline support for **IEEEtran**, **ACM (`acmart`)**, **Springer (`llncs`)**, **CurVe CV**, **FontAwesome 5**, **SimpleIcons**, and **Academicons**, plus explicit on-demand TeX package/font bundle preparation and shared cache management in *Dependencies / Project Resources*.
- **Unified Settings, Custom Keymaps & 100% Offline UI Hardening:** Bundled Inter & JetBrains Mono fonts, local Monaco workers, local PDF.js CMaps, strict Tauri CSP, OS font discovery, dark/light themes, and offline-respecting GitHub Release update notifications.
- **Zero-Crash Isolated Worker & On-Demand Execution:** Compilations run in an isolated child subprocess (`sciencebatch --compile-worker`). Desktop compilation is strictly on-demand via the toolbar **Compile** button or `Ctrl + S` / `Cmd + S`. Headless compilation runs only on explicit CLI or MCP compile requests.

---

## System Architecture

```mermaid
flowchart TD
    subgraph Frontend ["Frontend Layer (React + TypeScript + Vite)"]
        UI["Workspace, Activity Bar (Files/Search/Git/Remote/Deps/Outline)"]
        Monaco["Monaco Editor (Custom LaTeX & Typst IntelliSense + Offline NLS)"]
        PdfViewer["PDF.js Worker + Virtualized Canvas Viewer (DPR <= 2.0)"]
        Hotkeys["react-hotkeys-hook (Ctrl + S)"]
    end

    subgraph Tauri_IPC ["Tauri v2 IPC Gateway (Rust Backend)"]
        Command["Tauri Commands (compile, git, git_auth, export, updates)"]
        Events["Progress Events ('compilation-progress', 'git-operation-progress')"]
        Pandoc["Pandoc 3.14 DOCX Pipeline (Managed / Bundled / System PATH)"]
    end

    subgraph Isolated_Worker ["Compiler Worker (Subprocess)"]
        WorkerMain["sciencebatch --compile-worker"]
        TectonicVFS["Tectonic Engine (Virtual Memory VFS) & Typst"]
        CTAN["Selective Offline Resource Cache"]
    end

    Hotkeys -->|Trigger Compilation| Command
    Monaco -->|Source Snapshot| Command
    Command -->|Stdin Stream| WorkerMain
    WorkerMain --> TectonicVFS
    TectonicVFS --> CTAN
    TectonicVFS -->|Stdout Stream: PDF Bytes| Command
    Command -->|IPC Progress Events| Events
    Events -->|Toast Notifications| UI
    Command -->|Uint8Array Binary Stream| PdfViewer
    Command -->|PDF-Guided Export| Pandoc
```

---

## Roadmap

ScienceBatch follows a `0.x.0` pre-`1.0.0` milestone plan (see [Product Roadmap](docs/ROADMAP.md) for full details):

- **`v0.6.0` & `v0.6.1`:** Offline desktop baseline, local Git, EN/ES i18n, settings/keymaps, CLI/MCP/Skills, and PDF preview resource control.
- **`v0.7.0` & `v0.7.1`:** Word (`.docx`) export via Pandoc 3.14, actionable export toasts, finalized branding, left Activity Bar **Remote & Accounts** 1-click GitHub/GitLab OAuth, signed auto-updates (`latest.json`), and `Ctrl+Enter` compile shortcut.
- **`v0.8.0`:** Decoupled `sciencebatch-core` Cargo workspace crate with mobile-safe pure-Rust `typst` default feature and FFI/UniFFI-ready contracts, bilingual Windows NSIS installer with language selector & in-place updates, complete Windows/Linux icon coverage, and `.sig`-free release assets.
- **`v0.9.0` (Current):** Integrated desktop terminal (`portable-pty` + `xterm.js` with WebGL atlas sync) with AI coding assistant setup, document comments & review annotations with MCP comment tools, pure-Rust completion/outline/sourcemap/comments in `sciencebatch-core`, global `AppTooltipLayer` & Compile split-button, and Windows ConPTY/verbatim-path fixes.
- **`v0.10.0`:** Google Drive differential sync (`drive.file` scope) + `ProjectStorageBackend` sandbox abstraction.
- **`v1.0.0`:** Full desktop suite (Linux & Windows) + stable `sciencebatch-core` ecosystem + full QA sign-off.

---

## Tech Stack

| Layer | Technology | Description |
|---|---|---|
| **Native Runtime** | [Tauri v2](https://tauri.app/) | Secure, lightweight desktop shell with strict CSP and OS keyring integration. |
| **TeX & Typst Engines** | [Tectonic](https://tectonic-typesetting.github.io/) & [Typst](https://typst.app/) | Isolated in-memory RAM VFS compilation for LaTeX and native Rust Typst compilation. |
| **Word Export** | [Pandoc 3.14](https://pandoc.org/) | PDF-guided editable `.docx` conversion (optional in installers; bundled in portables). |
| **Frontend Core** | [React 18](https://react.dev/) + [TypeScript](https://www.typescriptlang.org/) + [Vite](https://vitejs.dev/) | Strict-typed modular workspace with EN/ES `i18next` localization. |
| **Code Editor** | [Monaco Editor](https://microsoft.github.io/monaco-editor/) | Local workers and offline NLS with custom LaTeX/Typst completion, linting, and code actions. |
| **PDF Rendering** | [PDF.js](https://mozilla.github.io/pdf.js/) | Worker-based PDF parsing with `DPR <= 2.0` cap and `IntersectionObserver` virtualization. |
| **Layout & UI** | [React Resizable Panels](https://github.com/bvaughn/react-resizable-panels) & [Sonner](https://sonner.emilkowal.ski/) | Resizable split workspace and actionable export/progress toast notifications. |

---

## Getting Started

### Prerequisites

1. **Rust Toolchain:**
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```
2. **Node.js (v22+) & pnpm:**
   ```bash
   npm install -g pnpm
   ```
3. **Linux System Dependencies (Ubuntu / Debian):**
   ```bash
   sudo apt update
   sudo apt install -y libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev libpng-dev libharfbuzz-dev libfontconfig1-dev
   ```

### Installation & Development

```bash
# 1. Clone repository
git clone https://github.com/maanfitow/ScienceBatch.git
cd ScienceBatch

# 2. Install frontend dependencies
pnpm install

# 3. Launch desktop app in development mode
pnpm tauri dev
```

The development and production Tauri hooks build the `sciencebatch-cli` companion binary before starting the app or packaging it. The desktop app still starts through its normal Tauri entry point.

### Automation CLI, MCP, and Skills

The companion CLI compiles LaTeX or Typst projects without opening the desktop app. It uses saved project files, keeps compiler intermediates in memory, runs an isolated worker, and writes a PDF only when the command names an output file:

```sh
sciencebatch-cli compile --project ./paper --main paper.tex --output ./paper.pdf --json
sciencebatch-cli project inspect --project ./paper --json
sciencebatch-cli resources status --json
```

`sciencebatch-cli mcp serve` exposes the same project operations over MCP stdio. Roots default to the launch directory; repeat `--root` to grant more locations. MCP source and workspace mutations require `--allow-write`, and resource downloads require `--allow-resource-download`. The server does not edit an MCP client's global configuration or start the desktop app:

```sh
sciencebatch-cli mcp serve --root ./paper
sciencebatch-cli mcp serve --root ./paper --allow-write --allow-resource-download
```

The app's live workspace is available only through an explicitly selected instance. List instances with `sciencebatch-cli workspace instances --json`; then call `sciencebatch-cli workspace inspect --instance INSTANCE_ID --json`. Additional workspace arguments are passed as a JSON object with `--args`. Dirty buffers and stale document revisions return conflicts.

Eight versioned Skills are provided under [`skills/`](skills/). Package them with `pnpm package:skills` to create `dist/sciencebatch-skills.tar.gz`, which includes the Skills, installer, and automation documentation. Extract that archive and install to a chosen Skills directory:

```sh
tar -xzf dist/sciencebatch-skills.tar.gz -C /tmp
node /tmp/scripts/install-sciencebatch-skills.mjs --destination "$CODEX_HOME/skills"
```

The installer requires an explicit destination and does not change global MCP settings. Full operation, permissions, JSON results, limits, and connection examples are documented in [Automation Interfaces](docs/AUTOMATION.md) and [SPEC-CLI-001](docs/CLI_SPEC.md).

### Production Build

```bash
# Build native standalone desktop installers/bundles
pnpm tauri build
```

---

## Shortcuts & Usage

| Shortcut | Action | Description |
|---|---|---|
| `Ctrl + S` / `Cmd + S` | **Compile Document** | Triggers in-memory LaTeX/Typst compilation and updates PDF canvas. |
| `\` | **Trigger IntelliSense** | Opens autocomplete dropdown for LaTeX commands and snippets. |
| `\ref{` | **Dynamic Label Reference** | Auto-scans document labels and suggests matching anchors. |
| `\cite{` | **Dynamic Citation Reference** | Auto-scans document BibTeX entries and suggests citation keys. |

---

## License

This project is licensed under the **Apache License 2.0** — see the [LICENSE](LICENSE) file for details. Portable `.AppImage` and Windows portable `.zip` distributions bundle Pandoc 3.14 under GPLv2+ with corresponding notices under [`THIRD_PARTY_LICENSES/`](THIRD_PARTY_LICENSES/).
