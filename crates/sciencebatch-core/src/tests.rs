use std::path::Path;

use crate::diagnostics::latex_parser::prepare_latex_source;
use crate::diagnostics::suggestions::get_smart_suggestion;
use crate::ffi::{
    compile_project_snapshot_json, core_capabilities, core_capabilities_json, CoreCompileRequest,
    CoreProjectFile,
};
use crate::fs::archive::{export_project_to_zip, import_project_from_zip};
use crate::fs::project::validate_recent_paths;
use crate::types::CompileResponse;

#[cfg(feature = "typst")]
#[test]
fn test_compile_typst_with_fonts() {
    use crate::compiler::typst::compile_typst_to_pdf;

    #[cfg(target_os = "windows")]
    let system_font = "Segoe UI";
    #[cfg(target_os = "macos")]
    let system_font = "Helvetica Neue";
    #[cfg(target_os = "linux")]
    let system_font = "DejaVu Sans";
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    let system_font = "Libertinus Serif";

    let typst_code = format!(
        r#"
    #set page(paper: "a4")
    #set text(font: ("{system_font}", "Libertinus Serif"), size: 11pt)
    = Test Document
    Testing Typst compilation with system font discovery.
    $ E = m c^2 $
    "#
    );
    let resp = compile_typst_to_pdf(&typst_code, None, None);
    assert!(
        resp.success,
        "Typst compilation failed: {:?}",
        resp.errors.iter().map(|e| &e.message).collect::<Vec<_>>()
    );
    assert!(!resp.pdf_bytes.is_empty(), "PDF bytes should not be empty");
}

#[cfg(feature = "typst")]
#[test]
fn test_unknown_font_diagnostic_suggestion() {
    use crate::compiler::typst::compile_typst_to_pdf;

    let typst_code = r#"
    #set text(font: "Roboto")
    Hello world
    "#;
    let resp = compile_typst_to_pdf(typst_code, None, None);
    if !resp.success {
        let error = resp
            .errors
            .iter()
            .find(|e| e.message.contains("unknown font family"));
        assert!(error.is_some());
        let err_item = error.unwrap();
        let suggestion = err_item.suggestion.as_ref().unwrap();
        #[cfg(target_os = "linux")]
        {
            assert!(suggestion.contains("sudo apt install fonts-roboto"));
            assert!(suggestion.contains("Font 'roboto' is not installed"));
        }
        #[cfg(target_os = "windows")]
        assert!(suggestion.contains("Font 'roboto' was not found on your Windows system"));
        #[cfg(target_os = "macos")]
        assert!(suggestion.contains("Font 'roboto' was not found on macOS"));
        assert!(suggestion.contains("Libertinus Serif"));
    }
}

#[cfg(feature = "typst")]
#[test]
fn test_equation_numbering_diagnostic_suggestion() {
    use crate::compiler::typst::compile_typst_to_pdf;

    let typst_code = r#"
    $ E = m c^2 $ <eq:energy>
    According to @eq:energy, energy equals mass times c squared.
    "#;
    let resp = compile_typst_to_pdf(typst_code, None, None);
    assert!(!resp.success);
    let error = resp.errors.iter().find(|e| {
        e.message
            .contains("cannot reference equation without numbering")
    });
    assert!(error.is_some());
    let suggestion = error.unwrap().suggestion.as_ref().unwrap();
    assert!(suggestion.contains("set math.equation(numbering: \"(1)\")"));
}

