import latexCommandsJson from '../../crates/sciencebatch-core/data/latex_commands.json' with { type: 'json' };
import latexEnvironmentsJson from '../../crates/sciencebatch-core/data/latex_environments.json' with { type: 'json' };

export interface LatexSymbol {
  name: string;
  insertText: string;
  detail: string;
  documentation: string;
}

export interface LatexEnvironment {
  name: string;
  snippet: string;
  detail: string;
  documentation: string;
}

export const LATEX_COMMANDS: LatexSymbol[] = latexCommandsJson as LatexSymbol[];

export const LATEX_ENVIRONMENTS: LatexEnvironment[] = latexEnvironmentsJson as LatexEnvironment[];

export const DEFAULT_LATEX_SOURCE = `\\documentclass[12pt,a4paper]{article}

% Core mathematical and typography packages
\\usepackage{amsmath,amssymb,amsfonts,amsthm}
\\usepackage{geometry}
\\usepackage{graphicx}
\\usepackage{booktabs}
\\usepackage{hyperref}

\\geometry{margin=2.5cm}

% Theorem environments
\\newtheorem{theorem}{Theorem}[section]
\\newtheorem{lemma}[theorem]{Lemma}
\\newtheorem{definition}[theorem]{Definition}

\\hypersetup{
    colorlinks=true,
    linkcolor=blue,
    citecolor=blue,
    urlcolor=blue
}

\\title{\\textbf{ScienceBatch Showcase \\& Technical Tutorial}}
\\author{\\textbf{ScienceBatch Research Group} \\\\ Department of Computer Science and Applied Mathematics \\\\ \\small \\texttt{research@sciencebatch.internal}}
\\date{\\today}

\\begin{document}

\\maketitle

\\begin{abstract}
This document serves as both an interactive test suite and an architectural tutorial for \\textbf{ScienceBatch}. Powered by the \\textit{Tectonic} XeTeX in-memory engine and Rust-native \\textit{Typst}, ScienceBatch executes 100\\% offline typesetting directly in RAM VFS without disk pollution. This showcase demonstrates section hierarchies (H1--H3), single and multi-line equations, matrix algebra, formal theorems, publication-grade tables, graphics, dynamic assets, code listings, and automated BibTeX citations.
\\end{abstract}

\\section{Introduction \\& System Architecture}
\\label{sec:intro}

LaTeX remains the standard for rigorous scientific publication and mathematical typography. In \\textbf{ScienceBatch}, compilation is strictly on-demand, triggered via the global keyboard shortcut \\texttt{Ctrl + S} (or \\texttt{Cmd + S} on macOS) or the \\textbf{Compile} button in the primary toolbar.

\\subsection{Compilation Pipeline}
\\label{subsec:pipeline}

Unlike traditional TeX distributions requiring multi-gigabyte installations and writing intermediate auxiliary files (\\texttt{.aux}, \\texttt{.log}, \\texttt{.toc}) to the disk, ScienceBatch processes LaTeX source in RAM. Raw PDF bytes are returned to the frontend and rendered on hardware-accelerated canvas elements without screen flicker.

\\subsubsection{Isolated Worker Subprocess}
\\label{subsubsec:isolated-worker}

To guarantee that malformed TeX macros or C library faults cannot crash the desktop application, the typesetting engine runs in an isolated child process using asynchronous IPC pipes.

\\section{Mathematical Physics \\& Advanced Equations}
\\label{sec:math}

Mathematical formulations can be placed inline, such as Euler's identity $e^{i\\pi} + 1 = 0$, the Gaussian integral $\\int_{-\\infty}^{\\infty} e^{-x^2} \\, dx = \\sqrt{\\pi}$, or the fundamental limit $\\lim_{x \\to 0} \\frac{\\sin x}{x} = 1$.

\\subsection{Numbered Display Equations}
\\label{subsec:equations}

Single-line equations are declared with the \\texttt{equation} environment and cross-referenced with \\texttt{\\textbackslash eqref\\{...\\}}, as demonstrated in Einstein's mass-energy equivalence in Eq.~\\eqref{eq:einstein}:

\\begin{equation}
\\label{eq:einstein}
E = m c^2
\\end{equation}

\\subsection{Aligned Multi-Line Field Equations}
\\label{subsec:maxwell}

Coupled differential equations, such as Maxwell's equations in microscopic differential form, are typeset using the \\texttt{align} environment in Eq.~\\eqref{eq:maxwell-gauss}--\\eqref{eq:maxwell-ampere}:

\\begin{align}
\\label{eq:maxwell-gauss}
\\nabla \\cdot \\mathbf{E} &= \\frac{\\rho}{\\varepsilon_0} \\\\[6pt]
\\label{eq:maxwell-faraday}
\\nabla \\times \\mathbf{E} &= -\\frac{\\partial \\mathbf{B}}{\\partial t} \\\\[6pt]
\\label{eq:maxwell-mag}
\\nabla \\cdot \\mathbf{B} &= 0 \\\\[6pt]
\\label{eq:maxwell-ampere}
\\nabla \\times \\mathbf{B} &= \\mu_0 \\mathbf{J} + \\mu_0 \\varepsilon_0 \\frac{\\partial \\mathbf{E}}{\\partial t}
\\end{align}

\\subsection{Linear Algebra \\& Coordinate Rotations}
\\label{subsec:algebra}

Planar coordinate transformations and linear operators are expressed cleanly through matrix environments as shown in Eq.~\\eqref{eq:rotation}:

\\begin{equation}
\\label{eq:rotation}
\\begin{bmatrix}
x' \\\\[3pt]
y'
\\end{bmatrix}
=
\\begin{bmatrix}
\\cos\\theta & -\\sin\\theta \\\\[3pt]
\\sin\\theta & \\cos\\theta
\\end{bmatrix}
\\begin{bmatrix}
x \\\\[3pt]
y
\\end{bmatrix}
\\end{equation}

\\subsection{Formal Theorems \\& Proofs}
\\label{subsec:theorems}

Academic environments are styled consistently and integrate into document structure:

\\begin{theorem}[Fundamental Theorem of Calculus]
\\label{thm:ftc}
Let $f: [a, b] \\to \\mathbb{R}$ be a continuous real-valued function, and let $F$ be an antiderivative of $f$ on $[a, b]$. Then:
\\begin{equation}
\\label{eq:ftc}
\\int_{a}^{b} f(x) \\, dx = F(b) - F(a)
\\end{equation}
\\end{theorem}

\\begin{proof}
By partitioning $[a, b]$ into $n$ subintervals and applying the Mean Value Theorem to $F$ on each subinterval, the Riemann sum converges uniformly to $F(b) - F(a)$ as $n \\to \\infty$.
\\end{proof}

\\section{Structured Tabular Data \\& Benchmarks}
\\label{sec:tables}

Tables are formatted using the professional \\texttt{booktabs} package with distinct header, mid-level, and bottom rules. Table~\\ref{tab:benchmarks} summarizes key architectural metrics:

\\begin{table}[htbp]
\\centering
\\caption{Comprehensive comparison between typesetting engines in ScienceBatch.}
\\label{tab:benchmarks}
\\setlength{\\tabcolsep}{4pt}
\\resizebox{\\textwidth}{!}{%
\\begin{tabular}{lcccr}
\\toprule
\\textbf{Feature} & \\textbf{LaTeX (Tectonic)} & \\textbf{Typst (Rust)} & \\textbf{ScienceBatch VFS} & \\textbf{Speedup} \\\\
\\midrule
Compilation Engine & XeTeX RAM VFS & Native Rust Engine & Zero Disk I/O & $10\\times$ \\\\
Cold Start Latency & $< 1.2\\text{ s}$ & $< 0.05\\text{ s}$ & In-Memory Bundle & Instant \\\\
Mathematical Syntax & TeX Macro System & Modern Declarative & Unified Preview & Dynamic \\\\
Graphics Support & PNG, JPEG, PDF & PNG, SVG, GIF & Base64 Inlined & Seamless \\\\
Multi-File Resolver & \\texttt{\\textbackslash input}, \\texttt{\\textbackslash include} & \\texttt{\\#include} & Relative Resolver & Automatic \\\\
\\bottomrule
\\end{tabular}%
}
\\end{table}

\\section{Graphics, Figures, and Multimedia Assets}
\\label{sec:figures}

Visual figures are embedded using the \\texttt{graphicx} package inside \\texttt{figure} environments. The image in Fig.~\\ref{fig:banner} illustrates the dual-engine architecture:

\\begin{figure}[htbp]
\\centering
\\includegraphics[width=0.7\\textwidth]{assets/sample.png}
\\caption{ScienceBatch Studio: high-performance desktop typesetting architecture and dual engine pipeline.}
\\label{fig:banner}
\\end{figure}

\\subsection{Dynamic Multimedia \\& Web Export}
\\label{subsec:multimedia}

In traditional PDF publication, standard TeX engines embed static vector and raster graphics (PNG, JPEG, PDF) as shown in Fig.~\\ref{fig:banner}.
When exporting to modern standalone HTML documents via ScienceBatch, multimedia assets including animated GIFs (such as \\texttt{assets/sample.gif}) are automatically encoded as base64 data URIs, delivering fully animated, offline-ready web publications.

\\section{Source Code Listings}
\\label{sec:code}

Source code snippets can be included directly for documentation or reproducibility:

\\begin{verbatim}
// Rust asynchronous IPC event emission
app_handle.emit("compilation-progress", ProgressPayload {
    status: "compiling".into(),
    message: "Processing LaTeX source in memory...".into(),
})?;
\\end{verbatim}

\\section{Lists and Itemization}
\\label{sec:lists}

Features are structured using nested unordered and ordered lists:

\\begin{itemize}
    \\item \\textbf{Zero Configuration Setup:}
    \\begin{enumerate}
        \\item Embedded TeX package bundle handles core packages automatically.
        \\item Automatic BibTeX and font discovery.
    \\end{enumerate}
    \\item \\textbf{Multi-Target Document Export:}
    \\begin{itemize}
        \\item Standalone HTML with KaTeX and responsive CSS tables.
        \\item GitHub Flavored Markdown (GFM) with preserved math and clean headers.
    \\end{itemize}
\\end{itemize}

\\section{Citations and Bibliographic References}
\\label{sec:citations}

Citations link directly to the project's \\texttt{references.bib} file. For instance, relativistic physics was revolutionized in the landmark 1905 paper by Einstein~\\cite{einstein1905}.
Cross-referencing ties the paper together: Section~\\ref{sec:math} formulates Eq.~\\eqref{eq:einstein}, Section~\\ref{sec:tables} details Table~\\ref{tab:benchmarks}, and Section~\\ref{sec:figures} introduces Fig.~\\ref{fig:banner}.

\\bibliographystyle{plain}
\\bibliography{references}

\\end{document}
`;

