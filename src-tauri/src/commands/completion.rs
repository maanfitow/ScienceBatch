use sciencebatch_core::completion::{
    self, CompletionRequest, CompletionResponse, HoverRequest, HoverResponse,
};
use sciencebatch_core::outline::{self, OutlineRequest, OutlineResponse};

#[tauri::command]
pub fn editor_complete(request: CompletionRequest) -> CompletionResponse {
    completion::complete_document(&request)
}

#[tauri::command]
pub fn editor_hover(request: HoverRequest) -> Option<HoverResponse> {
    completion::hover_document(&request)
}

#[tauri::command]
pub fn editor_extract_latex_macros(source: String) -> Vec<String> {
    completion::extract_latex_macros(&source)
}

#[tauri::command]
pub fn editor_extract_bibtex_keys(source: String) -> Vec<String> {
    completion::extract_bibtex_keys(&source)
}

#[tauri::command]
pub fn editor_parse_outline(request: OutlineRequest) -> OutlineResponse {
    outline::build_outline_response(&request)
}