#[cfg(feature = "typst")]
#[test]
fn test_typst_bibtex_multi_file() {
    use crate::compiler::typst::compile_typst_to_pdf;

    let temp_dir = std::env::temp_dir().join(format!(
        "test_typst_bib_{}",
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

    let typst_code = r#"
    According to Einstein @einstein1905, physics was revolutionized.
    #bibliography("refs.bib")
    "#;

    let resp = compile_typst_to_pdf(typst_code, temp_dir.to_str(), Some("main.typ"));
    let _ = std::fs::remove_dir_all(&temp_dir);

    assert!(
        resp.success,
        "Typst BibTeX compilation failed: {:?}",
        resp.errors.iter().map(|e| &e.message).collect::<Vec<_>>()
    );
    assert!(!resp.pdf_bytes.is_empty(), "PDF bytes should not be empty");
}

#[test]
fn test_option_clash_smart_suggestion() {
    let msg = "! LaTeX Error: Option clash for package xcolor.";
    let suggestion = get_smart_suggestion(msg);
    assert!(suggestion.is_some());
    let tip = suggestion.unwrap();
    assert!(tip.contains("xcolor"));
    assert!(tip.contains("\\PassOptionsToPackage"));
}

#[test]
fn test_missing_asset_smart_suggestion() {
    let msg = "! Unable to load picture or PDF file 'figures_pdf/carview.pdf'.";
    let suggestion = get_smart_suggestion(msg);
    assert!(suggestion.is_some());
    let tip = suggestion.unwrap();
    assert!(tip.contains("figures_pdf/carview.pdf"));
}

#[test]
fn test_missing_simpleicons_smart_suggestion() {
    let msg = "! LaTeX Error: File `simpleicons.sty' not found.";
    let suggestion = get_smart_suggestion(msg);
    assert!(suggestion.is_some());
    let tip = suggestion.unwrap();
    assert!(tip.contains("simpleicons.sty"));
}

#[test]
fn test_missing_package_smart_suggestion() {
    let msg = "! LaTeX Error: File `tabularray.sty' not found.";
    let suggestion = get_smart_suggestion(msg);
    assert!(suggestion.is_some());
    let tip = suggestion.unwrap();
    assert!(tip.contains("tabularray.sty"));
}

#[test]
fn test_missing_class_smart_suggestion() {
    let msg = "! LaTeX Error: File `customreport.cls' not found.";
    let suggestion = get_smart_suggestion(msg);
    assert!(suggestion.is_some());
    let tip = suggestion.unwrap();
    assert!(tip.contains("customreport.cls"));
}

#[test]
fn test_missing_font_smart_suggestion() {
    let msg = "! Package fontspec Error: The font \"CustomFont-Bold\" cannot be found.";
    let suggestion = get_smart_suggestion(msg);
    assert!(suggestion.is_some());
    let tip = suggestion.unwrap();
    assert!(tip.contains("CustomFont-Bold"));
    assert!(tip.contains("XeTeX"));
}

#[test]
fn test_undefined_environment_smart_suggestion() {
    let msg = "! LaTeX Error: Environment customblock undefined.";
    let suggestion = get_smart_suggestion(msg);
    assert!(suggestion.is_some());
    let tip = suggestion.unwrap();
    assert!(tip.contains("customblock"));
    assert!(tip.contains("\\begin{customblock}"));
}

#[test]
fn test_undefined_reference_smart_suggestion() {
    let msg = "LaTeX Warning: Reference `sec:experiments' on page 3 undefined on input line 55.";
    let suggestion = get_smart_suggestion(msg);
    assert!(suggestion.is_some());
    let tip = suggestion.unwrap();
    assert!(tip.contains("sec:experiments"));
    assert!(tip.contains("\\label{sec:experiments}"));
}

#[test]
fn test_undefined_citation_smart_suggestion() {
    let msg = "LaTeX Warning: Citation `vaswani2017' on page 2 undefined on input line 40.";
    let suggestion = get_smart_suggestion(msg);
    assert!(suggestion.is_some());
    let tip = suggestion.unwrap();
    assert!(tip.contains("vaswani2017"));
    assert!(tip.contains(".bib"));
}

#[test]
fn test_mismatched_environment_smart_suggestion() {
    let msg = "! LaTeX Error: \\begin{itemize} on input line 10 ended by \\end{enumerate}.";
    let suggestion = get_smart_suggestion(msg);
    assert!(suggestion.is_some());
    let tip = suggestion.unwrap();
    assert!(tip.contains("itemize"));
    assert!(tip.contains("enumerate"));
}

#[test]
fn test_prepare_latex_source_biblatex_backend() {
    let raw = r#"\documentclass{article}
\usepackage{biblatex}
\begin{document}
Test
\end{document}"#;
    let (processed, prepended, _) = prepare_latex_source(raw);
    assert!(processed.contains("\\PassOptionsToPackage{backend=bibtex}{biblatex}"));
    assert_eq!(prepended, 2); // 1 tracing guard line + 1 pass options line
}

#[test]
fn test_float_specifier_smart_suggestion() {
    let msg = "LaTeX Warning: `h' float specifier changed to `ht'.";
    let suggestion = get_smart_suggestion(msg);
    assert!(suggestion.is_some());
    let tip = suggestion.unwrap();
    assert!(tip.contains("htbp"));
}

#[test]
fn test_prepare_latex_source_xcolor_and_font() {
    let raw = r#"\documentclass[conference]{IEEEtran}
\usepackage{tikz}
\usepackage[dvipsnames]{xcolor}
\begin{document}
Hello World
\end{document}
"#;
    let (processed, prepended, inserted) = prepare_latex_source(raw);
    assert!(processed.contains("\\PassOptionsToPackage{dvipsnames}{xcolor}\n"));
    assert!(processed.contains("\\usepackage[T1]{fontenc}\n"));
    assert_eq!(prepended, 2); // 1 tracing guard line + 1 pass options line
    assert_eq!(inserted, 1);
}

#[cfg(feature = "latex-tectonic")]
#[test]
fn test_embedded_package_simpleicons_files() {
    use crate::compiler::embedded::get_embedded_package_file;

    assert!(get_embedded_package_file("simpleicons.sty").is_some());
    assert!(get_embedded_package_file("simpleiconsglyphs-xeluatex.tex").is_some());
    assert!(get_embedded_package_file("SimpleIcons.otf").is_some());
    assert!(get_embedded_package_file("simpleicons.otf").is_some());
}

#[test]
fn test_import_project_from_zip() {
    let Ok(zip_path) = std::env::var("SCIENCEBATCH_TEST_ZIP_PATH") else {
        return;
    };
    if !Path::new(&zip_path).exists() {
        return;
    }
    let temp_parent = std::env::temp_dir().join(format!(
        "test_zip_import_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::create_dir_all(&temp_parent);

    let res = import_project_from_zip(
        &zip_path,
        temp_parent.to_str().unwrap(),
        Some("MyImportedTest"),
    );

    assert!(res.is_ok(), "Import failed: {:?}", res.err());
    let imported_dir = res.unwrap();
    let path = Path::new(&imported_dir);
    assert!(
        path.join("main.tex").exists(),
        "main.tex missing from imported project"
    );
    assert!(
        path.join(".sciencebatch.json").exists(),
        ".sciencebatch.json missing from imported project"
    );

    let config_str = std::fs::read_to_string(path.join(".sciencebatch.json")).unwrap();
    assert!(config_str.contains("\"engine\": \"latex\""));
    assert!(config_str.contains("\"mainFile\": \"main.tex\""));

    let _ = std::fs::remove_dir_all(&temp_parent);
}

#[test]
fn test_export_project_to_zip() {
    let temp_dir = std::env::temp_dir().join(format!(
        "test_zip_export_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::create_dir_all(&temp_dir);
    let _ = std::fs::write(
        temp_dir.join("main.tex"),
        "\\documentclass{article}\n\\begin{document}Hello\\end{document}",
    );
    let _ = std::fs::write(temp_dir.join(".sciencebatch.json"), "{\"name\":\"Test\"}");

    let dest_zip = temp_dir.join("export.zip");
    let res = export_project_to_zip(
        dest_zip.to_str().unwrap(),
        Some(temp_dir.to_str().unwrap()),
        None,
        Some("latex"),
    );

    assert!(res.is_ok(), "Export to zip failed: {:?}", res.err());
    assert!(dest_zip.exists(), "Target zip was not created");

    // Verify entries inside the zip
    let zip_file = std::fs::File::open(&dest_zip).unwrap();
    let mut archive = zip::ZipArchive::new(zip_file).unwrap();
    let mut file_names = Vec::new();
    for i in 0..archive.len() {
        file_names.push(archive.by_index(i).unwrap().name().to_string());
    }
    assert!(file_names.contains(&"main.tex".to_string()));
    assert!(
        !file_names.contains(&".sciencebatch.json".to_string()),
        ".sciencebatch.json must never be included in exported ZIP"
    );
    // Ensure the zip file itself wasn't recursively included
    assert!(!file_names.contains(&"export.zip".to_string()));

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_usepackage_before_documentclass_suggestion() {
    let msg = "! LaTeX Error: \\usepackage before \\documentclass.";
    let suggestion = get_smart_suggestion(msg);
    assert!(suggestion.is_some());
    let tip = suggestion.unwrap();
    assert!(tip.contains("preamble"));
    assert!(tip.contains("\\documentclass"));
}

#[test]
fn test_validate_recent_paths() {
    let current_dir = std::env::current_dir()
        .unwrap()
        .to_string_lossy()
        .to_string();
    let fake_dir = "/path/that/definitely/does/not/exist/99999".to_string();
    let valid = validate_recent_paths(vec![current_dir.clone(), fake_dir]);
    assert_eq!(valid, vec![current_dir]);
}

#[cfg(feature = "typst")]
#[test]
fn test_default_typst_source_compilation() {
    use crate::compiler::typst::compile_typst_to_pdf;

    let typst = r#"#set page(paper: "a4", margin: (x: 2.5cm, y: 2.5cm))
#set text(font: ("Libertinus Serif", "New Computer Modern"), size: 11pt, lang: "en")
#set math.equation(numbering: "(1)")
#set heading(numbering: "1.1")

#align(center)[
  #text(20pt, weight: "bold")[ScienceBatch Showcase & Technical Tutorial] \
  #text(10pt, style: "italic")[Research Group]
]

= Introduction <sec:intro>
Typst typesetting.

== Pipeline <subsec:pipe>
In-memory compilation.

=== Worker <subsubsec:work>
Isolated worker.

= Equations <sec:math>
$ E = m c^2 $ <eq:einstein>

$ mat(x'; y') = mat(cos theta, -sin theta; sin theta, cos theta) mat(x; y) $ <eq:rotation>

= Tables <sec:tables>
#figure(
  table(
    columns: (auto, auto),
    [*Metric*], [*Speed*],
    [LaTeX], [Fast],
    [Typst], [Instant],
  ),
  caption: [Engines Comparison],
) <tab:benchmarks>

= Figures <sec:figures>
#figure(
  image("assets/sample.png", width: 70%),
  caption: [ScienceBatch Architecture],
) <fig:banner>

#figure(
  image("assets/sample.gif", width: 25%),
  caption: [Dynamic Live Pulse Asset],
) <fig:anim>
"#;

    // Compile in RAM VFS without project dir
    let resp = compile_typst_to_pdf(typst, None, None);
    assert!(
        resp.success,
        "Typst showcase compilation failed: {:?}",
        resp.errors.iter().map(|e| &e.message).collect::<Vec<_>>()
    );
    assert!(!resp.pdf_bytes.is_empty(), "PDF bytes should not be empty");
}

#[cfg(feature = "typst")]
#[test]
fn test_showcase_typst_zero_errors_compilation() {
    use crate::compiler::typst::compile_typst_to_pdf;

    let typst_source = r##"#set page(paper: "a4", margin: (x: 2.5cm, y: 2.5cm))
#set text(font: ("Libertinus Serif", "New Computer Modern"), size: 11pt, lang: "en")
#set par(justify: true)
#set math.equation(numbering: "(1)")
#set heading(numbering: "1.1")

#align(center)[
  #text(20pt, weight: "bold")[ScienceBatch Showcase & Technical Tutorial] \
  #v(0.4em)
  #text(12pt, fill: rgb("#2563eb"), weight: "medium")[Native Dual Studio: Tectonic LaTeX & Rust Typst] \
  #v(0.3em)
  #text(10pt, style: "italic")[ScienceBatch Research Group — Department of Computer Science and Applied Mathematics]
]

#v(1em)

#rect(width: 100%, stroke: 0.5pt + rgb("#cbd5e1"), radius: 4pt, fill: rgb("#f8fafc"), inset: 12pt)[
  #text(weight: "bold", fill: rgb("#0f172a"))[Abstract] \
  #v(0.3em)
  This document serves as both an interactive test suite and an architectural tutorial for *ScienceBatch*. Powered by the _Tectonic_ XeTeX in-memory engine and Rust-native _Typst_, ScienceBatch executes 100% offline typesetting directly in RAM VFS without disk pollution. This showcase demonstrates section hierarchies (H1--H3), single and multi-line equations, matrix algebra, formal theorems, publication-grade tables, graphics, dynamic assets, code listings, and automated BibTeX citations.
]

#v(1em)

= Introduction & System Architecture <sec:intro>
Typst is a next-generation markup-based typesetting system designed in Rust. It combines the mathematical expressiveness of LaTeX with concise, intuitive syntax and ultra-fast in-memory compilation (< 50 ms).

== Compilation Pipeline <subsec:pipeline>
In *ScienceBatch*, compilation is triggered on-demand via the global keyboard shortcut `Ctrl + S` (or `Cmd + S` on macOS) or the *Compile* button in the primary toolbar. Rather than writing intermediate auxiliary files to disk, ScienceBatch compiles source directly in RAM and renders PDF pages on hardware-accelerated canvas elements.

=== Isolated Worker Subprocess <subsubsec:worker>
To prevent malformed markup from freezing the application UI, compilation is executed in an isolated child worker subprocess communicating via asynchronous IPC pipes.

= Mathematical Physics & Advanced Equations <sec:math>
Mathematical expressions are written naturally using dollar delimiters. Inline equations include Euler's identity $e^(i pi) + 1 = 0$, Gaussian integrals $integral_(-oo)^oo e^(-x^2) dif x = sqrt(pi)$, and the fundamental limit $lim_(x -> 0) (sin x) / x = 1$.

== Numbered Display Equations <subsec:equations>
Display equations with automated numbering and labels are declared with dollar signs and label tags:

$ E = m c^2 $ <eq:einstein>

== Aligned Multi-Line Field Equations <subsec:maxwell>
Electrodynamic field equations illustrate multi-line systems with individual cross-references:

$ nabla dot bold(E) = rho / epsilon_0 $ <eq:maxwell-gauss>
$ nabla times bold(E) = - (partial bold(B)) / (partial t) $ <eq:maxwell-faraday>
$ nabla dot bold(B) = 0 $ <eq:maxwell-mag>
$ nabla times bold(B) = mu_0 bold(J) + mu_0 epsilon_0 (partial bold(E)) / (partial t) $ <eq:maxwell-ampere>

== Linear Algebra & Coordinate Rotations <subsec:algebra>
Planar coordinate transformations and linear operators are declared using matrix syntax:

$ mat(x'; y') = mat(cos theta, -sin theta; sin theta, cos theta) mat(x; y) $ <eq:rotation>

== Formal Theorems & Proofs <subsec:theorems>
Academic callout blocks and theorems are rendered cleanly:

#rect(width: 100%, stroke: 0.5pt + rgb("#3b82f6"), radius: 4pt, fill: rgb("#eff6ff"), inset: 10pt)[
  #text(weight: "bold", fill: rgb("#1d4ed8"))[Theorem 1 (Fundamental Theorem of Calculus)] \
  Let $f: [a, b] -> RR$ be a continuous real-valued function, and let $F$ be an antiderivative of $f$ on $[a, b]$. Then:
  $ integral_a^b f(x) dif x = F(b) - F(a) $ <eq:ftc>
]

= Structured Tabular Data & Benchmarks <sec:tables>
Typst allows constructing clean, publication-ready tabular data declaratively with cell-level customization:

#figure(
  table(
    columns: (auto, auto, auto, auto, 1fr),
    fill: (col, row) => if row == 0 { rgb("#3b82f6").lighten(85%) } else if calc.odd(row) { rgb("#f8fafc") } else { none },
    stroke: 0.5pt + rgb("#cbd5e1"),
    [*Feature*], [*LaTeX (Tectonic)*], [*Typst (Rust)*], [*ScienceBatch VFS*], [*Speedup*],
    [Compilation Engine], [XeTeX RAM VFS], [Native Rust Engine], [Zero Disk I/O], [10x],
    [Cold Start Latency], [< 1.2 s], [< 0.05 s], [In-Memory Bundle], [Instant],
    [Mathematical Syntax], [TeX Macro System], [Modern Declarative], [Unified Preview], [Dynamic],
    [Graphics Support], [PNG, JPEG, PDF], [PNG, SVG, GIF], [Base64 Inlined], [Seamless],
    [Multi-File Resolver], [`\input`, `\include`], [`#include`], [Relative Resolver], [Automatic],
  ),
  caption: [Comprehensive comparison between typesetting engines in ScienceBatch.],
) <tab:benchmarks>

