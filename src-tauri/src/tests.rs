use std::path::Path;

use crate::compiler::latex::compile_latex_to_pdf;

fn add_explicit_latex_showcase_assets(root: &Path) {
    let assets = root.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(
        assets.join("sample.png"),
        crate::compiler::embedded::SAMPLE_PNG,
    )
    .unwrap();
    std::fs::write(
        root.join("references.bib"),
        b"@article{einstein1905, author={Albert Einstein}, title={On the Electrodynamics of Moving Bodies}, journal={Annalen der Physik}, year={1905}}\n",
    )
    .unwrap();
}

#[test]
fn test_latex_bibtex_with_filesystem_root() {
    let temp_dir = std::env::temp_dir().join(format!(
        "test_latex_bib_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::create_dir_all(&temp_dir);

    let bib_content = r#"@article{einstein1905,
  author = {Albert Einstein},
  title = {Zur Elektrodynamik bewegter Korper},
  journal = {Annalen der Physik},
  volume = {322},
  year = {1905}
}"#;
    let _ = std::fs::write(temp_dir.join("refs.bib"), bib_content);

    let latex_code = r#"\documentclass{article}
\begin{document}
Einstein's 1905 paper \cite{einstein1905}.
\bibliographystyle{plain}
\bibliography{refs}
\end{document}"#;

    let resp = compile_latex_to_pdf(latex_code, temp_dir.to_str(), Some("main.tex"));
    let _ = std::fs::remove_dir_all(&temp_dir);

    assert!(
        resp.success,
        "LaTeX BibTeX compilation failed: {:?}",
        resp.errors.iter().map(|e| &e.message).collect::<Vec<_>>()
    );
    assert!(!resp.pdf_bytes.is_empty(), "PDF bytes should not be empty");
}

#[test]
fn test_latex_multi_file_diagnostics_origin() {
    let temp_dir = std::env::temp_dir().join(format!(
        "test_multifile_diag_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::create_dir_all(&temp_dir);

    let sub_content = r#"Hello from subfile!
\PackageWarning{mysubpkg}{This is a warning inside subfile on input line 2}
"#;
    let _ = std::fs::write(temp_dir.join("sub.tex"), sub_content);

    let main_content = r#"\documentclass{article}
\begin{document}
\input{sub.tex}
\end{document}"#;

    let resp = compile_latex_to_pdf(main_content, temp_dir.to_str(), Some("main.tex"));
    let _ = std::fs::remove_dir_all(&temp_dir);

    assert!(resp.success, "Compilation should succeed");
    assert!(
        !resp.warnings.is_empty(),
        "Should have emitted the subfile warning"
    );
    let warn = resp
        .warnings
        .iter()
        .find(|w| w.message.contains("This is a warning inside subfile"))
        .unwrap();
    assert_eq!(
        warn.file.as_deref(),
        Some("sub.tex"),
        "Warning file must be sub.tex, got: {:?}",
        warn.file
    );
}

#[test]
fn test_default_latex_source_compilation() {
    let latex = r#"\documentclass[12pt,a4paper]{article}
\usepackage{amsmath,amssymb,amsfonts,amsthm}
\usepackage{geometry}
\usepackage{graphicx}
\usepackage{booktabs}
\usepackage{hyperref}
\geometry{margin=2.5cm}
\newtheorem{theorem}{Theorem}[section]
\title{\textbf{ScienceBatch Showcase \& Technical Tutorial}}
\author{Research Group}
\date{\today}
\begin{document}
\maketitle
\begin{abstract}
Test abstract for showcase.
\end{abstract}
\section{Introduction}\label{sec:intro}
Welcome to ScienceBatch.
\subsection{Pipeline}\label{subsec:pipe}
In-memory compilation.
\subsubsection{Worker}\label{subsubsec:work}
Isolated worker.
\section{Equations}\label{sec:math}
\begin{equation}\label{eq:einstein}
E = m c^2
\end{equation}
\begin{align}\label{eq:maxwell}
\nabla \cdot \mathbf{E} &= \frac{\rho}{\varepsilon_0}
\end{align}
\section{Tables}\label{sec:tables}
\begin{table}[htbp]
\centering
\caption{Engines Comparison}\label{tab:benchmarks}
\begin{tabular}{lcr}
\toprule
Metric & LaTeX & Typst \\
\midrule
Speed & Fast & Instant \\
\bottomrule
\end{tabular}
\end{table}
\section{Figures}\label{sec:figures}
\begin{figure}[htbp]
\centering
\includegraphics[width=0.7\textwidth]{assets/sample.png}
\caption{ScienceBatch Architecture}\label{fig:banner}
\end{figure}
\end{document}
"#;

    // Compile in RAM VFS with the fixture's explicit project assets.
    let project = tempfile::tempdir().unwrap();
    add_explicit_latex_showcase_assets(project.path());
    let resp = compile_latex_to_pdf(latex, project.path().to_str(), None);
    assert!(
        resp.success,
        "LaTeX showcase compilation failed: {:?}",
        resp.errors.iter().map(|e| &e.message).collect::<Vec<_>>()
    );
    assert!(!resp.pdf_bytes.is_empty(), "PDF bytes should not be empty");
}

#[test]
fn test_showcase_latex_zero_warnings_compilation() {
    let latex_source = r#"\documentclass[12pt,a4paper]{article}
\usepackage{amsmath,amssymb,amsfonts,amsthm}
\usepackage{geometry}
\usepackage{graphicx}
\usepackage{booktabs}
\usepackage{hyperref}

\geometry{margin=2.5cm}

\title{\textbf{ScienceBatch Showcase \& Technical Tutorial}}
\author{\textbf{ScienceBatch Research Group}}
\date{\today}

\begin{document}
\maketitle

\section{Introduction}
\label{sec:intro}

Single-line equations are declared with the \texttt{equation} environment and cross-referenced with \texttt{\textbackslash eqref\{...\}}, as demonstrated in Einstein's mass-energy equivalence in Eq.~\eqref{eq:einstein}:

\begin{equation}
\label{eq:einstein}
E = m c^2
\end{equation}

\section{Structured Tabular Data}
\label{sec:tables}

Table~\ref{tab:benchmarks} summarizes key metrics:

\begin{table}[htbp]
\centering
\caption{Comparison}
\label{tab:benchmarks}
\begin{tabular}{lcccr}
\toprule
\textbf{Feature} & \textbf{LaTeX} & \textbf{Typst} & \textbf{VFS} & \textbf{Speedup} \\
\midrule
Multi-File & \texttt{\textbackslash input} & \texttt{\#include} & Resolver & Auto \\
\bottomrule
\end{tabular}
\end{table}

\section{Figures}
\label{sec:figures}

\begin{figure}[htbp]
\centering
\includegraphics[width=0.7\textwidth]{assets/sample.png}
\caption{Architecture}
\label{fig:banner}
\end{figure}

\section{Citations}
\label{sec:citations}

Einstein revolutionized physics~\cite{einstein1905}.
References: Section~\ref{sec:intro}, Eq.~\eqref{eq:einstein}, Table~\ref{tab:benchmarks}, Fig.~\ref{fig:banner}.

\bibliographystyle{plain}
\bibliography{references}

\end{document}
"#;

    let project = tempfile::tempdir().unwrap();
    add_explicit_latex_showcase_assets(project.path());
    let resp = compile_latex_to_pdf(latex_source, project.path().to_str(), None);
    assert!(
        resp.success,
        "LaTeX compilation failed: {:?}",
        resp.errors.iter().map(|e| &e.message).collect::<Vec<_>>()
    );
    assert!(
        resp.errors.is_empty(),
        "Expected 0 errors, got: {:?}",
        resp.errors
    );
    let undefined_refs: Vec<_> = resp
        .warnings
        .iter()
        .filter(|w| w.message.to_lowercase().contains("undefined"))
        .collect();
    assert!(
        undefined_refs.is_empty(),
        "Expected no undefined reference warnings, got: {:?}",
        undefined_refs
    );
    assert!(!resp.pdf_bytes.is_empty(), "PDF bytes must not be empty");
}

#[test]
fn test_open_external_url_security_validation() {
    use crate::commands::files::open_external_url;

    // Reject dangerous or unsupported schemes
    assert!(open_external_url("file:///etc/passwd".to_string()).is_err());
    assert!(open_external_url("javascript:alert(1)".to_string()).is_err());
    assert!(open_external_url("bash -c 'echo hacked'".to_string()).is_err());
    assert!(open_external_url("   ".to_string()).is_err());
}

#[tokio::test]
async fn test_compiler_manager_cancellation_and_generation_ids() {
    use crate::commands::compile::CompilerManager;
    use std::sync::atomic::Ordering;

    let manager = CompilerManager::new();
    let (id1, cancel1, guard1) = manager.start_compilation().await.unwrap();
    assert_eq!(id1, 1);
    assert!(!cancel1.load(Ordering::Acquire));

    manager.cancel_active();
    assert!(cancel1.load(Ordering::Acquire));
    drop(guard1);
    manager.cancel_and_wait().await;

    let (id2, cancel2, guard2) = manager.start_compilation().await.unwrap();
    assert_eq!(id2, 2);
    assert!(!cancel2.load(Ordering::Acquire));
    manager.cancel_active();
    assert!(cancel2.load(Ordering::Acquire));
    drop(guard2);
    manager.cancel_and_wait().await;
}

#[test]
fn test_latex_compilation_produces_synctex_source_map() {
    let latex_source = r#"\documentclass{article}
\begin{document}
Hello SyncTeX world.
\end{document}
"#;
    let resp = compile_latex_to_pdf(latex_source, None, Some("main.tex"));
    assert!(
        resp.success,
        "LaTeX compilation failed: {:?}",
        resp.errors.iter().map(|e| &e.message).collect::<Vec<_>>()
    );
    let source_map = resp
        .source_map
        .expect("LaTeX compilation should produce a SyncTeX source map");
    assert!(
        source_map.files.iter().any(|f| f == "main.tex"),
        "Expected source_map.files to contain 'main.tex', got: {:?}",
        source_map.files
    );
    assert!(
        !source_map.pages.is_empty(),
        "Expected source_map.pages to be non-empty"
    );
    assert!(
        !source_map.pages[0].boxes.is_empty(),
        "Expected source_map.pages[0].boxes to be non-empty"
    );
}
