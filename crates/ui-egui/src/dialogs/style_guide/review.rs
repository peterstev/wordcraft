//! Review one missing family at a time. Only the summary can file the edit.
//! The list is stable while fonts are added. Every substitution is rechecked.
use super::*;
use craft::ui::choice::{Radio, RadioGroup};
use craft::ui::contract::Entry;
use craft::ui::pickers::Select;
use std::{collections::BTreeMap, sync::Arc};
use wordcraft_engine::cmd::design::style_guide::GuideFontCheck;
use wordcraft_fonts::FontDb;

mod acquire;
mod sources;
pub(crate) use acquire::picked_font;

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
enum Stage {
    #[default]
    Font,
    Add,
    Book,
    Summary,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct FontReview {
    base: StyleGuideForm,
    stage: Stage,
    families: Vec<String>,
    index: usize,
    // An empty target is a pending choice and can never be applied.
    replacements: BTreeMap<String, String>,
    editing: Option<Option<String>>,
    target: String,
    #[serde(skip)]
    downloaded: BTreeSet<String>,
    mac: bool,
    #[serde(skip)]
    file: Option<String>,
    #[serde(skip)]
    job: Option<Arc<acquire::Job>>,
    problem: Option<String>,
    notice: Option<String>,
    info: BTreeSet<String>,
}

fn named(template: &str, font: &str) -> String {
    crate::i18n::fmt(template, &[("font", font)])
}
fn replace_label(original: &str, target: &str) -> String {
    if target.is_empty() {
        return named(tl!("Replace {font} permanently…"), original);
    }
    crate::i18n::fmt(tl!("Replace {old} with {new} permanently"), &[("old", original), ("new", target)])
}
fn uses(check: &GuideFontCheck) -> String {
    check
        .theme_roles
        .iter()
        .map(|role| match role {
            FontRole::Major => tl!("Theme headings"),
            FontRole::Minor => tl!("Theme body"),
        })
        .chain(check.roles.iter().map(|role| role_name(role)))
        .collect::<Vec<_>>()
        .join(" · ")
}
fn radio(ui: &mut Ui, name: &str, value: &mut bool, first: &str, second: &str) {
    RadioGroup::new(Label::from(name.to_owned()), Bind::bound(value)).id_salt(name).show(ui, |ui, _| {
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            Radio::new(false).label(first.to_string()).show(ui);
            Radio::new(true).label(second.to_string()).show(ui);
        });
    });
}