= Graphics, Figures, and Multimedia Assets <sec:figures>
Figures with captions and automatic numbering are declared using the `#figure` function:

#figure(
  image("assets/sample.png", width: 70%),
  caption: [ScienceBatch Studio: high-performance desktop typesetting architecture and dual engine pipeline.],
) <fig:banner>

== Dynamic Multimedia & Web Export <subsec:multimedia>
In desktop PDF documents, Typst captures the visual asset directly into vector/raster PDF streams. When exporting to standalone HTML documents, animated assets such as `assets/sample.gif` are embedded as base64 data URIs and animate live in web browsers:

#figure(
  image("assets/sample.gif", width: 25%),
  caption: [Live dynamic pulse asset. Renders animated in HTML export and file viewer, static first frame in PDF.],
) <fig:anim>

= Source Code Listings <sec:code>
Source code snippets are formatted with raw code blocks:

```rust
// Typst in-memory compilation through native typst-embed
let project = typst_embed::Project::builder("main.typ")
    .source_file("main.typ", typst_source)
    .build()?;
```

= Lists and Feature Highlights <sec:lists>
Features are structured using nested unordered and ordered lists:
- *Zero Configuration Setup:*
  + Embedded TeX package bundle handles core packages automatically.
  + Automatic BibTeX and font discovery.
