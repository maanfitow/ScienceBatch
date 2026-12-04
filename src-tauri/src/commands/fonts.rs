use std::collections::HashMap;
use std::sync::Mutex;

use serde::Serialize;
use tauri::command;

/// Metadata describing an installed OS font family exposed to the frontend.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SystemFontInfo {
    pub family: String,
    pub monospaced: bool,
}

static SYSTEM_FONT_CACHE: Mutex<Option<Vec<SystemFontInfo>>> = Mutex::new(None);

/// Selects the preferred trimmed, non-empty display name from a font face's family list.
fn preferred_family_name(families: &[(String, fontdb::Language)]) -> Option<&str> {
    families
        .iter()
        .find(|(name, lang)| {
            *lang == fontdb::Language::English_UnitedStates && !name.trim().is_empty()
        })
        .or_else(|| families.iter().find(|(name, _)| !name.trim().is_empty()))
        .map(|(name, _)| name.trim())
}

/// Collects, filters, deduplicates, and sorts unique font families from a `fontdb` database.
pub fn collect_font_families(db: &fontdb::Database) -> Vec<SystemFontInfo> {
    let mut by_key: HashMap<String, SystemFontInfo> = HashMap::new();

    for face in db.faces() {
        let Some(family) = preferred_family_name(&face.families) else {
            continue;
        };
        if family.is_empty() || family.starts_with('.') || family.chars().any(char::is_control) {
            continue;
        }

        let key = family.to_ascii_lowercase();
        match by_key.get_mut(&key) {
            Some(existing) => {
                existing.monospaced |= face.monospaced;
            }
            None => {
                by_key.insert(
                    key,
                    SystemFontInfo {
                        family: family.to_string(),
                        monospaced: face.monospaced,
                    },
                );
            }
        }
    }

    let mut families: Vec<SystemFontInfo> = by_key.into_values().collect();
    families.sort_by(|a, b| {
        a.family
            .to_lowercase()
            .cmp(&b.family.to_lowercase())
            .then_with(|| a.family.cmp(&b.family))
    });
    families
}

/// Lists installed OS font families, using an in-memory cache unless `refresh` is `Some(true)`.
#[command]
pub async fn list_system_fonts(refresh: Option<bool>) -> Result<Vec<SystemFontInfo>, String> {
    if refresh != Some(true) {
        let guard = SYSTEM_FONT_CACHE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(cached) = guard.as_ref() {
            return Ok(cached.clone());
        }
    }

    let fonts = tokio::task::spawn_blocking(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        collect_font_families(&db)
    })
    .await
    .map_err(|error| format!("fonts.scan_failed: {error}"))?;

    let mut guard = SYSTEM_FONT_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = Some(fonts.clone());

    Ok(fonts)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn push_test_face(
        db: &mut fontdb::Database,
        families: Vec<(&str, fontdb::Language)>,
        monospaced: bool,
    ) {
        db.push_face_info(fontdb::FaceInfo {
            id: fontdb::ID::dummy(),
            source: fontdb::Source::Binary(Arc::new(Vec::new())),
            index: 0,
            families: families
                .into_iter()
                .map(|(name, lang)| (name.to_string(), lang))
                .collect(),
            post_script_name: String::new(),
            style: fontdb::Style::Normal,
            weight: fontdb::Weight::NORMAL,
            stretch: fontdb::Stretch::Normal,
            monospaced,
        });
    }

    #[test]
    fn prefers_english_us_and_falls_back_to_first_non_empty_family() {
        let mut db = fontdb::Database::new();
        push_test_face(
            &mut db,
            vec![
                ("Localized Family", fontdb::Language::French_France),
                ("  Preferred Sans  ", fontdb::Language::English_UnitedStates),
            ],
            false,
        );
        push_test_face(
            &mut db,
            vec![
                ("   ", fontdb::Language::English_UnitedStates),
                ("  Fallback Mono ", fontdb::Language::German_Germany),
            ],
            true,
        );

        assert_eq!(
            collect_font_families(&db),
            vec![
                SystemFontInfo {
                    family: "Fallback Mono".to_string(),
                    monospaced: true,
                },
                SystemFontInfo {
                    family: "Preferred Sans".to_string(),
                    monospaced: false,
                },
            ]
        );
    }

    #[test]
    fn deduplicates_case_insensitively_and_combines_monospaced_flag() {
        let mut db = fontdb::Database::new();
        push_test_face(
            &mut db,
            vec![("JetBrains Mono", fontdb::Language::English_UnitedStates)],
            false,
        );
        push_test_face(
            &mut db,
            vec![("jetbrains mono", fontdb::Language::English_UnitedStates)],
            true,
        );
        push_test_face(
            &mut db,
            vec![("Inter", fontdb::Language::English_UnitedStates)],
            false,
        );
        push_test_face(
            &mut db,
            vec![("INTER", fontdb::Language::English_UnitedStates)],
            false,
        );

        assert_eq!(
            collect_font_families(&db),
            vec![
                SystemFontInfo {
                    family: "Inter".to_string(),
                    monospaced: false,
                },
                SystemFontInfo {
                    family: "JetBrains Mono".to_string(),
                    monospaced: true,
                },
            ]
        );
    }

    #[test]
    fn filters_empty_dot_prefixed_and_control_character_names() {
        let mut db = fontdb::Database::new();
        push_test_face(&mut db, vec![], false);
        push_test_face(
            &mut db,
            vec![("   ", fontdb::Language::English_UnitedStates)],
            false,
        );
        push_test_face(
            &mut db,
            vec![(".SF NS Mono", fontdb::Language::English_UnitedStates)],
            true,
        );
        push_test_face(
            &mut db,
            vec![("Bad\nFont", fontdb::Language::English_UnitedStates)],
            false,
        );
        push_test_face(
            &mut db,
            vec![("Bad\tFont", fontdb::Language::English_UnitedStates)],
            false,
        );
        push_test_face(
            &mut db,
            vec![("Fira Code", fontdb::Language::English_UnitedStates)],
            true,
        );

        assert_eq!(
            collect_font_families(&db),
            vec![SystemFontInfo {
                family: "Fira Code".to_string(),
                monospaced: true,
            }]
        );
    }

    #[test]
    fn sorts_case_insensitively_with_exact_case_tie_break() {
        let mut db = fontdb::Database::new();
        push_test_face(
            &mut db,
            vec![("zeta", fontdb::Language::English_UnitedStates)],
            false,
        );
        push_test_face(
            &mut db,
            vec![("Alpha", fontdb::Language::English_UnitedStates)],
            false,
        );
        push_test_face(
            &mut db,
            vec![("beta", fontdb::Language::English_UnitedStates)],
            false,
        );
        push_test_face(
            &mut db,
            vec![("äpfel", fontdb::Language::English_UnitedStates)],
            false,
        );
        push_test_face(
            &mut db,
            vec![("Äpfel", fontdb::Language::English_UnitedStates)],
            false,
        );

        let names: Vec<String> = collect_font_families(&db)
            .into_iter()
            .map(|font| font.family)
            .collect();
        assert_eq!(names, vec!["Alpha", "beta", "zeta", "Äpfel", "äpfel"]);
    }
}
