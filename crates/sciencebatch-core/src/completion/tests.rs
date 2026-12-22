use super::catalog::{latex_commands, latex_environments, typst_completions, typst_symbols};
use super::extract::{extract_bibtex_keys, extract_latex_macros};
use super::snippet::expand_snippet_to_plain;
use super::typst_context::{classify_typst_context, TypstContextKind};
use super::{
    complete_document, hover_document, utf16_len, CompletionRequest, CompletionResponse,
    HoverRequest, HoverResponse, MAX_COMPLETION_SOURCE_BYTES,
};
use crate::ffi::{complete_document_json, hover_document_json};

fn req(engine: &str, source: &str, line: usize, column: usize) -> CompletionRequest {
    CompletionRequest {
        engine: engine.to_string(),
        source: source.to_string(),
        line,
        column,
        project_files: Vec::new(),
        system_fonts: Vec::new(),
        custom_macros: Vec::new(),
        bib_keys: Vec::new(),
    }
}

#[test]
fn embedded_catalogs_match_expected_counts() {
    assert_eq!(latex_commands().len(), 219);
    assert_eq!(latex_environments().len(), 21);
    assert_eq!(typst_completions().len(), 45);
    assert_eq!(typst_symbols().len(), 56);
}

#[test]
fn expand_snippet_handles_nested_choice_bare_and_utf16_offsets() {
    let nested = expand_snippet_to_plain(r"\frac{${1:num}}{${2:${3:den}}}");
    assert_eq!(nested.plain_text, r"\frac{num}{den}");
    assert_eq!(nested.cursor_offset, 6);
    assert_eq!(nested.selection_end_offset, 9);

    let choice = expand_snippet_to_plain("align(${1|center,left,right|})[${2:body}]");
    assert_eq!(choice.plain_text, "align(center)[body]");
    assert_eq!(choice.cursor_offset, 6);
    assert_eq!(choice.selection_end_offset, 12);

    let bare_zero = expand_snippet_to_plain("item$0!");
    assert_eq!(bare_zero.plain_text, "item!");
    assert_eq!(bare_zero.cursor_offset, 4);
    assert_eq!(bare_zero.selection_end_offset, 4);

    // Surrogate pair (🚀 = 2 UTF-16 code units) + accented char (ó = 1 UTF-16 code unit).
    let unicode = expand_snippet_to_plain("🚀 ecuación ${1:fórmula} fin");
    assert_eq!(unicode.plain_text, "🚀 ecuación fórmula fin");
    let expected_start = utf16_len("🚀 ecuación ");
    let expected_end = expected_start + utf16_len("fórmula");
    assert_eq!(unicode.cursor_offset, expected_start);
    assert_eq!(unicode.selection_end_offset, expected_end);
}