- *Multi-Target Document Export:*
  - Standalone HTML with KaTeX and responsive CSS tables.
  - GitHub Flavored Markdown (GFM) with preserved math and clean headers.

= Citations and Bibliographic References <sec:citations>
Citations link directly to the project's `references.bib` file. Relativistic physics was revolutionized by Einstein @einstein1905.
Cross-referencing ties the paper together: @sec:math formulates @eq:einstein, @sec:tables details @tab:benchmarks, and @sec:figures showcases @fig:banner and @fig:anim.

#bibliography("references.bib")
"##;

    let resp = compile_typst_to_pdf(typst_source, None, None);
    assert!(
        resp.success,
        "Typst compilation failed: {:?}",
        resp.errors.iter().map(|e| &e.message).collect::<Vec<_>>()
    );
    assert!(
        resp.errors.is_empty(),
        "Expected 0 errors, got: {:?}",
        resp.errors
    );
    assert!(!resp.pdf_bytes.is_empty(), "PDF bytes must not be empty");
}

#[cfg(feature = "typst")]
#[test]
fn test_compile_typst_snapshot_in_memory() {
    use crate::compiler::typst::compile_typst_snapshot;
    use std::collections::BTreeMap;

    let mut files = BTreeMap::new();
    files.insert(
        "main.typ".to_string(),
        br#"#set page(paper: "a4")
#include "sections/intro.typ"
"#
        .to_vec(),
    );
    files.insert(
        "sections/intro.typ".to_string(),
        br#"= Snapshot Heading
Pure in-memory multi-file compilation without host disk reads.
"#
        .to_vec(),
    );

    let resp = compile_typst_snapshot("main.typ", &files);
    assert!(
        resp.success,
        "In-memory Typst snapshot compilation failed: {:?}",
        resp.errors.iter().map(|e| &e.message).collect::<Vec<_>>()
    );
    assert!(!resp.pdf_bytes.is_empty(), "PDF bytes must not be empty");
    let source_map = resp
        .source_map
        .expect("Typst snapshot compilation should produce PdfSourceMap");
    assert!(!source_map.pages.is_empty());
}

