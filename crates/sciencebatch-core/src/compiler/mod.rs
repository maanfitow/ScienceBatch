pub mod embedded;
#[cfg(feature = "latex-tectonic")]
pub mod starter;
pub mod synctex;
#[cfg(feature = "typst")]
pub mod typst;
#[cfg(feature = "typst")]
pub mod typst_sourcemap;
#[cfg(feature = "worker-subprocess")]
pub mod worker;

#[cfg(feature = "typst")]
pub use typst::{compile_typst_snapshot, compile_typst_to_pdf};
#[cfg(feature = "worker-subprocess")]
pub use worker::run_compiler_worker_with_latex;
