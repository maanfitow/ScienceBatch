use super::{
    build_outline_response, build_outline_tree, find_active_outline_id, parse_document_outline,
    OutlineRequest,
};

#[test]
fn latex_parses_hierarchy_short_args_starred_and_multiline_headings() {
    let tex = [
        r"\part{Foundations}",
        r"\chapter*{Preface}",
        r"\section[Short Intro]{\textbf{Introduction} to \emph{ScienceBatch} \& \texorpdfstring{$E=mc^2$}{E=mc2}}",
        r"\subsection[Multiline]{",
        r"  Nested \textit{Methods} with 100\% \_data\$ \#1",
        r"}",
        r"\subsubsection{Fine Grain}",
        r"\paragraph{Detail Block}",
        r"\subparagraph{Subdetail}",
    ]
    .join("\n");

    let items = parse_document_outline("latex", &tex, "/doc/main.tex", "main.tex");
    assert_eq!(items.len(), 7);

    let summary: Vec<_> = items
        .iter()
        .map(|i| {
            (
                i.title.as_str(),
                i.level,
                i.kind_label.as_deref(),
                i.line,
                i.starred.unwrap_or(false),
                i.raw_command.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            ("Foundations", 0, Some("Part"), 1, false, Some("part")),
            ("Preface", 1, Some("Ch"), 2, true, Some("chapter")),
            (
                "Introduction to ScienceBatch & $E=mc^2$",
                2,
                Some("H1"),
                3,
                false,
                Some("section"),
            ),
            (
                "Nested Methods with 100% _data$ #1",
                3,
                Some("H2"),
                4,
                false,
                Some("subsection"),
            ),
            ("Fine Grain", 4, Some("H3"), 7, false, Some("subsubsection")),
            ("Detail Block", 5, Some("H4"), 8, false, Some("paragraph")),
            ("Subdetail", 6, Some("H5"), 9, false, Some("subparagraph")),
        ]
    );
}

#[test]
fn latex_skips_comments_ignored_blocks_and_macro_definitions() {
    let tex = [
        r"% \section{Commented Out}",
        r"\section{Real Start} % \subsection{Trailing Comment}",
        r"\begin{verbatim}",
        r"\section{Inside Verbatim}",
        r"\end{verbatim}",
        r"\begin{lstlisting}[language=TeX]",
        r"\chapter{Inside Listing}",
        r"\end{lstlisting}",
        r"\begin{comment}",
        r"\section{Inside Comment Env}",
        r"\end{comment}",
        r"\iffalse",
        r"\section{Inside Iffalse}",
        r"\iftrue",
        r"\subsection{Nested If}",
        r"\fi",
        r"\fi",
        r"\newcommand{\mysec}[1]{\section*{#1}}",
        r"\renewcommand*{\section}[1]{\textbf{#1}}",
        r"\providecommand{\helper}[1]{\subsection{#1}}",
        r"\def\customsec#1{\section{#1}}",
        r"\section{Real End with 50\% Gain}",
    ]
    .join("\n");

    let items = parse_document_outline("latex", &tex, "/doc/main.tex", "main.tex");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].title, "Real Start");
    assert_eq!(items[0].line, 2);
    assert_eq!(items[1].title, "Real End with 50% Gain");
    assert_eq!(items[1].line, 22);
}

#[test]
fn latex_captures_labels_inside_heading_or_within_two_non_comment_lines() {
    let tex = [
        r"\section{Inline Label \label{sec:inline}}",
        r"\section{Same Line Label} \label{sec:same}",
        r"\section{Commented Gap}",
        r"% comment 1",
        r"% comment 2",
        r"\label{sec:gap}",
        r"\section{Too Far}",
        r"Line 1 of body",
        r"Line 2 of body",
        r"\label{sec:body}",
        r"\section{Before Next}",
        r"\section{Next Heading} \label{sec:next}",
    ]
    .join("\n");

    let items = parse_document_outline("latex", &tex, "/doc/main.tex", "main.tex");
    assert_eq!(items.len(), 6);
    assert_eq!(items[0].label.as_deref(), Some("sec:inline"));
    assert_eq!(items[0].title, "Inline Label");
    assert_eq!(items[1].label.as_deref(), Some("sec:same"));
    assert_eq!(items[2].label.as_deref(), Some("sec:gap"));
    assert_eq!(items[3].label, None);
    assert_eq!(items[4].label, None);
    assert_eq!(items[5].label.as_deref(), Some("sec:next"));
}