#[cfg(feature = "typst")]
#[test]
fn test_ffi_compile_typst_snapshot_json() {
    let request = CoreCompileRequest {
        engine: "typst".to_string(),
        main_file: "main.typ".to_string(),
        files: vec![CoreProjectFile {
            path: "main.typ".to_string(),
            bytes: b"= FFI Snapshot\nHello from JSON snapshot.".to_vec(),
        }],
    };
    let req_json = serde_json::to_string(&request).unwrap();
    let resp_json = compile_project_snapshot_json(&req_json);
    let resp: CompileResponse = serde_json::from_str(&resp_json).unwrap();
    assert!(resp.success, "FFI snapshot compilation failed: {:?}", resp.errors);
    assert!(!resp.pdf_bytes.is_empty());
}

#[test]
fn test_ffi_capabilities_and_invalid_json_error() {
    let caps = core_capabilities();
    assert_eq!(caps.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(caps.typst, cfg!(feature = "typst"));
    assert_eq!(caps.latex_tectonic, cfg!(feature = "latex-tectonic"));
    assert_eq!(caps.worker_subprocess, cfg!(feature = "worker-subprocess"));
    assert!(caps.completion);
    assert!(caps.comments);
    assert!(caps.sourcemap);
    assert!(caps.outline);

    let caps_json = core_capabilities_json();
    let decoded: serde_json::Value = serde_json::from_str(&caps_json).unwrap();
    assert_eq!(decoded["version"], env!("CARGO_PKG_VERSION"));

    let err_json = compile_project_snapshot_json("{not valid json");
    let err_resp: CompileResponse = serde_json::from_str(&err_json).unwrap();
    assert!(!err_resp.success);
    assert!(!err_resp.errors.is_empty());
}

#[test]
fn test_ffi_comments_sourcemap_and_outline_json_roundtrips() {
    use crate::comments::{CommentAuthorKind, CommentThread, CommentThreadStatus, CommentsStore};
    use crate::ffi::{
        create_comment_thread_json, delete_comment_message_json, delete_comment_thread_json,
        edit_comment_message_json, find_pdf_locations_json, find_source_location_json,
        list_project_comments_json, parse_document_outline_json, reconcile_project_comments_json,
        rename_comment_file_paths_json, reply_comment_thread_json, set_comment_thread_status_json,
        FfiResult,
    };
    use crate::outline::OutlineResponse;
    use crate::sourcemap::{PdfTargetBox, SourceHit};
    use crate::types::{PdfSourceBox, PdfSourceMap, PdfSourcePage};

    // Package A: Comments CRUD + reconcile + rename + invalid JSON safety
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_string_lossy().to_string();
    std::fs::write(dir.path().join("main.tex"), "line 1\nTarget quote\nline 3\n").unwrap();

    let invalid_res: FfiResult<CommentsStore> =
        serde_json::from_str(&list_project_comments_json("{bad")).unwrap();
    assert!(!invalid_res.ok);
    assert!(invalid_res.error.unwrap().contains("comments.invalid_request"));

    let created_json = create_comment_thread_json(
        &serde_json::json!({
            "projectRoot": root,
            "input": {
                "filePath": "main.tex",
                "startLine": 2,
                "quote": "Target quote",
                "author": "Reviewer",
                "authorKind": "user",
                "body": "Initial note"
            }
        })
        .to_string(),
    );
    let created: FfiResult<CommentThread> = serde_json::from_str(&created_json).unwrap();
    assert!(created.ok, "{:?}", created.error);
    let thread = created.data.unwrap();
    let first_msg_id = thread.messages[0].id.clone();

    let replied: FfiResult<CommentThread> = serde_json::from_str(&reply_comment_thread_json(
        &serde_json::json!({
            "projectRoot": root,
            "threadId": thread.id,
            "author": "Author",
            "authorKind": CommentAuthorKind::Agent,
            "body": "Reply text"
        })
        .to_string(),
    ))
    .unwrap();
    assert!(replied.ok);
    let reply_id = replied.data.unwrap().messages[1].id.clone();

    let edited: FfiResult<CommentThread> = serde_json::from_str(&edit_comment_message_json(
        &serde_json::json!({
            "projectRoot": root,
            "threadId": thread.id,
            "messageId": first_msg_id,
            "body": "Updated note"
        })
        .to_string(),
    ))
    .unwrap();
    assert_eq!(edited.data.unwrap().messages[0].body, "Updated note");

    let resolved: FfiResult<CommentThread> = serde_json::from_str(&set_comment_thread_status_json(
        &serde_json::json!({
            "projectRoot": root,
            "threadId": thread.id,
            "status": CommentThreadStatus::Resolved
        })
        .to_string(),
    ))
    .unwrap();
    assert_eq!(resolved.data.unwrap().status, CommentThreadStatus::Resolved);

    let reconciled: FfiResult<Vec<CommentThread>> =
        serde_json::from_str(&reconcile_project_comments_json(
            &serde_json::json!({
                "projectRoot": root,
                "filePath": "main.tex",
                "content": "line 1\ninserted\nTarget quote\nline 3\n",
                "persist": true
            })
            .to_string(),
        ))
        .unwrap();
    assert_eq!(reconciled.data.unwrap()[0].anchor.start_line, 3);

    let renamed: FfiResult<usize> = serde_json::from_str(&rename_comment_file_paths_json(
        &serde_json::json!({
            "projectRoot": root,
            "oldPath": "main.tex",
            "newPath": "chapters/main.tex"
        })
        .to_string(),
    ))
    .unwrap();
    assert_eq!(renamed.data, Some(1));

    let del_msg: FfiResult<Option<CommentThread>> =
        serde_json::from_str(&delete_comment_message_json(
            &serde_json::json!({
                "projectRoot": root,
                "threadId": thread.id,
                "messageId": reply_id
            })
            .to_string(),
        ))
        .unwrap();
    assert_eq!(del_msg.data.unwrap().unwrap().messages.len(), 1);

    let del_thread: FfiResult<()> = serde_json::from_str(&delete_comment_thread_json(
        &serde_json::json!({
            "projectRoot": root,
            "threadId": thread.id
        })
        .to_string(),
    ))
    .unwrap();
    assert!(del_thread.ok);

    // Package B: Sourcemap bidirectional FFI JSON
    let map = PdfSourceMap {
        files: vec!["main.typ".to_string()],
        pages: vec![PdfSourcePage {
            page: 1,
            width_pt: 595.0,
            height_pt: 842.0,
            boxes: vec![PdfSourceBox {
                x: 10.0,
                y: 20.0,
                w: 100.0,
                h: 20.0,
                file_idx: 0,
                line: 7,
                column: Some(3),
                level: 0,
            }],
        }],
    };
    let hit: Option<SourceHit> = serde_json::from_str(&find_source_location_json(
        &serde_json::json!({
            "sourceMap": map,
            "pageNum": 1,
            "xPt": 25.0,
            "yPt": 25.0
        })
        .to_string(),
    ))
    .unwrap();
    assert_eq!(hit.unwrap().line, 7);
    assert_eq!(find_source_location_json("{bad"), "null");

    let boxes: Vec<PdfTargetBox> = serde_json::from_str(&find_pdf_locations_json(
        &serde_json::json!({
            "sourceMap": map,
            "file": "main.typ",
            "line": 7
        })
        .to_string(),
    ))
    .unwrap();
    assert_eq!(boxes.len(), 1);
    assert_eq!(find_pdf_locations_json("{bad"), "[]");

    // Package C: Outline FFI JSON
    let outline_resp: OutlineResponse = serde_json::from_str(&parse_document_outline_json(
        &serde_json::json!({
            "engine": "typst",
            "source": "= Intro\n== Details\n",
            "filePath": "main.typ",
            "fileName": "main.typ",
            "cursorLine": 2
        })
        .to_string(),
    ))
    .unwrap();
    assert_eq!(outline_resp.items.len(), 2);
    assert_eq!(outline_resp.tree.len(), 1);
    assert_eq!(outline_resp.active_id, Some(outline_resp.items[1].id.clone()));

    let invalid_outline: OutlineResponse =
        serde_json::from_str(&parse_document_outline_json("{bad")).unwrap();
    assert!(invalid_outline.items.is_empty());
}

#[test]
fn test_comments_empty_project_read_creates_no_directory() {
    use crate::comments::{load_comments, list_comments, COMMENTS_DIR_NAME};

    let project = tempfile::tempdir().unwrap();
    let store = load_comments(project.path()).unwrap();
    assert_eq!(store.schema_version, 1);
    assert!(store.threads.is_empty());
    assert!(
        !project.path().join(COMMENTS_DIR_NAME).exists(),
        ".sciencebatch/ must not be created on read"
    );

    let listed = list_comments(project.path(), None, None).unwrap();
    assert!(listed.threads.is_empty());
    assert!(!project.path().join(COMMENTS_DIR_NAME).exists());
}

#[test]
fn test_comments_path_normalization_and_traversal_rejection() {
    use crate::comments::normalize_comment_file_path;

    assert_eq!(
        normalize_comment_file_path(r".\chapters\intro.tex").unwrap(),
        "chapters/intro.tex"
    );
    assert_eq!(
        normalize_comment_file_path("./main.tex").unwrap(),
        "main.tex"
    );

    for bad in [
        "",
        "   ",
        ".",
        "./",
        "/etc/passwd",
        "\\Windows\\System32",
        "C:\\paper\\main.tex",
        "../secret.tex",
        "chapters/../../secret.tex",
        "chapters/a\0b.tex",
    ] {
        let err = normalize_comment_file_path(bad).unwrap_err();
        assert!(
            err.starts_with("comments.invalid_path:"),
            "expected comments.invalid_path for {bad:?}, got {err}"
        );
    }
}

#[cfg(unix)]
#[test]
fn test_comments_rejects_symlink_storage() {
    use crate::comments::{load_comments, save_comments, CommentsStore, COMMENTS_DIR_NAME, COMMENTS_FILE_NAME};

    let project = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), project.path().join(COMMENTS_DIR_NAME)).unwrap();

    let err = load_comments(project.path()).unwrap_err();
    assert!(err.starts_with("comments.invalid_path:"), "got {err}");

    let project2 = tempfile::tempdir().unwrap();
    std::fs::create_dir(project2.path().join(COMMENTS_DIR_NAME)).unwrap();
    std::fs::write(outside.path().join("target.json"), "{}").unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("target.json"),
        project2.path().join(COMMENTS_DIR_NAME).join(COMMENTS_FILE_NAME),
    )
    .unwrap();
    let err2 = save_comments(project2.path(), &CommentsStore::default()).unwrap_err();
    assert!(err2.starts_with("comments.invalid_path:"), "got {err2}");
}

