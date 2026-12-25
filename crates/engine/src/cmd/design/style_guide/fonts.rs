//! Offline information about what a writer would see and where a missing family is listed.

use super::{FontRole, GuidePlan, Session};
use serde::{Deserialize, Serialize};

/// Selected uses of one requested family. Only a selected theme brings
/// sourcing advice from the guide. Explicit faces keep their own names.
#[derive(Clone, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideFontCheck {
    pub family: String,
    pub shown_as: Option<String>,
    /// The selected styles that would use a simulated bold face.
    pub simulated_bold: Vec<String>,
    /// Names of faces listed in the bundled store. A listing is not an installation.
    pub store_styles: Vec<String>,
    pub publisher_url: Option<String>,
    pub restricted: bool,
    pub theme_roles: Vec<FontRole>,
    pub roles: Vec<String>,
}

#[cfg(not(target_arch = "wasm32"))]
pub fn store() -> Option<&'static craft_font_store::Index> {
    static INDEX: std::sync::OnceLock<Option<craft_font_store::Index>> = std::sync::OnceLock::new();
    INDEX.get_or_init(|| craft_font_store::Index::bundled().ok()).as_ref()
}

/// The guide is untrusted. Only offer a parsed browser URL with a visible
/// destination. Keep other text inert, including links with user information.
pub fn publisher_link(raw: &str) -> Option<(String, String)> {
    let authority = raw.strip_prefix("https://")?.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') || raw.contains('\\') || raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let url = wordcraft_doc::link::followable_url(raw)?;
    let host = url.strip_prefix("https://")?.split(['/', '?', '#']).next()?;
    if host.is_empty() || host.contains('@') || host.len() > 64 || !host.is_ascii() {
        return None;
    }
    Some((host.to_owned(), url))
}

impl GuidePlan {
    pub(super) fn font_checks(&self, s: &Session) -> Vec<GuideFontCheck> {
        let mut checks = Vec::<GuideFontCheck>::new();
        let mut record = |font: &str, theme: Option<FontRole>, style: Option<&super::GuideStyle>| {
            if font.trim().is_empty() {
                return;
            }
            if !checks.iter().any(|c| c.family == font) {
                let shown_as = if self.fonts() {
                    let preferred = [(FontRole::Major, &self.heading_font), (FontRole::Minor, &self.body_font)]
                        .into_iter()
                        .filter(|(_, family)| font.eq_ignore_ascii_case(family))
                        .find_map(|(role, _)| self.font_sources.get(&role)?.alternative_for(font));
                    wordcraft_layout::para::substitute_face_with_guide(&s.doc, font, preferred).map(|face| face.get().family.clone())
                } else {
                    crate::cmd::font::shown_as(&s.doc, font)
                };
                let mut check = GuideFontCheck { family: font.to_owned(), shown_as, ..Default::default() };
                if check.shown_as.is_some() {
                    if let Some(download) = wordcraft_fonts::download::download_for(font) {
                        check.publisher_url = Some(download.url.clone());
                        check.restricted = download.restricted;
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(index) = store() {
                        for style in ["Regular", "Bold"] {
                            if index.find_face(font, style).is_ok() {
                                check.store_styles.push(style.to_owned());
                            }
                        }
                    }
                }
                checks.push(check);
            }
            let Some(check) = checks.iter_mut().find(|c| c.family == font) else { return };
            check.theme_roles.extend(theme);
            if let Some(row) = style {
                check.roles.push(row.role.clone());
                if row.bold == Some(true) && check.shown_as.is_none() && wordcraft_fonts::word::resolve(font, true, false).synth_bold {
                    check.simulated_bold.push(row.role.clone());
                }
            }
        };
        if self.fonts() {
            record(&self.heading_font, Some(FontRole::Major), None);
            record(&self.body_font, Some(FontRole::Minor), None);
        }
        for row in self.styles.iter().filter(|r| self.includes(r) && r.style_id.is_some()) {
            if let Some(family) = &row.font {
                record(family, None, Some(row));
            }
        }
        checks
    }
}

impl GuidePlan {
    // Called after resolving the selection. Never use a fallback as a
    // replacement unless the writer explicitly chose it.
    pub(super) fn replace_selected_fonts(&mut self, choices: &std::collections::BTreeMap<String, String>) -> Result<(), crate::CmdError> {
        let fonts = self.fonts();
        for (from, to) in choices {
            let applies = fonts && (from == &self.heading_font || from == &self.body_font)
                || self.styles.iter().any(|r| self.includes(r) && r.style_id.is_some() && r.font.as_ref() == Some(from));
            if !applies || from.eq_ignore_ascii_case(to) || !wordcraft_fonts::FontDb::global().has_family(to) {
                return Err(crate::CmdError::Params(format!("invalid or unavailable font replacement: {from:?} to {to:?}")));
            }
        }
        if fonts {
            for (role, family) in [(FontRole::Major, &mut self.heading_font), (FontRole::Minor, &mut self.body_font)] {
                if let Some(replacement) = choices.get(family) {
                    family.clone_from(replacement);
                    self.font_sources.remove(&role);
                }
            }
        }
        for row in &mut self.styles {
            if row.style_id.is_some()
                && self.selection.as_ref().is_none_or(|c| c.roles.contains(&row.role))
                && let Some(name) = &mut row.font
                && let Some(replacement) = choices.get(name)
            {
                name.clone_from(replacement);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publisher_actions_require_a_web_destination_without_credentials() {
        let (domain, link) = publisher_link("https://example.invalid/fonts?id=1").unwrap();
        assert_eq!(domain, "example.invalid");
        assert!(link.ends_with("/fonts?id=1"));
        for bad in [
            "",
            "plain text",
            "file:///font",
            "https:///font",
            "http://example.invalid",
            "https://trusted.invalid@other.invalid",
            "https://a b.invalid",
            "https://a.invalid\\path",
            "https://a.invalid\n",
        ] {
            assert!(publisher_link(bad).is_none());
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn bundled_index_distinguishes_exact_faces_from_an_unknown_family() {
        let index = store().unwrap();
        assert!(index.find_face("EB Garamond", "Regular").is_ok());
        assert!(index.find_face("Absent Summit", "Regular").is_err());
    }
}