#[test]
fn latex_supports_beamer_frames_and_frametitle() {
    let tex = [
        r"\section{Overview}",
        r"\begin{frame}{Welcome Slide}",
        r"  Hello",
        r"\end{frame}",
        r"\begin{frame}[fragile]{Code \texttt{Demo}}",
        r"  World",
        r"\end{frame}",
        r"\begin{frame}[t]",
        r"  \frametitle{Standalone Frame Title}",
        r"\end{frame}",
    ]
    .join("\n");

    let items = parse_document_outline("latex", &tex, "/doc/slides.tex", "slides.tex");
    assert_eq!(items.len(), 4);
    assert_eq!(items[0].kind_label.as_deref(), Some("H1"));
    assert_eq!(items[1].kind_label.as_deref(), Some("Frame"));
    assert_eq!(items[1].level, 3);
    assert_eq!(items[1].title, "Welcome Slide");
    assert_eq!(items[2].title, "Code Demo");
    assert_eq!(items[3].title, "Standalone Frame Title");
    assert_eq!(items[3].line, 9);

    let tree = build_outline_tree(&items);
    assert_eq!(tree.len(), 1);
    assert_eq!(tree[0].depth, 0);
    assert_eq!(tree[0].children.len(), 3);
    assert_eq!(tree[0].children[0].depth, 1);

    let frames_only = parse_document_outline(
        "latex",
        "\\begin{frame}{Slide 1}\n\\end{frame}\n\\begin{frame}{Slide 2}\n\\end{frame}",
        "/doc/deck.tex",
        "deck.tex",
    );
    let frames_tree = build_outline_tree(&frames_only);
    assert_eq!(frames_tree.len(), 2);
    assert_eq!(frames_tree[0].depth, 0);
    assert_eq!(frames_tree[1].depth, 0);
}

#[test]
fn typst_parses_atx_programmatic_labels_comments_and_raw_blocks() {
    let typst = [
        "// = Commented Heading",
        "/* = Block Comment Heading",
        "   /* == Nested Comment Heading */",
        "   === Still In Comment",
        "*/",
        "```typst",
        "= Raw Fenced Heading",
        "#heading[Raw Programmatic]",
        "```",
        "= *Introduction* to `Typst` // inline comment",
        "== #emph[Methodology] & _Analysis_ <sec:method>",
        "#heading[Programmatic Top] <top-lbl>",
        "#heading(level: 2, numbering: none)[Experiments]",
        "#heading(level: 2, outlined: false)[Table of Contents]",
        "====== Deepest Level",
    ]
    .join("\n");

    let items = parse_document_outline("typst", &typst, "/doc/paper.typ", "paper.typ");
    assert_eq!(items.len(), 5);
    assert_eq!(items[0].title, "Introduction to Typst");
    assert_eq!(items[0].level, 0);
    assert_eq!(items[0].kind_label.as_deref(), Some("H1"));
    assert_eq!(items[0].line, 10);

    assert_eq!(items[1].title, "Methodology & Analysis");
    assert_eq!(items[1].level, 1);
    assert_eq!(items[1].label.as_deref(), Some("sec:method"));
    assert_eq!(items[1].line, 11);

    assert_eq!(items[2].title, "Programmatic Top");
    assert_eq!(items[2].label.as_deref(), Some("top-lbl"));
    assert_eq!(items[2].line, 12);

    assert_eq!(items[3].title, "Experiments");
    assert_eq!(items[3].level, 1);
    assert_eq!(items[3].line, 13);

    assert_eq!(items[4].title, "Deepest Level");
    assert_eq!(items[4].level, 5);
    assert_eq!(items[4].kind_label.as_deref(), Some("H6"));
    assert_eq!(items[4].line, 15);
}