#[test]
fn test_comments_full_crud_and_last_message_cleanup() {
    use crate::comments::{
        add_comment_thread, delete_comment_message, delete_comment_thread, edit_comment_message,
        list_comments, reply_comment_thread, set_comment_thread_status, CommentAuthorKind,
        CommentThreadStatus, CreateCommentThreadInput, COMMENTS_DIR_NAME, COMMENTS_RELATIVE_PATH,
    };

    let project = tempfile::tempdir().unwrap();
    std::fs::write(
        project.path().join("main.tex"),
        "Line 1\nLine 2\nTarget line 3\nLine 4\n",
    )
    .unwrap();

    let created = add_comment_thread(
        project.path(),
        CreateCommentThreadInput {
            file_path: "./main.tex".into(),
            start_line: 3,
            end_line: Some(3),
            start_column: None,
            end_column: None,
            quote: None,
            content_override: None,
            author: "Reviewer".into(),
            author_kind: CommentAuthorKind::User,
            body: "Clarify this claim.".into(),
        },
    )
    .unwrap();
    assert_eq!(created.file_path, "main.tex");
    assert_eq!(created.status, CommentThreadStatus::Open);
    assert_eq!(created.anchor.quote, "Target line 3");
    assert_eq!(created.anchor.context_before, "Line 1\nLine 2");
    assert_eq!(created.anchor.context_after, "Line 4");
    assert!(created.created_at.ends_with('Z'));
    assert!(project.path().join(COMMENTS_RELATIVE_PATH).exists());

    let replied = reply_comment_thread(
        project.path(),
        &created.id,
        "AI Assistant",
        CommentAuthorKind::Agent,
        "Added citation.",
    )
    .unwrap();
    assert_eq!(replied.messages.len(), 2);
    let reply_id = replied.messages[1].id.clone();

    let edited = edit_comment_message(
        project.path(),
        &created.id,
        &reply_id,
        "Added Einstein (1905) citation.",
    )
    .unwrap();
    assert_eq!(edited.messages[1].body, "Added Einstein (1905) citation.");
    assert!(edited.messages[1].updated_at.is_some());

    let resolved =
        set_comment_thread_status(project.path(), &created.id, CommentThreadStatus::Resolved)
            .unwrap();
    assert_eq!(resolved.status, CommentThreadStatus::Resolved);

    let open_only = list_comments(project.path(), Some("main.tex"), Some(CommentThreadStatus::Open)).unwrap();
    assert!(open_only.threads.is_empty());

    let resolved_only =
        list_comments(project.path(), Some("main.tex"), Some(CommentThreadStatus::Resolved))
            .unwrap();
    assert_eq!(resolved_only.threads.len(), 1);

    // Delete reply -> thread remains with 1 message.
    let remaining = delete_comment_message(project.path(), &created.id, &reply_id).unwrap();
    assert!(remaining.is_some());
    assert_eq!(remaining.unwrap().messages.len(), 1);

    // Delete last message -> thread is removed and empty .sciencebatch/ is cleaned up.
    let first_msg_id = created.messages[0].id.clone();
    let after_last = delete_comment_message(project.path(), &created.id, &first_msg_id).unwrap();
    assert!(after_last.is_none());
    assert!(!project.path().join(COMMENTS_RELATIVE_PATH).exists());
    assert!(!project.path().join(COMMENTS_DIR_NAME).exists());

    // Create another and delete via delete_comment_thread.
    let created2 = add_comment_thread(
        project.path(),
        CreateCommentThreadInput {
            file_path: "main.tex".into(),
            start_line: 1,
            end_line: None,
            start_column: None,
            end_column: None,
            quote: None,
            content_override: None,
            author: "Reviewer".into(),
            author_kind: CommentAuthorKind::User,
            body: "Second note".into(),
        },
    )
    .unwrap();
    delete_comment_thread(project.path(), &created2.id).unwrap();
    assert!(!project.path().join(COMMENTS_DIR_NAME).exists());
}

