pub mod latex;

pub use latex::compile_latex_to_pdf;
pub use sciencebatch_core::compiler::typst::{compile_typst_snapshot, compile_typst_to_pdf};
pub use sciencebatch_core::compiler::{
    embedded, starter, synctex, typst, typst_sourcemap, worker,
};

pub fn run_compiler_worker() {
    sciencebatch_core::compiler::worker::run_compiler_worker_with_latex(compile_latex_to_pdf);
}