impl FontReview {
    pub(super) fn new(base: StyleGuideForm) -> Self {
        let families = base.guide.substitutions.iter().map(|(name, _)| name.clone()).collect();
        Self { base, families, ..Default::default() }
    }
    fn current(&self) -> Option<&GuideFontCheck> {
        let name = self.families.get(self.index)?;
        self.base.guide.font_checks.iter().find(|c| &c.family == name)
    }
    fn recommended<'a>(&'a self, check: &GuideFontCheck) -> Option<&'a str> {
        check.theme_roles.iter().find_map(|r| self.base.guide.plan.font_sources.get(r)?.alternative_for(&check.family))
    }
    fn clear_feedback(&mut self) {
        self.problem = None;
        self.notice = None;
        self.info.clear();
    }
    fn can_advance(&self) -> bool {
        if self.base.error.is_some() || self.job.is_some() {
            return false;
        }
        match self.stage {
            Stage::Font => {
                self.current().is_some_and(|c| self.replacements.get(&c.family).is_none_or(|v| !v.is_empty() && FontDb::global().has_family(v)))
            }
            Stage::Add => self.file.is_some() || self.downloaded.contains(&self.target),
            Stage::Book => true,
            Stage::Summary => {
                self.replacements.values().all(|font| !font.is_empty() && FontDb::global().has_family(font))
                    && self.base.guide.substitutions.iter().all(|(name, _)| self.families.contains(name))
            }
        }
    }
    fn bulk(&self) -> bool {
        self.stage == Stage::Font
            && self.index == 0
            && self.editing.is_none()
            && self.replacements.is_empty()
            && self.base.guide.substitutions.len() > 1
    }
    fn at_start(&self) -> bool {
        self.stage == Stage::Font && self.index == 0 && self.editing.is_none()
    }
    fn next_label(&self) -> &str {
        match self.stage {
            Stage::Font if self.index + 1 < self.families.len() && self.editing.is_none() => tl!("Next"),
            Stage::Font => tl!("Review Changes"),
            Stage::Add if self.job.is_some() => tl!("Downloading…"),
            Stage::Add if self.mac => tl!("Open Font Book…"),
            Stage::Add => tl!("Install"),
            Stage::Book => tl!("Check Again"),
            Stage::Summary => tl!("Apply Style Guide"),
        }
    }
    fn summary(&mut self, ui: &mut Ui) {
        Text::new(self.base.source.name.clone()).role(TypeRole::Heading).show(ui);
        Text::new(self.base.selected_count()).show(ui);
        let mut edit = None;
        let mut temporary = false;
        for check in &self.base.guide.font_checks {
            let name = &check.family;
            let replacement = self.replacements.get(name);
            let saved = replacement.unwrap_or(name);
            let display = replacement.or(check.shown_as.as_ref()).unwrap_or(name);
            Divider::horizontal().show(ui);
            Row::new().gap(Gap::Item).show(ui, |ui, _| {
                Text::new(name.clone()).role(TypeRole::BodyStrong).show(ui);
                if let Some(i) = self.families.iter().position(|n| n == name)
                    && Button::new(named(tl!("Edit {font}"), name)).show(ui).clicked()
                {
                    edit = Some((i, replacement.cloned()));
                }
            });
            Text::new(uses(check)).role(TypeRole::Caption).show(ui);
            if replacement.is_some() {
                Text::new(replace_label(name, saved)).role(TypeRole::BodyStrong).show(ui);
                Text::new(named(tl!("In the document and on this Mac · {font}"), saved)).show(ui);
            } else {
                Text::new(named(tl!("In the document · {font}"), saved)).show(ui);
                if saved != display {
                    Text::new(named(tl!("On this Mac · {font} (temporary substitute)"), display)).show(ui);
                    temporary = true;
                } else {
                    Text::new(named(tl!("On this Mac · {font}"), display)).show(ui);
                }
            }
        }
        if !self.replacements.is_empty() {
            Text::new(tl!("Replacements apply to this document only. The .wss file stays unchanged.")).show(ui);
        }
        if temporary {
            Text::new(tl!("Substitutes can change line and page breaks.")).show(ui);
        }
        if !self.can_advance() {
            Text::new(tl!("Font availability changed. Review the missing fonts again.")).show(ui);
        }
        if let Some((index, prior)) = edit {
            self.index = index;
            self.editing = Some(prior);
            self.stage = Stage::Font;
        }
    }
    fn show_family(&mut self, ui: &mut Ui, asks: &mut Vec<Asks>) {
        let Some(check) = self.current().cloned() else { return };
        let name = &check.family;
        Text::new(crate::i18n::fmt(tl!("Font {n} of {total}"), &[("n", &(self.index + 1).to_string()), ("total", &self.families.len().to_string())]))
            .role(TypeRole::Caption)
            .show(ui);
        let missing = check.shown_as.is_some();
        let label = if missing { tl!("{font} is missing") } else { tl!("{font} is available") };
        Text::new(named(label, name)).role(TypeRole::Heading).show(ui);
        Text::new(uses(&check)).show(ui);
        if missing {
            self.original_actions(ui, asks, &check);
        }
        Divider::horizontal().show(ui);
        let keep = match &check.shown_as {
            Some(face) => named(tl!("Use {font} for now"), face),
            None => named(tl!("Use {font}"), name),
        };
        // Only an explicit radio selection commits the proposed face to the
        // review. An edited replacement must survive refresh and Back.
        let proposed = check.shown_as.as_deref().filter(|f| !f.eq_ignore_ascii_case(name) && FontDb::global().has_family(f)).unwrap_or_default();
        let choice = self.replacements.get(name);
        let mut replace = choice.is_some();
        let label = replace_label(name, choice.map_or(proposed, String::as_str));
        radio(ui, tl!("Font choice"), &mut replace, &keep, &label);
        if replace {
            let value = self.replacements.entry(name.clone()).or_insert_with(|| proposed.to_owned());
            let mut entries = vec![Entry::new(String::new(), Label::from(tl!("Choose a font…")))];
            entries.extend(
                FontDb::global().families().into_iter().filter(|f| !f.eq_ignore_ascii_case(name)).map(|f| Entry::new(f.clone(), Label::from(f))),
            );
            Select::new(Label::from(tl!("Replacement font")), Bind::bound(&mut *value), &entries).id_salt(("replacement", name)).show(ui);
            if !value.is_empty() {
                Text::new(crate::i18n::fmt(tl!("The document will use {new} even if {old} becomes available."), &[("new", value), ("old", name)]))
                    .show(ui);
            } else {
                Text::new(tl!("Choose a font to save in this document.")).show(ui);
            }
        } else {
            self.replacements.remove(name);
            Text::new(named(tl!("The document keeps {font}."), name)).show(ui);
        }
        if missing && let Some(alt) = self.recommended(&check).map(str::to_owned) {
            Divider::horizontal().show(ui);
            let installed = FontDb::global().has_family(&alt);
            self.alternative_actions(ui, asks, &alt, installed);
        }
        let details = self.has_details(&check);
        Row::new().gap(Gap::Item).show(ui, |ui, _| {
            if Button::new(tl!("Refresh fonts")).tooltip(tl!("Check for fonts installed outside WordCraft.")).show(ui).clicked() {
                asks.push(Asks::Act(1));
            }
            if details {
                disclosure(ui, &mut self.info, "details", tl!("Guide notes"));
                Text::new(tl!("Guide notes")).show(ui);
            }
        });
        if self.info.contains("details") {
            self.base.font_info(ui, &check);
        }
    }
    fn show_add(&mut self, ui: &mut Ui, asks: &mut Vec<Asks>) {
        if self.job.is_some() {
            Text::new(named(tl!("Downloading {font}…"), &self.target)).show(ui);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(125));
            return;
        }
        if let Some(path) = &self.file {
            Row::new().gap(Gap::Item).show(ui, |ui, _| {
                let file = std::path::Path::new(path).file_name().and_then(|p| p.to_str());
                Text::new(file.unwrap_or(tl!("Font file")).to_owned()).show(ui);
                if Button::new(tl!("Choose Another…")).show(ui).clicked() {
                    asks.push(Asks::Act(2));
                }
            });
        } else {
            Text::new(named(tl!("{font} downloaded."), &self.target)).show(ui);
        }
        #[cfg(target_os = "macos")]
        radio(ui, tl!("Font availability"), &mut self.mac, tl!("WordCraft only"), tl!("All apps on this Mac"));
        #[cfg(not(target_os = "macos"))]
        Text::new(tl!("WordCraft only")).show(ui);
        Text::new(tl!("Canceling the guide keeps installed fonts.")).role(TypeRole::Caption).show(ui);
    }
    fn advance(&mut self, app: &mut WordApp) -> Result<(), String> {
        if !self.can_advance() {
            return Ok(());
        }
        self.clear_feedback();
        match self.stage {
            Stage::Font if self.editing.take().is_some() || self.index + 1 >= self.families.len() => self.stage = Stage::Summary,
            Stage::Font => self.index += 1,
            Stage::Add => self.start_add(app)?,
            Stage::Book => {
                app.run("font.refresh", json!({}))?;
                self.finish_add(app)?;
            }
            Stage::Summary => {}
        }
        Ok(())
    }
    fn back(&mut self) {
        self.clear_feedback();
        self.stop();
        match self.stage {
            Stage::Summary => {
                self.index = self.families.len().saturating_sub(1);
                self.stage = Stage::Font;
            }
            Stage::Book => self.stage = Stage::Add,
            Stage::Add => self.stage = Stage::Font,
            Stage::Font => {
                if let Some(prior) = self.editing.take() {
                    if let Some(name) = self.families.get(self.index) {
                        if let Some(to) = prior {
                            self.replacements.insert(name.clone(), to);
                        } else {
                            self.replacements.remove(name);
                        }
                    }
                    self.stage = Stage::Summary;
                } else {
                    self.index = self.index.saturating_sub(1);
                }
            }
        }
    }
}