#[test]
fn test_comments_anchor_reconciliation_cases() {
    use crate::comments::{
        capture_anchor_from_content, reconcile_thread_anchor, CommentAnchor,
    };

    // 1. Empty quote clamping + empty file detached handling.
    let mut empty_quote_anchor = CommentAnchor {
        start_line: 10,
        end_line: 12,
        start_column: None,
        end_column: None,
        quote: "   ".into(),
        context_before: String::new(),
        context_after: String::new(),
        detached: false,
    };
    reconcile_thread_anchor(&mut empty_quote_anchor, "a\nb\nc\n");
    assert_eq!(empty_quote_anchor.start_line, 3);
    assert_eq!(empty_quote_anchor.end_line, 3);
    assert!(!empty_quote_anchor.detached);

    reconcile_thread_anchor(&mut empty_quote_anchor, "");
    assert!(empty_quote_anchor.detached);
    assert_eq!(empty_quote_anchor.start_line, 1);

    // 2. Exact span match stays put.
    let initial_doc = "intro\nalpha\ntarget line\nomega\noutro\n";
    let mut anchor = capture_anchor_from_content(initial_doc, 3, Some(3), None, None, None).unwrap();
    assert!(!reconcile_thread_anchor(&mut anchor, initial_doc));
    assert_eq!((anchor.start_line, anchor.end_line, anchor.detached), (3, 3, false));

    // 3. Duplicate quote lines scored by surrounding context + distance tie-break.
    let dup_doc = "\
intro
other
changed line
target line
other2
prep1
intro
alpha
target line
omega
outro
intro
alpha
target line
omega
outro
";
    // Moving from line 3: line 4 has no matching context (score 0),
    // line 9 and line 14 both match context_before ("intro\nalpha", +2) and context_after ("omega\noutro", +2),
    // and line 9 is closer to 3 than line 14.
    assert!(reconcile_thread_anchor(&mut anchor, dup_doc));
    assert_eq!((anchor.start_line, anchor.end_line, anchor.detached), (9, 9, false));

    // 4. Context-only bracket fallback when quoted text was rewritten (<= 20 lines between contexts).
    let bracket_doc = "intro\nalpha\nrewritten line A\nrewritten line B\nomega\noutro\n";
    let mut bracket_anchor = capture_anchor_from_content(
        "intro\nalpha\nold target\nomega\noutro\n",
        3,
        Some(3),
        None,
        None,
        None,
    )
    .unwrap();
    assert!(reconcile_thread_anchor(&mut bracket_anchor, bracket_doc));
    assert_eq!(
        (bracket_anchor.start_line, bracket_anchor.end_line, bracket_anchor.detached),
        (3, 4, false)
    );

    // 5. Orphaned fallback sets detached = true and clamps lines without dropping.
    let mut orphan_anchor = capture_anchor_from_content(
        "ctx1\nctx2\nvanished\nctx3\nctx4\n",
        3,
        Some(3),
        None,
        None,
        None,
    )
    .unwrap();
    assert!(reconcile_thread_anchor(&mut orphan_anchor, "only one line\n"));
    assert_eq!(
        (orphan_anchor.start_line, orphan_anchor.end_line, orphan_anchor.detached),
        (1, 1, true)
    );
}