export const DEFAULT_LATEX_SOURCE_ES = `\\documentclass[12pt,a4paper]{article}

% Paquetes fundamentales de matemáticas y tipografía
\\usepackage{amsmath,amssymb,amsfonts,amsthm}
\\usepackage{geometry}
\\usepackage{graphicx}
\\usepackage{booktabs}
\\usepackage{hyperref}

\\geometry{margin=2.5cm}

% Entornos de teoremas
\\newtheorem{theorem}{Teorema}[section]
\\newtheorem{lemma}[theorem]{Lema}
\\newtheorem{definition}[theorem]{Definición}

\\hypersetup{
    colorlinks=true,
    linkcolor=blue,
    citecolor=blue,
    urlcolor=blue
}

\\title{\\textbf{Guía de Demostración y Tutorial Técnico de ScienceBatch}}
\\author{\\textbf{Grupo de Investigación de ScienceBatch} \\\\ Departamento de Ciencias de la Computación y Matemática Aplicada \\\\ \\small \\texttt{research@sciencebatch.internal}}
\\date{\\today}

\\begin{document}

\\maketitle

\\begin{abstract}
Este documento funciona tanto como banco de pruebas interactivo como tutorial arquitectónico para \\textbf{ScienceBatch}. Impulsado por el motor en memoria \\textit{Tectonic} XeTeX y \\textit{Typst} nativo en Rust, ScienceBatch ejecuta la composición tipográfica 100\\% sin conexión directamente en un sistema de archivos virtual en RAM (VFS) sin ensuciar el disco. Esta demostración presenta jerarquías de secciones (H1--H3), ecuaciones simples y multilínea, álgebra matricial, teoremas formales, tablas de nivel editorial, gráficos, recursos dinámicos, bloques de código y citas automatizadas con BibTeX.
\\end{abstract}

\\section{Introducción y Arquitectura del Sistema}
\\label{sec:intro}

LaTeX sigue siendo el estándar de referencia para la publicación científica rigurosa y la tipografía matemática. En \\textbf{ScienceBatch}, la compilación es estrictamente bajo demanda y se activa mediante el atajo global de teclado \\texttt{Ctrl + S} (o \\texttt{Cmd + S} en macOS) o el botón \\textbf{Compilar} en la barra de herramientas principal.

\\subsection{Flujo de Compilación}
\\label{subsec:pipeline}

A diferencia de las distribuciones TeX tradicionales que requieren instalaciones de varios gigabytes y escriben archivos auxiliares intermedios (\\texttt{.aux}, \\texttt{.log}, \\texttt{.toc}) en el disco, ScienceBatch procesa el código fuente LaTeX en RAM. Los bytes PDF generados se envían a la interfaz y se renderizan sobre elementos canvas acelerados por hardware sin parpadeos en pantalla.

\\subsubsection{Subproceso Trabajador Aislado}
\\label{subsubsec:isolated-worker}

Para garantizar que macros TeX malformadas o fallos en bibliotecas C no puedan bloquear la aplicación de escritorio, el motor tipográfico se ejecuta en un proceso hijo aislado mediante tuberías IPC asíncronas.

\\section{Física Matemática y Ecuaciones Avanzadas}
\\label{sec:math}

Las expresiones matemáticas pueden insertarse en línea, como la identidad de Euler $e^{i\\pi} + 1 = 0$, la integral gaussiana $\\int_{-\\infty}^{\\infty} e^{-x^2} \\, dx = \\sqrt{\\pi}$ o el límite fundamental $\\lim_{x \\to 0} \\frac{\\sin x}{x} = 1$.

\\subsection{Ecuaciones Numeradas en Bloque}
\\label{subsec:equations}

Las ecuaciones de una sola línea se declaran con el entorno \\texttt{equation} y se referencian de forma cruzada mediante \\texttt{\\textbackslash eqref\\{...\\}}, como se muestra en la equivalencia masa-energía de Einstein en la Ec.~\\eqref{eq:einstein}:

\\begin{equation}
\\label{eq:einstein}
E = m c^2
\\end{equation}

\\subsection{Ecuaciones de Campo Multilínea Alineadas}
\\label{subsec:maxwell}

Las ecuaciones diferenciales acopladas, como las ecuaciones de Maxwell en su forma diferencial microscópica, se componen usando el entorno \\texttt{align} en las Ec.~\\eqref{eq:maxwell-gauss}--\\eqref{eq:maxwell-ampere}:

\\begin{align}
\\label{eq:maxwell-gauss}
\\nabla \\cdot \\mathbf{E} &= \\frac{\\rho}{\\varepsilon_0} \\\\[6pt]
\\label{eq:maxwell-faraday}
\\nabla \\times \\mathbf{E} &= -\\frac{\\partial \\mathbf{B}}{\\partial t} \\\\[6pt]
\\label{eq:maxwell-mag}
\\nabla \\cdot \\mathbf{B} &= 0 \\\\[6pt]
\\label{eq:maxwell-ampere}
\\nabla \\times \\mathbf{B} &= \\mu_0 \\mathbf{J} + \\mu_0 \\varepsilon_0 \\frac{\\partial \\mathbf{E}}{\\partial t}
\\end{align}

\\subsection{Álgebra Lineal y Rotaciones de Coordenadas}
\\label{subsec:algebra}

Las transformaciones de coordenadas planas y los operadores lineales se expresan con claridad mediante entornos matriciales como se observa en la Ec.~\\eqref{eq:rotation}:

\\begin{equation}
\\label{eq:rotation}
\\begin{bmatrix}
x' \\\\[3pt]
y'
\\end{bmatrix}
=
\\begin{bmatrix}
\\cos\\theta & -\\sin\\theta \\\\[3pt]
\\sin\\theta & \\cos\\theta
\\end{bmatrix}
\\begin{bmatrix}
x \\\\[3pt]
y
\\end{bmatrix}
\\end{equation}

\\subsection{Teoremas Formales y Demostraciones}
\\label{subsec:theorems}

Los entornos académicos mantienen un estilo uniforme y se integran de forma natural en la estructura del documento:

\\begin{theorem}[Teorema Fundamental del Cálculo]
\\label{thm:ftc}
Sea $f: [a, b] \\to \\mathbb{R}$ una función real continua y sea $F$ una antiderivada de $f$ en $[a, b]$. Entonces:
\\begin{equation}
\\label{eq:ftc}
\\int_{a}^{b} f(x) \\, dx = F(b) - F(a)
\\end{equation}
\\end{theorem}

\\begin{proof}
Al particionar $[a, b]$ en $n$ subintervalos y aplicar el Teorema del Valor Medio a $F$ en cada subintervalo, la suma de Riemann converge uniformemente a $F(b) - F(a)$ cuando $n \\to \\infty$.
\\end{proof}

\\section{Datos Tabulares Estructurados y Comparativas}
\\label{sec:tables}

Las tablas se diseñan mediante el paquete profesional \\texttt{booktabs} con filetes diferenciados en cabecera, cuerpo y cierre. La Tabla~\\ref{tab:benchmarks} resume las métricas arquitectónicas clave:

\\begin{table}[htbp]
\\centering
\\caption{Comparativa integral entre los motores tipográficos de ScienceBatch.}
\\label{tab:benchmarks}
\\setlength{\\tabcolsep}{4pt}
\\resizebox{\\textwidth}{!}{%
\\begin{tabular}{lcccr}
\\toprule
\\textbf{Característica} & \\textbf{LaTeX (Tectonic)} & \\textbf{Typst (Rust)} & \\textbf{ScienceBatch VFS} & \\textbf{Aceleración} \\\\
\\midrule
Motor de Compilación & XeTeX en VFS RAM & Motor Rust Nativo & Cero E/S en Disco & $10\\times$ \\\\
Latencia de Arranque & $< 1.2\\text{ s}$ & $< 0.05\\text{ s}$ & Paquete en Memoria & Instantánea \\\\
Sintaxis Matemática & Sistema de Macros TeX & Declarativa Moderna & Vista Previa Unificada & Dinámica \\\\
Soporte Gráfico & PNG, JPEG, PDF & PNG, SVG, GIF & Embebido Base64 & Fluido \\\\
Resolución Multiarchivo & \\texttt{\\textbackslash input}, \\texttt{\\textbackslash include} & \\texttt{\\#include} & Resolutor Relativo & Automática \\\\
\\bottomrule
\\end{tabular}%
}
\\end{table}

\\section{Gráficos, Figuras y Recursos Multimedia}
\\label{sec:figures}

Las figuras visuales se incrustan con el paquete \\texttt{graphicx} dentro de entornos \\texttt{figure}. La imagen de la Fig.~\\ref{fig:banner} ilustra la arquitectura de doble motor:

\\begin{figure}[htbp]
\\centering
\\includegraphics[width=0.7\\textwidth]{assets/sample.png}
\\caption{ScienceBatch Studio: arquitectura de composición tipográfica de alto rendimiento y flujo de doble motor.}
\\label{fig:banner}
\\end{figure}

\\subsection{Multimedia Dinámica y Exportación Web}
\\label{subsec:multimedia}

En la publicación PDF tradicional, los motores TeX estándar incrustan gráficos vectoriales y rasterizados estáticos (PNG, JPEG, PDF) como se aprecia en la Fig.~\\ref{fig:banner}.
Al exportar documentos HTML autónomos desde ScienceBatch, los recursos multimedia incluyendo GIFs animados (como \\texttt{assets/sample.gif}) se codifican automáticamente como URI de datos base64, ofreciendo publicaciones web animadas y listas para funcionar sin conexión.

\\section{Listados de Código Fuente}
\\label{sec:code}

Los fragmentos de código fuente pueden incluirse directamente para documentación o reproducibilidad:

\\begin{verbatim}
// Emisión asíncrona de eventos IPC en Rust
app_handle.emit("compilation-progress", ProgressPayload {
    status: "compiling".into(),
    message: "Procesando código fuente LaTeX en memoria...".into(),
})?;
\\end{verbatim}

\\section{Listas y Enumeraciones}
\\label{sec:lists}

Las funcionalidades se estructuran mediante listas anidadas ordenadas y sin ordenar:

\\begin{itemize}
    \\item \\textbf{Configuración Sin Fricción:}
    \\begin{enumerate}
        \\item El paquete TeX embebido gestiona automáticamente las bibliotecas esenciales.
        \\item Descubrimiento automático de BibTeX y tipografías.
    \\end{enumerate}
    \\item \\textbf{Exportación Multiformato:}
    \\begin{itemize}
        \\item HTML autónomo con KaTeX y tablas CSS adaptativas.
        \\item GitHub Flavored Markdown (GFM) conservando matemáticas y encabezados limpios.
    \\end{itemize}
\\end{itemize}

\\section{Citas y Referencias Bibliográficas}
\\label{sec:citations}

Las citas enlazan directamente con el archivo \\texttt{references.bib} del proyecto. Por ejemplo, la física relativista fue revolucionada en el célebre artículo de 1905 de Einstein~\\cite{einstein1905}.
Las referencias cruzadas conectan todo el artículo: la Sección~\\ref{sec:math} formula la Ec.~\\eqref{eq:einstein}, la Sección~\\ref{sec:tables} detalla la Tabla~\\ref{tab:benchmarks} y la Sección~\\ref{sec:figures} presenta la Fig.~\\ref{fig:banner}.

\\bibliographystyle{plain}
\\bibliography{references}

\\end{document}
`;

export function getDefaultLatexSource(language?: string): string {
  return language?.toLowerCase().startsWith('es')
    ? DEFAULT_LATEX_SOURCE_ES
    : DEFAULT_LATEX_SOURCE;
}

export function isDefaultLatexSource(source: string): boolean {
  return source === DEFAULT_LATEX_SOURCE || source === DEFAULT_LATEX_SOURCE_ES;
}