#[test]
fn build_outline_tree_normalizes_depth_and_skipped_levels() {
    let tex = [
        r"\section{Experience}",
        r"\subsubsection{Nested Detail}",
        r"\subsection{Role One}",
        r"\section{Education}",
    ]
    .join("\n");

    let items = parse_document_outline("latex", &tex, "/doc/resume.tex", "resume.tex");
    let tree = build_outline_tree(&items);
    assert_eq!(tree.len(), 2);
    assert_eq!(tree[0].item.title, "Experience");
    assert_eq!(tree[0].depth, 0);
    assert_eq!(tree[0].children.len(), 2);
    assert_eq!(tree[0].children[0].item.title, "Nested Detail");
    assert_eq!(tree[0].children[0].depth, 1);
    assert_eq!(tree[0].children[1].item.title, "Role One");
    assert_eq!(tree[0].children[1].depth, 1);
    assert_eq!(tree[1].item.title, "Education");
    assert_eq!(tree[1].depth, 0);
}

#[test]
fn find_active_outline_id_matches_last_heading_at_or_before_cursor() {
    let tex = [
        "% preamble",
        r"\section{Intro}",
        "text",
        r"\subsection{Motivation}",
        "more text",
        r"\section{Conclusion}",
    ]
    .join("\n");

    let items = parse_document_outline("latex", &tex, "/doc/main.tex", "main.tex");
    assert_eq!(find_active_outline_id(&items, None), None);
    assert_eq!(find_active_outline_id(&items, Some(1)), None);
    assert_eq!(find_active_outline_id(&items, Some(2)), Some(items[0].id.clone()));
    assert_eq!(find_active_outline_id(&items, Some(3)), Some(items[0].id.clone()));
    assert_eq!(find_active_outline_id(&items, Some(4)), Some(items[1].id.clone()));
    assert_eq!(find_active_outline_id(&items, Some(5)), Some(items[1].id.clone()));
    assert_eq!(find_active_outline_id(&items, Some(6)), Some(items[2].id.clone()));
    assert_eq!(find_active_outline_id(&items, Some(100)), Some(items[2].id.clone()));
    assert_eq!(find_active_outline_id(&[], Some(5)), None);
}

#[test]
fn handles_edge_cases_and_unicode_response() {
    let tex = [
        r"\section[Short % comment in short arg",
        r"]{%",
        r"  \textsc{Small} \textrm{Roman} \\ \texorpdfstring{\textbf{Math}}{Plain}",
        r"}",
        r"\begin{frame}[t][fragile]{Multi Option Frame}",
        r"\end{frame}",
        r"\section{Introducción y Evaluación — α}",
    ]
    .join("\n");
    let tex_items = parse_document_outline("latex", &tex, "/doc/edge.tex", "edge.tex");
    assert_eq!(tex_items.len(), 3);
    assert_eq!(tex_items[0].title, "Small Roman Math");
    assert_eq!(tex_items[0].line, 1);
    assert_eq!(tex_items[1].title, "Multi Option Frame");
    assert_eq!(tex_items[1].kind_label.as_deref(), Some("Frame"));
    assert_eq!(tex_items[2].title, "Introducción y Evaluación — α");

    let typst = [
        "= See https://typst.app // trailing comment",
        "#heading(",
        "  level: 3,",
        ")[#strong[Bold] Multiline] <lbl:multi>",
        "#heading(level: 2, body: [Named Body])",
    ]
    .join("\n");
    let resp = build_outline_response(&OutlineRequest {
        engine: "typst".to_string(),
        source: typst,
        file_path: "/doc/edge.typ".to_string(),
        file_name: "edge.typ".to_string(),
        cursor_line: Some(3),
    });
    assert_eq!(resp.items.len(), 3);
    assert_eq!(resp.items[0].title, "See https://typst.app");
    assert_eq!(resp.items[1].title, "Bold Multiline");
    assert_eq!(resp.items[1].level, 2);
    assert_eq!(resp.items[1].label.as_deref(), Some("lbl:multi"));
    assert_eq!(resp.items[1].line, 2);
    assert_eq!(resp.items[2].title, "Named Body");
    assert_eq!(resp.items[2].level, 1);
    assert_eq!(resp.active_id, Some(resp.items[1].id.clone()));
}