#[test]
fn extract_macros_and_bibtex_keys() {
    let cls = r"
        \newcommand{\myCmd}[1]{#1}
        \renewcommand*{\altCmd}{x}
        \providecommand{\provCmd}{y}
        \DeclareMathOperator{\argmax}{arg\,max}
        \DeclareRobustCommand{\robCmd}{z}
        \NewDocumentCommand{\docCmd}{m}{#1}
        \def\rawDef{1}
        \let\rawLet\relax
        \newif\ifdraft
        \newcounter{mycnt}
        \newlength{\mylen}
    ";
    let macros = extract_latex_macros(cls);
    for expected in [
        "myCmd",
        "altCmd",
        "provCmd",
        "argmax",
        "robCmd",
        "docCmd",
        "rawDef",
        "rawLet",
        "ifdraft",
        "drafttrue",
        "draftfalse",
        "mycnt",
        "themycnt",
        "mylen",
    ] {
        assert!(macros.contains(&expected.to_string()), "missing macro {expected}: {macros:?}");
    }

    let bib = r"
        @comment{ignored_comment, title={No}}
        @preamble{{foo}}
        @string{j = {Journal}}
        @article{knuth1984, author={Knuth}}
        @BOOK{lamport1994, author={Lamport}}
        @article{knuth1984, author={Duplicate}}
    ";
    assert_eq!(extract_bibtex_keys(bib), vec!["knuth1984", "lamport1994"]);
}

#[test]
fn typst_context_matches_frontend_lexer_matrix() {
    let at = |source: &str, token: &str, delta: usize| {
        let idx = source.find(token).unwrap() + delta;
        classify_typst_context(source, idx)
    };

    assert_eq!(at("Text $alpha$ text", "alpha", 0), TypstContextKind::MathInline);
    assert_eq!(at("Text $ alpha + beta $ text", "alpha", 0), TypstContextKind::MathDisplay);
    assert_eq!(at("[content [nested]]", "nested", 0), TypstContextKind::Text);
    assert_eq!(at("$x + #sqrt(2) + y$", "#sqrt", 0), TypstContextKind::Blocked);
    assert_eq!(at("Text #strong[styled text] end", "styled", 0), TypstContextKind::Text);
    assert_eq!(at("Text \\$ not math", "not", 0), TypstContextKind::Text);
    assert_eq!(at("Text // $alpha$\n next", "$alpha", 0), TypstContextKind::Blocked);
    assert_eq!(
        at("Text /* outer /* nested */ tail */ end", "nested", 0),
        TypstContextKind::Blocked
    );
    assert_eq!(at("Text \"#alpha $x$\" end", "$x", 0), TypstContextKind::Blocked);
    assert_eq!(at("Text `#alpha $x$` end", "$x", 0), TypstContextKind::Blocked);
    assert_eq!(at("Text ```typ\n#alpha $x$\n``` end", "$x", 0), TypstContextKind::Blocked);
    assert_eq!(at("Text #alpha rest", "#alpha", 2), TypstContextKind::Blocked);
    assert_eq!(at("#let x = 123\nText", "123", 0), TypstContextKind::Blocked);
    assert_eq!(at("#let x = 123\nText", "Text", 0), TypstContextKind::Text);
    assert_eq!(at("#strong(\"x\")[markup]", "x", 0), TypstContextKind::Blocked);
    assert_eq!(at("#strong(\"x\")[markup]", "markup", 0), TypstContextKind::Text);
    assert_eq!(at("#sym.arrow.r text", "arrow", 0), TypstContextKind::Blocked);
    assert_eq!(at("#sym.arrow.r text", "text", 0), TypstContextKind::Text);
    assert_eq!(at("Text [unfinished", "unfinished", 0), TypstContextKind::Blocked);
    assert_eq!(at("Text $$ alpha $$", "alpha", 0), TypstContextKind::Blocked);
    assert_eq!(at("Text <sec:label> rest", "label", 0), TypstContextKind::Blocked);
    assert_eq!(at("See @sec:intro now", "intro", 0), TypstContextKind::Blocked);
    assert_eq!(at("Visit https://example.org/page now", "example", 0), TypstContextKind::Blocked);
    assert_eq!(classify_typst_context("Text $unclosed", 8), TypstContextKind::Blocked);
    assert_eq!(classify_typst_context("$alphabet$", 5), TypstContextKind::Blocked);

    // Accented text before inline math
    let accented = "Ecuación $alpha$ fin";
    assert_eq!(at(accented, "alpha", 0), TypstContextKind::MathInline);
}

#[test]
fn latex_completions_cover_all_contexts_and_utf16_columns() {
    // \ref
    let ref_resp = complete_document(&req(
        "latex",
        "\\label{sec:intro}\n\\label{eq:one}\nSee \\ref{eq",
        3,
        12,
    ));
    assert_eq!(ref_resp.trigger_context, "ref");
    assert_eq!(ref_resp.items.len(), 2);
    assert_eq!(ref_resp.items[0].label, "sec:intro");

    // \cite with comma-separated multi-keys + project bib_keys
    let mut cite_req = req("latex", "@article{inlineKey, title={X}}\n\\cite{knuth, ein", 2, 17);
    cite_req.bib_keys = vec!["knuth".to_string(), "einstein1905".to_string()];
    let cite_resp = complete_document(&cite_req);
    assert_eq!(cite_resp.trigger_context, "cite");
    assert_eq!(cite_resp.items[0].replace_start_col, 14);
    assert_eq!(cite_resp.items[0].replace_end_col, 17);
    let cite_labels: Vec<_> = cite_resp.items.iter().map(|i| i.label.as_str()).collect();
    assert!(cite_labels.contains(&"knuth"));
    assert!(cite_labels.contains(&"einstein1905"));
    assert!(cite_labels.contains(&"inlineKey"));

    // \includegraphics
    let mut img_req = req("latex", "\\includegraphics[width=1cm]{fig", 1, 32);
    img_req.project_files = vec!["fig/a.png".to_string(), "notes.txt".to_string(), "refs.bib".to_string()];
    let img_resp = complete_document(&img_req);
    assert_eq!(img_resp.trigger_context, "image");
    assert_eq!(img_resp.items.len(), 1);
    assert_eq!(img_resp.items[0].insert_text, "fig/a.png");

    // \bibliography strips .bib
    let mut bib_req = req("latex", "\\bibliography{ref", 1, 18);
    bib_req.project_files = vec!["refs.bib".to_string(), "main.tex".to_string()];
    let bib_resp = complete_document(&bib_req);
    assert_eq!(bib_resp.trigger_context, "bibliography");
    assert_eq!(bib_resp.items[0].label, "refs.bib");
    assert_eq!(bib_resp.items[0].insert_text, "refs");

    // \documentclass with local .cls
    let mut cls_req = req("latex", "\\documentclass{my", 1, 18);
    cls_req.project_files = vec!["mythesis.cls".to_string()];
    let cls_resp = complete_document(&cls_req);
    assert_eq!(cls_resp.trigger_context, "cls");
    assert_eq!(cls_resp.items[0].insert_text, "mythesis");

    // \input
    let mut sub_req = req("latex", "\\input{ch", 1, 10);
    sub_req.project_files = vec!["chapters/intro.tex".to_string(), "doc.typ".to_string()];
    let sub_resp = complete_document(&sub_req);
    assert_eq!(sub_resp.trigger_context, "subfile");
    assert_eq!(sub_resp.items[0].insert_text, "chapters/intro.tex");

    // \setmainfont
    let mut font_req = req("latex", "\\setmainfont{Dej", 1, 17);
    font_req.system_fonts = vec!["DejaVu Serif".to_string()];
    let font_resp = complete_document(&font_req);
    assert_eq!(font_resp.trigger_context, "font");
    assert_eq!(font_resp.items[0].label, "DejaVu Serif");

    // \beg ranks environments above non-matching commands + includes custom macros
    let mut cmd_req = req("latex", "\\beg", 1, 5);
    cmd_req.custom_macros = vec!["myCustomMacro".to_string()];
    let cmd_resp = complete_document(&cmd_req);
    assert_eq!(cmd_resp.trigger_context, "command");
    let eq_env = cmd_resp.items.iter().find(|i| i.label == "\\begin{equation}").unwrap();
    assert!(eq_env.sort_text.starts_with("10_env_"));
    assert!(cmd_resp.items.iter().any(|i| i.label == "\\myCustomMacro"));

    // UTF-16 column accuracy on accented prefix
    let utf16_line = "La ecuación \\al";
    let utf16_col = utf16_len(utf16_line) + 1;
    let utf16_resp = complete_document(&req("latex", utf16_line, 1, utf16_col));
    let expected_start = utf16_len("La ecuación ") + 1;
    assert_eq!(utf16_resp.items[0].replace_start_col, expected_start);
    assert_eq!(utf16_resp.items[0].replace_end_col, utf16_col);

    // Hover on command and environment
    let cmd_hover = hover_document(&HoverRequest {
        engine: "latex".to_string(),
        source: "\\textbf{hi}".to_string(),
        line: 1,
        column: 7,
    })
    .unwrap();
    assert_eq!(cmd_hover.subject, "\\textbf");

    let env_hover = hover_document(&HoverRequest {
        engine: "latex".to_string(),
        source: "\\begin{equation}".to_string(),
        line: 1,
        column: 10,
    })
    .unwrap();
    assert_eq!(env_hover.subject, "\\begin{equation}");
}

#[test]
fn typst_completions_cover_symbols_files_refs_bib_and_size_limit() {
    // Math inline symbol
    let math_src = "Text $al$ end";
    let math_resp = complete_document(&req("typst", math_src, 1, 9));
    assert_eq!(math_resp.trigger_context, "symbol");
    assert!(math_resp.items.iter().any(|i| i.label == "alpha" && i.insert_text == "alpha"));

    // Markup #sym.
    let sym_src = "Text #sym.al";
    let sym_resp = complete_document(&req("typst", sym_src, 1, utf16_len(sym_src) + 1));
    assert_eq!(sym_resp.trigger_context, "symbol");
    assert!(sym_resp.items.iter().any(|i| i.label == "#sym.alpha" && i.insert_text == "alpha"));

    // Nested #strong[Text #sym.al]
    let nested_src = "Text #strong[Text #sym.al]";
    let nested_col = nested_src.rfind(']').unwrap() + 1;
    let nested_resp = complete_document(&req("typst", nested_src, 1, nested_col));
    assert_eq!(nested_resp.trigger_context, "symbol");
    assert!(nested_resp.items.iter().any(|i| i.label == "#sym.alpha"));

    // #image, #bibliography, #include, #import, font
    let mut file_req = req("typst", "#image(\"fig", 1, 12);
    file_req.project_files = vec!["fig.svg".to_string(), "refs.bib".to_string(), "lib.typ".to_string()];
    assert_eq!(complete_document(&file_req).items[0].insert_text, "fig.svg");

    let mut bib_req = req("typst", "#bibliography(\"r", 1, 17);
    bib_req.project_files = file_req.project_files.clone();
    assert_eq!(complete_document(&bib_req).items[0].insert_text, "refs.bib");

    let mut imp_req = req("typst", "#import \"l", 1, 11);
    imp_req.project_files = file_req.project_files.clone();
    assert_eq!(complete_document(&imp_req).items[0].insert_text, "lib.typ");

    let mut font_req = req("typst", "#set text(font: \"Dej", 1, 21);
    font_req.system_fonts = vec!["DejaVu Sans".to_string()];
    assert_eq!(complete_document(&font_req).items[0].label, "DejaVu Sans");

    // @ merges <label> and .bib keys
    let mut ref_req = req("typst", "= Intro <sec:intro>\nSee @", 2, 6);
    ref_req.bib_keys = vec!["knuth1984".to_string()];
    let ref_resp = complete_document(&ref_req);
    assert_eq!(ref_resp.trigger_context, "ref");
    assert!(ref_resp
        .items
        .iter()
        .any(|i| i.label == "@sec:intro" && i.detail_i18n_key.as_deref() == Some("completion.typst.refDetail")));
    assert!(ref_resp
        .items
        .iter()
        .any(|i| i.label == "@knuth1984" && i.detail_i18n_key.as_deref() == Some("completion.typst.citeDetail")));

    // #al prioritizes #align
    let hash_resp = complete_document(&req("typst", "#al", 1, 4));
    assert_eq!(hash_resp.trigger_context, "command");
    let align_item = hash_resp.items.iter().find(|i| i.label == "#align").unwrap();
    assert!(align_item.sort_text.starts_with("05_"));

    // Non-# includes markup shortcuts
    let markup_resp = complete_document(&req("typst", "He", 1, 3));
    assert_eq!(markup_resp.trigger_context, "markup");
    assert!(markup_resp.items.iter().any(|i| i.label == "= Heading 1"));

    // >1 MiB guard
    let huge = "a".repeat(MAX_COMPLETION_SOURCE_BYTES + 1);
    assert_eq!(complete_document(&req("typst", &huge, 1, 1)).trigger_context, "too_large");
}

#[test]
fn ffi_completion_and_hover_json_never_panic() {
    let valid_req = serde_json::to_string(&req("latex", "\\ur", 1, 4)).unwrap();
    let resp_json = complete_document_json(&valid_req);
    let resp: CompletionResponse = serde_json::from_str(&resp_json).unwrap();
    assert_eq!(resp.trigger_context, "command");
    assert!(resp.items.iter().any(|i| i.label == "\\url"));

    let invalid_resp: CompletionResponse =
        serde_json::from_str(&complete_document_json("{bad json")).unwrap();
    assert_eq!(invalid_resp.trigger_context, "invalid_request");

    let valid_hover = serde_json::to_string(&HoverRequest {
        engine: "latex".to_string(),
        source: "\\textbf{a}".to_string(),
        line: 1,
        column: 7,
    })
    .unwrap();
    let hover: Option<HoverResponse> = serde_json::from_str(&hover_document_json(&valid_hover)).unwrap();
    assert_eq!(hover.unwrap().subject, "\\textbf");
    assert_eq!(hover_document_json("{bad json"), "null");
}