#[test]
fn test_comments_rename_file_paths_for_file_and_directory_prefix() {
    use crate::comments::{
        add_comment_thread, list_comments, rename_comment_file_paths, CommentAuthorKind,
        CreateCommentThreadInput,
    };

    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join("chapters/sub")).unwrap();
    std::fs::write(project.path().join("chapters/intro.tex"), "hello\n").unwrap();
    std::fs::write(project.path().join("chapters/sub/part.tex"), "world\n").unwrap();
    std::fs::write(project.path().join("chapters_extra.tex"), "stay\n").unwrap();

    add_comment_thread(
        project.path(),
        CreateCommentThreadInput {
            file_path: "chapters/intro.tex".into(),
            start_line: 1,
            end_line: None,
            start_column: None,
            end_column: None,
            quote: None,
            content_override: None,
            author: "User".into(),
            author_kind: CommentAuthorKind::User,
            body: "Intro note".into(),
        },
    )
    .unwrap();
    add_comment_thread(
        project.path(),
        CreateCommentThreadInput {
            file_path: "chapters/sub/part.tex".into(),
            start_line: 1,
            end_line: None,
            start_column: None,
            end_column: None,
            quote: None,
            content_override: None,
            author: "User".into(),
            author_kind: CommentAuthorKind::User,
            body: "Sub note".into(),
        },
    )
    .unwrap();
    add_comment_thread(
        project.path(),
        CreateCommentThreadInput {
            file_path: "chapters_extra.tex".into(),
            start_line: 1,
            end_line: None,
            start_column: None,
            end_column: None,
            quote: None,
            content_override: None,
            author: "User".into(),
            author_kind: CommentAuthorKind::User,
            body: "Unrelated note".into(),
        },
    )
    .unwrap();

    // Rename single file.
    let updated_single =
        rename_comment_file_paths(project.path(), "chapters/intro.tex", "chapters/overview.tex")
            .unwrap();
    assert_eq!(updated_single, 1);

    // Rename directory prefix (must not touch chapters_extra.tex).
    let updated_dir =
        rename_comment_file_paths(project.path(), "chapters", "sections").unwrap();
    assert_eq!(updated_dir, 2);

    let all = list_comments(project.path(), None, None).unwrap();
    let paths: Vec<_> = all.threads.iter().map(|t| t.file_path.as_str()).collect();
    assert_eq!(
        paths,
        vec![
            "chapters_extra.tex",
            "sections/overview.tex",
            "sections/sub/part.tex",
        ]
    );
}
