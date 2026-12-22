use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LatexCommandDef {
    pub name: String,
    pub insert_text: String,
    pub detail: String,
    pub documentation: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LatexEnvironmentDef {
    pub name: String,
    pub snippet: String,
    pub detail: String,
    pub documentation: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TypstCompletionDef {
    pub name: String,
    pub insert_text: String,
    pub detail: String,
    pub documentation: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TypstSymbolDef {
    pub native_identifier: String,
    pub name: String,
    pub glyph: String,
    pub category: String,
    pub aliases: Vec<String>,
}

const LATEX_COMMANDS_JSON: &str = include_str!("../../data/latex_commands.json");
const LATEX_ENVIRONMENTS_JSON: &str = include_str!("../../data/latex_environments.json");
const TYPST_COMPLETIONS_JSON: &str = include_str!("../../data/typst_completions.json");
const TYPST_SYMBOLS_JSON: &str = include_str!("../../data/typst_symbols.json");

static LATEX_COMMANDS: OnceLock<Vec<LatexCommandDef>> = OnceLock::new();
static LATEX_ENVIRONMENTS: OnceLock<Vec<LatexEnvironmentDef>> = OnceLock::new();
static TYPST_COMPLETIONS: OnceLock<Vec<TypstCompletionDef>> = OnceLock::new();
static TYPST_SYMBOLS: OnceLock<Vec<TypstSymbolDef>> = OnceLock::new();

pub fn latex_commands() -> &'static [LatexCommandDef] {
    LATEX_COMMANDS
        .get_or_init(|| {
            serde_json::from_str(LATEX_COMMANDS_JSON).expect("valid embedded latex_commands.json")
        })
        .as_slice()
}

pub fn latex_environments() -> &'static [LatexEnvironmentDef] {
    LATEX_ENVIRONMENTS
        .get_or_init(|| {
            serde_json::from_str(LATEX_ENVIRONMENTS_JSON)
                .expect("valid embedded latex_environments.json")
        })
        .as_slice()
}

pub fn typst_completions() -> &'static [TypstCompletionDef] {
    TYPST_COMPLETIONS
        .get_or_init(|| {
            serde_json::from_str(TYPST_COMPLETIONS_JSON)
                .expect("valid embedded typst_completions.json")
        })
        .as_slice()
}

pub fn typst_symbols() -> &'static [TypstSymbolDef] {
    TYPST_SYMBOLS
        .get_or_init(|| {
            serde_json::from_str(TYPST_SYMBOLS_JSON).expect("valid embedded typst_symbols.json")
        })
        .as_slice()
}