impl WordForm for FontReview {
    fn key(&self) -> &'static str {
        "styleGuideFonts"
    }
    fn title(&self) -> Label {
        match self.stage {
            Stage::Font => tl!("Review Fonts").into(),
            Stage::Add if self.job.is_some() => named(tl!("Download {font}"), &self.target).into(),
            Stage::Add => named(tl!("Install {font}"), &self.target).into(),
            Stage::Book => tl!("Finish in Font Book").into(),
            Stage::Summary => tl!("Review Changes").into(),
        }
    }
    fn buttons(&self) -> FormButtons {
        if self.stage == Stage::Summary { FormButtons::OkCancel } else { FormButtons::Close }
    }
    fn ok_label(&self) -> Option<Label> {
        Some(tl!("Apply Style Guide").into())
    }
    fn cancel_label(&self) -> Option<Label> {
        Some(if self.at_start() { tl!("Back") } else { tl!("Cancel") }.into())
    }
    fn extra_buttons(&self) -> Vec<FooterButton> {
        let mut buttons = Vec::new();
        if self.stage != Stage::Summary {
            buttons.push(FooterButton::new(self.next_label().to_string(), DialogRole::Accept).enabled(self.can_advance()).stays_open(true));
        }
        if !self.at_start() {
            buttons.push(FooterButton::new(tl!("Back"), DialogRole::Other).stays_open(true));
        } else if self.bulk() {
            buttons.push(FooterButton::new(tl!("Use All Substitutes"), DialogRole::Other).stays_open(true));
        }
        buttons
    }
    fn body(&mut self, ui: &mut Ui, _cx: &mut FormCx<'_, '_>, asks: &mut Vec<Asks>) -> bool {
        let stage = self.stage;
        Stack::new().least_width(LeastWidth::Line).gap(Gap::Stack).pad(Pad::Regular).show(ui, |ui, _| {
            match stage {
                Stage::Font => self.show_family(ui, asks),
                Stage::Add => self.show_add(ui, asks),
                Stage::Book => {
                    Text::new(named(tl!("After installation, check that WordCraft can use {font}."), &self.target)).show(ui);
                }
                Stage::Summary => self.summary(ui),
            }
            if let Some(error) = self.problem.as_ref().or(self.base.error.as_ref()) {
                Notice::new(Tone::Bad, error.clone()).announce(Politeness::Polite).show(ui);
            } else if let Some(note) = &self.notice {
                Notice::new(Tone::Info, note.clone()).announce(Politeness::Polite).show(ui);
            }
        });
        if stage != self.stage {
            ui.ctx().request_repaint();
        }
        self.can_advance()
    }
    fn prepare_mut(&mut self, app: &mut WordApp) {
        // Another window can add an unrelated family during refresh. Keep
        // the result visible until the font being reviewed actually changes.
        let previous =
            if self.notice.is_some() && self.base.font_generation != FontDb::global().generation() { self.current().cloned() } else { None };
        self.base.prepare_mut(app);
        if previous.as_ref().is_some_and(|old| self.current() != Some(old)) {
            self.notice = None;
        }
        self.poll_job(app);
    }
    fn check(&self, app: &WordApp) -> Result<(), Label> {
        self.base.check_target(app)?;
        // A rescan in another window may land between drawing and filing
        // the summary. Refuse a changed preview, even if all faces still
        // exist, but do not invalidate a choice over unrelated new fonts.
        let generation = FontDb::global().generation();
        let current = self.base.font_generation == generation
            || self
                .base
                .source
                .preview(&app.session, Some(self.base.selection.clone()))
                .is_ok_and(|preview| preview == self.base.guide && FontDb::global().generation() == generation);
        if self.stage != Stage::Summary || !self.can_advance() || !current {
            return Err(tl!("Review the missing fonts before applying the guide.").into());
        }
        Ok(())
    }
    fn commands(&self) -> Vec<(String, Value)> {
        let mut plan = json!(&self.base.guide.plan);
        plan["fontReplacements"] = json!(&self.replacements);
        vec![("design.applyStyleGuide".into(), plan)]
    }
    fn applied(&mut self, app: &mut WordApp, filed: Filed, outcome: Result<&[Value], &str>) {
        if filed == Filed::Ok {
            if outcome.is_ok() {
                self.base.applied(app, Filed::Ok, outcome);
                app.dialog_host.close_by_id(dialog_id(self.base.key()));
            }
            return;
        }
        if !app.has_document() || self.base.document != app.session.document_id() {
            self.problem = Some(tl!("The document or selection changed. Review the guide again.").to_string());
            return;
        }
        self.problem = None;
        let result = match filed {
            Filed::Extra(_) if self.stage == Stage::Summary => {
                self.back();
                Ok(())
            }
            Filed::Extra(0) => self.advance(app),
            Filed::Extra(1) if self.bulk() => {
                self.stage = Stage::Summary;
                Ok(())
            }
            Filed::Extra(_) => {
                self.back();
                Ok(())
            }
            Filed::Act(1) => app.run("font.refresh", json!({})).map(|_| {
                self.base.recheck(app, true);
                self.notice = self.current().map(|c| {
                    let label = if c.shown_as.is_some() { tl!("Fonts checked. {font} is still missing.") } else { tl!("{font} is available.") };
                    named(label, &c.family)
                });
            }),
            Filed::Act(2) => self.choose(app),
            Filed::Act(3) => self.start_download(),
            _ => Ok(()),
        };
        if let Err(error) = result {
            self.problem = Some(error);
        } else if let Some(message) = match self.stage {
            Stage::Font => self.current().map(|c| c.family.clone()),
            Stage::Summary => Some(tl!("Review Changes").to_string()),
            _ => None,
        } {
            crate::announce::say(app, message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_guide_apply_rechecks_the_reviewed_fonts_after_an_unrelated_rescan() {
        let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
        let exported = app.run("design.previewStyleGuideExport", json!({})).unwrap();
        let mut source = serde_json::from_value::<GuidePreview>(exported).unwrap().plan;
        source.heading_font = "Missing Review Face".to_owned();
        let selection = source.all();
        let guide = source.preview(&app.session, Some(selection.clone())).unwrap();
        let mut review = FontReview::new(StyleGuideForm {
            document: app.session.document_id(),
            source,
            selection,
            guide,
            // Simulate a rescan between drawing the summary and filing it.
            font_generation: FontDb::global().generation().wrapping_sub(1),
            ..Default::default()
        });
        review.stage = Stage::Summary;
        assert!(review.check(&app).is_ok());
        let face = review.base.guide.font_checks.iter_mut().find(|c| c.family == "Missing Review Face").unwrap();
        face.shown_as = Some("Different display face".to_owned());
        assert!(review.check(&app).is_err());
    }
}
