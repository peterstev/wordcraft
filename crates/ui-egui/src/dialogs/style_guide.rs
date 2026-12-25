//! Select theme components and named styles before loading or saving a guide.

use std::collections::BTreeSet;

use craft::behavior::Mixed;
use craft::theme::variant::Tone;
use craft::ui::buttons::Button;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Gap, LeastWidth, Pad, Politeness, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::controls::disclosure::Disclosure;
use craft::ui::dialog::{DialogId, dialog_id};
use craft::ui::display::{Divider, Icon, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::{Notice, NoticeLayout};
use craft::ui::patterns::form_dialogs::{FormButtons, FormCx};
use craft::ui::primitives::IconSpec;
use craft::ui::runtime::env::Label;
use craft::ui::sections::{DialogRole, FooterButton};
use craft::ui::style::TypeRole;
use egui::Ui;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wordcraft_engine::cmd::design::style_guide::{
    Alignment, FontRole, GUIDE_EXTENSIONS, GuidePlan, GuidePreview, GuideSelection, GuideStyle, LineSpacing, Paragraph, publisher_link,
};

use super::host::{Asks, Filed, WordForm, open_form};
use crate::WordApp;
use crate::file_dialogs::AfterPick;

pub(crate) fn open(app: &mut WordApp, name: &str, params: &Value, parent: Option<DialogId>) -> Option<DialogId> {
    if !app.has_document() {
        return None;
    }
    let result = if name == "saveStyleGuide" {
        app.run("design.previewStyleGuideExport", json!({})).and_then(|value| show_guide(app, parent, value, true))
    } else if let Some(path) = params.get("path").and_then(Value::as_str) {
        preview_path(app, path, parent)
    } else {
        pick(app, None);
        return None;
    };
    match result {
        Ok(id) => Some(id),
        Err(error) => {
            app.status(error.clone());
            crate::announce::say(app, error);
            None
        }
    }
}

fn pick(app: &mut WordApp, roles: Option<Vec<String>>) {
    let mut request = if roles.is_some() {
        craft::host::PickRequest::save("styleGuide")
            .title(tl!("Save Style Guide"))
            .file_name(format!("{}.wss", app.title_stem()))
            .suggested_extension("wss")
            .filter(tl!("Style guides"), &["wss"])
    } else {
        craft::host::PickRequest::open("styleGuide").title(tl!("Load Style Guide")).filter(tl!("Style guides"), GUIDE_EXTENSIONS)
    };
    let last = app
        .ui
        .style_guide_folder
        .as_deref()
        .map(crate::prefs::expand_recent_path)
        .filter(|path| wordcraft_engine::file_access::check_read(path).is_ok())
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute() && path.is_dir());
    if let Some(folder) = last.as_deref().or_else(|| app.session.path.as_deref().and_then(std::path::Path::parent)) {
        request = request.directory(folder);
    }
    let _ = app.ask_file(request, AfterPick::StyleGuide { document: app.session.document_id(), roles });
}

pub(crate) fn preview_path(app: &mut WordApp, path: &str, parent: Option<DialogId>) -> Result<DialogId, String> {
    let value = app.run("design.readStyleGuide", json!({"path": path}))?;
    show_guide(app, parent, value, false)
}

fn show_guide(app: &mut WordApp, parent: Option<DialogId>, value: Value, save: bool) -> Result<DialogId, String> {
    let mut guide: GuidePreview = serde_json::from_value(value).map_err(|error| error.to_string())?;
    if save {
        guide.plan.name = app.title_stem().to_owned();
    }
    let selection = guide.plan.all();
    let source = guide.plan.clone();
    guide.plan.selection = Some(selection.clone());
    Ok(open_form(
        app,
        parent,
        StyleGuideForm {
            guide,
            source,
            selection,
            save,
            font_generation: wordcraft_fonts::FontDb::global().generation(),
            document: app.session.document_id(),
            ..Default::default()
        },
    ))
}

#[derive(Clone, Default, Deserialize, PartialEq, Serialize)]
struct StyleGuideForm {
    source: GuidePlan,
    guide: GuidePreview,
    document: u64,
    selection: GuideSelection,
    save: bool,
    expanded: BTreeSet<String>,
    error: Option<String>,
    #[serde(skip)]
    font_generation: u64,
    #[serde(skip)]
    refresh_note: Option<String>,
}

impl StyleGuideForm {
    fn selected_count(&self) -> String {
        let styles = self.selection.roles.len();
        let label = if styles == 1 {
            tl!("1 style selected").to_owned()
        } else {
            crate::i18n::fmt(tl!("{count} styles selected"), &[("count", &styles.to_string())])
        };
        let theme = match (self.selection.colors, self.selection.fonts) {
            _ if self.save => tl!("Theme included"),
            (true, true) => tl!("Colors and fonts"),
            (true, false) => tl!("Colors only"),
            (false, true) => tl!("Fonts only"),
            _ => tl!("Keep document theme"),
        };
        format!("{label} · {theme}")
    }

    fn enabled(&self) -> bool {
        self.error.is_none()
            && self.guide.plan.selection.as_ref() == Some(&self.selection)
            && if self.save {
                !self.selection.roles.is_empty()
            } else {
                !self.selection.is_empty() && (self.guide.changes || self.guide.instructions_changed)
            }
    }

    fn theme(&mut self, ui: &mut Ui) {
        let count = usize::from(self.selection.colors) + usize::from(self.selection.fonts);
        Row::new().gap(Gap::Item).show(ui, |ui, _| {
            disclosure(ui, &mut self.expanded, "theme", tl!("Theme"));
            if let Some(on) = group_check(ui, tl!("Theme"), count, 2, !self.save) {
                self.selection.colors = on;
                self.selection.fonts = on;
            }
            if self.save {
                Text::new(tl!("Required for .wss files")).show(ui);
            } else {
                Text::new(format!("{count} / 2")).show(ui);
            }
            for &rgb in &self.source.colors[4..10] {
                swatch(ui, rgb);
            }
        });
        if self.expanded.contains("theme") {
            Stack::new().pad(Pad::Regular).gap(Gap::Tight).show(ui, |ui, _| {
                Row::new().gap(Gap::Item).show(ui, |ui, _| {
                    Checkbox::new(Bind::bound(&mut self.selection.colors)).label(tl!("Color palette")).enabled(!self.save).show(ui);
                    for &rgb in &self.source.colors {
                        swatch(ui, rgb);
                    }
                });
                Row::new().gap(Gap::Item).show(ui, |ui, _| {
                    Checkbox::new(Bind::bound(&mut self.selection.fonts)).label(tl!("Theme fonts")).enabled(!self.save).show(ui);
                    Text::new(format!("{} · {}", self.source.heading_font, self.source.body_font)).show(ui);
                });
            });
        }
    }

    fn styles(&mut self, ui: &mut Ui, character: bool) {
        let (key, label) = if character { ("character", tl!("Character styles")) } else { ("paragraph", tl!("Paragraph styles")) };
        let rows: Vec<_> = self.guide.plan.styles.iter().filter(|r| r.style_id.is_some() && r.character() == character).collect();
        let roles = &mut self.selection.roles;
        let count = rows.iter().filter(|r| roles.contains(&r.role)).count();
        Row::new().gap(Gap::Item).show(ui, |ui, _| {
            disclosure(ui, &mut self.expanded, key, label);
            if let Some(on) = group_check(ui, label, count, rows.len(), !rows.is_empty()) {
                roles.retain(|key| !rows.iter().any(|r| &r.role == key));
                if on {
                    roles.extend(rows.iter().map(|r| r.role.clone()));
                }
            }
            Text::new(format!("{count} / {}", rows.len())).show(ui);
        });
        if !self.expanded.contains(key) {
            return;
        }
        Stack::new().pad(Pad::Regular).gap(Gap::Tight).show(ui, |ui, _| {
            if rows.is_empty() {
                Text::new(tl!("No matching styles")).show(ui);
            }
            for &row in &rows {
                let name = if row.create { tl!("Body Text (new)") } else { role_name(&row.role) };
                Row::new().gap(Gap::Item).show(ui, |ui, _| {
                    disclosure(ui, &mut self.expanded, &row.role, name);
                    let checked = roles.contains(&row.role);
                    if let Some(&on) = Checkbox::new(Bind::given(checked)).label(name.to_owned()).id_salt(&row.role).show(ui).value() {
                        roles.retain(|r| r != &row.role);
                        if on {
                            roles.push(row.role.clone());
                        }
                    }
                    let summary = summary(row);
                    if !summary.is_empty() {
                        Text::new(summary).show(ui);
                    }
                    if let Some(rgb) = row.color {
                        swatch(ui, rgb);
                        let slot = row.theme_color.map_or_else(|| tl!("Fixed"), |theme| color_name(theme.color));
                        Text::new(format!("{slot} · #{}", rgb.hex())).show(ui);
                    } else if row.automatic_color {
                        Text::new(tl!("Automatic")).show(ui);
                    }
                });
                if self.expanded.contains(&row.role) {
                    Stack::new().pad(Pad::Regular).gap(Gap::Tight).show(ui, |ui, _| {
                        details(ui, row, self.save);
                        paragraph_settings(ui, row, self.save);
                    });
                }
            }
        });
    }

    fn font_summary(&self) -> String {
        match self.guide.substitutions.len() {
            0 if self.guide.font_checks.iter().any(|c| !c.simulated_bold.is_empty()) => tl!("Bold face missing").to_owned(),
            0 => tl!("All font families available").to_owned(),
            1 => tl!("1 missing font").to_owned(),
            n => crate::i18n::fmt(tl!("{count} missing fonts"), &[("count", &n.to_string())]),
        }
    }

    fn missing(&self) -> bool {
        !self.save && !self.guide.substitutions.is_empty()
    }

    fn check_target(&self, app: &WordApp) -> Result<(), Label> {
        if app.has_document() && self.document == app.session.document_id() && self.enabled() {
            Ok(())
        } else {
            Err(tl!("The document or selection changed. Review the guide again.").into())
        }
    }

    fn font_notice(&self, ui: &mut Ui) {
        let missing = &self.guide.substitutions;
        let mut names = missing.iter().take(3).map(|(family, _)| family.as_str()).collect::<Vec<_>>().join(", ");
        if missing.len() > 3 {
            names = crate::i18n::fmt(tl!("{names} and {count} more"), &[("names", &names), ("count", &(missing.len() - 3).to_string())]);
        }
        Notice::new(Tone::Warn, names).title(self.font_summary()).layout(NoticeLayout::Bar).announce(Politeness::Polite).show(ui);
    }

    fn review_fonts(&mut self, ui: &mut Ui, asks: &mut Vec<Asks>) {
        Stack::new().least_width(LeastWidth::Line).gap(Gap::Stack).pad(Pad::Regular).show(ui, |ui, _| {
            if self.missing() {
                Notice::new(Tone::Warn, tl!("Load the original fonts or apply the guide with the substitutes below. Line breaks may change."))
                    .title(self.font_summary())
                    .announce(Politeness::Polite)
                    .show(ui);
            } else {
                Notice::new(Tone::Good, tl!("All requested font families are available.")).announce(Politeness::Polite).show(ui);
            }
            self.fonts(ui, asks, true);
            if let Some(error) = &self.error {
                Notice::new(Tone::Bad, error.clone()).show(ui);
            } else if self.missing() {
                Text::new(tl!("The document keeps the original font names.")).show(ui);
            }
        });
    }

    fn fonts(&mut self, ui: &mut Ui, asks: &mut Vec<Asks>, review: bool) {
        if self.guide.font_checks.is_empty() {
            return;
        }
        Divider::horizontal().show(ui);
        Row::new().gap(Gap::Item).show(ui, |ui, _| {
            if !review {
                Text::new(self.font_summary()).role(TypeRole::BodyStrong).show(ui);
            }
            let load = if review { tl!("Load Fonts…") } else { tl!("Add Font…") };
            if Button::new(load).show(ui).clicked() {
                asks.push(Asks::Run("font.add".into(), json!({})));
            }
            #[cfg(not(target_arch = "wasm32"))]
            if Button::new(tl!("Refresh fonts")).show(ui).clicked() {
                asks.push(Asks::Act(1));
            }
        });
        if let Some(note) = &self.refresh_note {
            Text::new(note.clone()).show(ui);
        }
        for check in &self.guide.font_checks {
            if review && self.missing() && check.shown_as.is_none() && check.simulated_bold.is_empty() {
                continue;
            }
            let font = &check.family;
            let key = format!("font-{font}");
            Row::new().gap(Gap::Item).show(ui, |ui, _| {
                disclosure(ui, &mut self.expanded, &key, font);
                let message = match &check.shown_as {
                    Some(substitute) => crate::i18n::fmt(tl!("{font} · shown as {substitute}"), &[("font", font), ("substitute", substitute)]),
                    None if !check.simulated_bold.is_empty() => crate::i18n::fmt(tl!("{font} · simulated bold"), &[("font", font)]),
                    None => crate::i18n::fmt(tl!("{font} · available"), &[("font", font)]),
                };
                Text::new(message).show(ui);
            });
            if self.expanded.contains(&key) {
                Stack::new().pad(Pad::Regular).gap(Gap::Tight).show(ui, |ui, _| {
                    let mut uses: Vec<_> = check
                        .theme_roles
                        .iter()
                        .map(|role| match role {
                            FontRole::Major => tl!("Theme headings"),
                            FontRole::Minor => tl!("Theme body"),
                        })
                        .collect();
                    uses.extend(check.roles.iter().map(|key| role_name(key)));
                    Text::new(uses.join(", ")).show(ui);
                    if !check.simulated_bold.is_empty() {
                        let names = check.simulated_bold.iter().map(|r| role_name(r)).collect::<Vec<_>>().join(", ");
                        Text::new(crate::i18n::fmt(tl!("WordCraft will simulate bold for {styles}."), &[("styles", &names)])).show(ui);
                    }
                    let mut linked = false;
                    for role in &check.theme_roles {
                        let Some(source) = self.guide.plan.font_sources.get(role) else { continue };
                        if check.theme_roles.len() > 1 {
                            Text::new(match role {
                                FontRole::Major => tl!("Theme headings"),
                                FontRole::Minor => tl!("Theme body"),
                            })
                            .role(TypeRole::BodyStrong)
                            .show(ui);
                        }
                        if let Some(fallback) = &source.fallback {
                            Text::new(crate::i18n::fmt(tl!("Suggested by the guide · {font}"), &[("font", fallback)])).show(ui);
                        }
                        if let Some(notes) = &source.install_notes {
                            Text::new(crate::i18n::fmt(tl!("Guide notes · {notes}"), &[("notes", notes)])).show(ui);
                        }
                        if let Some(raw) = &source.publisher_url {
                            linked |= publisher_button(ui, raw, true);
                        }
                    }
                    if !linked && let Some(url) = &check.publisher_url {
                        if check.restricted {
                            Text::new(tl!("Check the publisher’s licence restrictions before use.")).show(ui);
                        }
                        linked = publisher_button(ui, url, false);
                    }
                    if !check.store_styles.is_empty() {
                        let styles =
                            check.store_styles.iter().map(|s| if s == "Bold" { tl!("Bold") } else { tl!("Regular") }).collect::<Vec<_>>().join(", ");
                        Text::new(crate::i18n::fmt(
                            tl!("Find {font} in the launcher’s Fonts tab ({styles}). Make it available to all apps."),
                            &[("font", font), ("styles", &styles)],
                        ))
                        .show(ui);
                    } else if !linked && (check.shown_as.is_some() || !check.simulated_bold.is_empty()) {
                        Text::new(tl!("Ask the designer for a licensed font file.")).show(ui);
                    }
                });
            }
        }
    }

    fn recheck(&mut self, app: &mut WordApp, refresh: bool) {
        self.error = None;
        self.refresh_note = None;
        if self.save {
            self.guide.plan.selection = Some(self.selection.clone());
        } else {
            self.font_generation = wordcraft_fonts::FontDb::global().generation();
            match self.source.preview(&app.session, Some(self.selection.clone())) {
                Ok(preview) => self.guide = preview,
                Err(error) => {
                    self.guide.plan.selection = Some(self.selection.clone());
                    self.error = Some(error.to_string());
                }
            }
        }
        let summary = if self.save || self.guide.font_checks.is_empty() {
            self.selected_count()
        } else {
            if refresh && !self.guide.substitutions.is_empty() {
                self.refresh_note = Some(tl!("Some fonts are still missing. You can apply the guide with the substitutes shown.").to_owned());
            }
            format!("{} · {}", self.selected_count(), self.font_summary())
        };
        crate::announce::say(app, self.error.clone().unwrap_or(summary));
    }

    fn warnings(&mut self, ui: &mut Ui, asks: &mut Vec<Asks>) {
        for row in self.source.styles.iter().filter(|r| r.style_id.is_none()) {
            Checkbox::new(Bind::given(false))
                .label(format!("{} · {}", role_name(&row.role), tl!("No matching document style")))
                .enabled(false)
                .show(ui);
        }
        if self.save {
            if !self.source.font_sources.is_empty() {
                Divider::horizontal().show(ui);
                Row::new().gap(Gap::Item).show(ui, |ui, _| {
                    disclosure(ui, &mut self.expanded, "fontSources", tl!("Font instructions"));
                    Text::new(tl!("Font instructions included")).show(ui);
                });
                if self.expanded.contains("fontSources") {
                    for (role, source) in &self.source.font_sources {
                        let family = match role {
                            FontRole::Major => &self.source.heading_font,
                            FontRole::Minor => &self.source.body_font,
                        };
                        Text::new(family.clone()).role(TypeRole::BodyStrong).show(ui);
                        for field in [&source.publisher_url, &source.install_notes, &source.fallback].into_iter().flatten() {
                            Text::new(field.clone()).show(ui);
                        }
                    }
                }
            }
            return;
        }
        self.fonts(ui, asks, false);
        if !self.guide.affected.is_empty() {
            let count = self.guide.affected.len();
            let label = if count == 1 {
                tl!("1 other style may change").to_owned()
            } else {
                crate::i18n::fmt(tl!("{count} other styles may change"), &[("count", &count.to_string())])
            };
            Divider::horizontal().show(ui);
            Row::new().gap(Gap::Item).show(ui, |ui, _| {
                disclosure(ui, &mut self.expanded, "affected", tl!("Linked and inherited styles"));
                Text::new(label.clone()).show(ui);
            });
            if self.expanded.contains("affected") {
                Text::new(crate::i18n::fmt(
                    tl!("These styles use linked colors or inherit from Normal. Their appearance may change even when unchecked. {styles}"),
                    &[("styles", &self.guide.affected.join(", "))],
                ))
                .show(ui);
            }
        }
    }
}

// A separate form keeps the host from replacing the selection dialog when
// opening the review. Back, Escape and a cancelled picker never apply the guide.
#[derive(Clone, Default, Deserialize, PartialEq, Serialize)]
struct FontReview(StyleGuideForm);

impl WordForm for FontReview {
    fn key(&self) -> &'static str {
        "styleGuideFonts"
    }

    fn title(&self) -> Label {
        tl!("Review Fonts").into()
    }

    fn ok_label(&self) -> Option<Label> {
        Some(if self.0.missing() { tl!("Use Substitutions").into() } else { tl!("Apply Style Guide").into() })
    }

    fn cancel_label(&self) -> Option<Label> {
        Some(tl!("Back").into())
    }

    fn body(&mut self, ui: &mut Ui, _cx: &mut FormCx<'_, '_>, asks: &mut Vec<Asks>) -> bool {
        self.0.review_fonts(ui, asks);
        self.0.enabled()
    }

    fn prepare_mut(&mut self, app: &mut WordApp) {
        self.0.prepare_mut(app);
    }

    fn check(&self, app: &WordApp) -> Result<(), Label> {
        self.0.check_target(app)
    }

    fn commands(&self) -> Vec<(String, Value)> {
        self.0.commands()
    }

    fn applied(&mut self, app: &mut WordApp, filed: Filed, outcome: Result<&[Value], &str>) {
        self.0.applied(app, filed, outcome);
        if filed == Filed::Ok && outcome.is_ok() {
            app.dialog_host.close_by_id(dialog_id(self.0.key()));
        }
    }
}

impl WordForm for StyleGuideForm {
    fn key(&self) -> &'static str {
        if self.save { "saveStyleGuide" } else { "styleGuide" }
    }

    fn title(&self) -> Label {
        if self.save { tl!("Save Style Guide").into() } else { tl!("Load Style Guide").into() }
    }

    fn ok_label(&self) -> Option<Label> {
        Some(if self.save { tl!("Save…").into() } else { tl!("Apply Style Guide").into() })
    }

    fn buttons(&self) -> FormButtons {
        if self.missing() { FormButtons::Close } else { FormButtons::OkCancel }
    }

    fn cancel_label(&self) -> Option<Label> {
        self.missing().then(|| tl!("Cancel").into())
    }

    fn extra_buttons(&self) -> Vec<FooterButton> {
        if self.missing() {
            vec![FooterButton::new(tl!("Review Fonts…"), DialogRole::Accept).enabled(self.enabled()).stays_open(true)]
        } else {
            Vec::new()
        }
    }

    fn collection_body(&self) -> bool {
        true
    }

    fn body(&mut self, ui: &mut Ui, _cx: &mut FormCx<'_, '_>, asks: &mut Vec<Asks>) -> bool {
        Stack::new().least_width(LeastWidth::Line).gap(Gap::Stack).pad(Pad::Regular).show(ui, |ui, _| {
            Text::new(self.source.name.clone()).role(TypeRole::Heading).show(ui);
            if self.missing() {
                self.font_notice(ui);
            }
            if self.source.styles.iter().all(|r| r.style_id.is_none()) {
                Text::new(tl!("No styles in this guide match the document.")).show(ui);
                self.warnings(ui, asks);
                return;
            }
            Row::new().gap(Gap::Item).show(ui, |ui, _| {
                if Button::new(tl!("Select all")).show(ui).clicked() {
                    self.selection = self.source.all();
                }
                if Button::new(tl!("Clear")).show(ui).clicked() {
                    self.selection = GuideSelection { colors: self.save, fonts: self.save, ..Default::default() };
                }
            });
            Stack::new().fill_width().scroll(Scroll::vertical()).gap(Gap::Item).show(ui, |ui, _| {
                self.theme(ui);
                Divider::horizontal().show(ui);
                self.styles(ui, false);
                Divider::horizontal().show(ui);
                self.styles(ui, true);
                self.warnings(ui, asks);
            });
            Divider::horizontal().show(ui);
            Text::new(self.selected_count()).role(TypeRole::BodyStrong).show(ui);
            if let Some(error) = &self.error {
                Text::new(error.clone()).show(ui);
            } else if !self.save && !self.selection.is_empty() && !self.guide.changes && self.guide.plan.selection.as_ref() == Some(&self.selection) {
                let note = if self.guide.instructions_changed {
                    tl!("Only the font instructions for this session will change.")
                } else {
                    tl!("The selected settings are already applied.")
                };
                Text::new(note).show(ui);
            }
        });
        if self.guide.plan.selection.as_ref() != Some(&self.selection) {
            asks.push(Asks::Act(0));
            ui.ctx().request_repaint();
        }
        self.enabled()
    }

    fn check(&self, app: &WordApp) -> Result<(), Label> {
        self.check_target(app)?;
        if self.missing() {
            return Err(tl!("Review the missing fonts before applying the guide.").into());
        }
        Ok(())
    }

    fn commands(&self) -> Vec<(String, Value)> {
        if self.save { Vec::new() } else { vec![("design.applyStyleGuide".into(), json!(self.guide.plan))] }
    }

    fn prepare_mut(&mut self, app: &mut WordApp) {
        // Add Font and other windows can change the font database during
        // this dialog. Keep the original plan, selection and disclosure IDs.
        if !self.save && self.document == app.session.document_id() && self.font_generation != wordcraft_fonts::FontDb::global().generation() {
            self.recheck(app, true);
        }
    }

    fn applied(&mut self, app: &mut WordApp, filed: Filed, outcome: Result<&[Value], &str>) {
        if let Filed::Extra(0) = filed
            && self.missing()
            && self.enabled()
            && self.document == app.session.document_id()
        {
            // The picker and Back leave the selection and disclosure state in the parent.
            let mut review = self.clone();
            review.refresh_note = None;
            open_form(app, Some(dialog_id(self.key())), FontReview(review));
        } else if let Filed::Act(action) = filed {
            if action == 1
                && let Err(error) = app.run("font.refresh", json!({}))
            {
                self.refresh_note = Some(error.clone());
                crate::announce::say(app, error);
                return;
            }
            self.recheck(app, action == 1);
        } else if matches!(filed, Filed::Ok) && outcome.is_ok() {
            if self.save {
                pick(app, Some(self.selection.roles.clone()));
                return;
            }
            let message = tl!("Applied the style guide.");
            app.status(message);
            crate::announce::say(app, message.to_string());
        }
    }
}

fn publisher_button(ui: &mut Ui, raw: &str, from_guide: bool) -> bool {
    let Some((host, url)) = publisher_link(raw) else {
        Text::new(tl!("This link is unavailable. Ask the designer for a valid HTTPS address.")).show(ui);
        return false;
    };
    let label = if from_guide { tl!("Open guide link · {host}") } else { tl!("Open publisher page · {host}") };
    if Button::new(crate::i18n::fmt(label, &[("host", &host)])).tooltip(url.clone()).show(ui).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
    }
    true
}

fn disclosure(ui: &mut Ui, expanded: &mut BTreeSet<String>, key: &str, name: &str) {
    let label = crate::i18n::fmt(tl!("{name} details"), &[("name", name)]);
    if let Some(&on) = Disclosure::new(Bind::given(expanded.contains(key))).label(label).id_salt(("details", key)).show(ui).value() {
        if on {
            expanded.insert(key.to_owned());
        } else {
            expanded.remove(key);
        }
    }
}

fn group_check(ui: &mut Ui, label: &str, count: usize, total: usize, enabled: bool) -> Option<bool> {
    let check = if count > 0 && count < total { Mixed::Mixed } else { Mixed::Same(count > 0) };
    Checkbox::new(Bind::given(check)).label(label.to_string()).enabled(enabled).id_salt(("group", label)).show(ui).value().copied()
}

fn summary(row: &GuideStyle) -> String {
    let mut parts = Vec::new();
    if let Some(font) = &row.font {
        parts.push(font.clone());
    }
    if row.bold == Some(true) {
        parts.push(tl!("Bold").to_owned());
    }
    if let Some(size) = row.size_pt {
        parts.push(points(size));
    }
    if parts.is_empty() && row.paragraph.is_some() {
        parts.push(tl!("Paragraph settings").to_owned());
    }
    parts.join(" · ")
}

fn details(ui: &mut Ui, row: &GuideStyle, save: bool) {
    let current = row.current.as_ref().filter(|_| !save);
    let mut field = |label: &str, old: Option<String>, new: String| {
        let change = match old {
            Some(v) if v != new => format!("{v} → {new}"),
            _ => new,
        };
        Text::new(format!("{label} · {change}")).show(ui);
    };
    if let Some(font) = &row.font {
        field(tl!("Font"), current.map(|c| c.font.clone()), font.clone());
    }
    if let Some(bold) = row.bold {
        let weight = |v: bool| if v { tl!("Bold").to_owned() } else { tl!("Regular").to_owned() };
        field(tl!("Weight"), current.map(|c| weight(c.bold)), weight(bold));
    }
    if let Some(size) = row.size_pt {
        field(tl!("Size"), current.map(|c| points(c.size_pt)), points(size));
    }
    if row.color.is_some() || row.automatic_color {
        let color = |v: Option<wordcraft_doc::Rgb>| v.map_or_else(|| tl!("Automatic").to_owned(), |rgb| format!("#{}", rgb.hex()));
        field(tl!("Color"), current.map(|c| color(c.color)), color(row.color));
    }
}

fn paragraph_settings(ui: &mut Ui, row: &GuideStyle, save: bool) {
    let (Some(old), Some(new)) = (row.current_paragraph, row.paragraph) else { return };
    let mut fields = Vec::new();
    let mut add = |name: &str, from: String, to: String| {
        fields.push(if save || from == to { format!("{name} {to}") } else { format!("{name} {from} → {to}") });
    };
    if let (Some(before), Some(after)) = (old.alignment, new.alignment) {
        add(tl!("Alignment"), alignment(before).into(), alignment(after).into());
    }
    if let (Some(before), Some(after)) = (old.line_spacing, new.line_spacing) {
        add(tl!("Line spacing"), line_spacing(before), line_spacing(after));
    }
    for (label, before, after) in [
        (tl!("Before"), old.space_before_pt, new.space_before_pt),
        (tl!("After"), old.space_after_pt, new.space_after_pt),
        (tl!("Left indent"), old.left_indent_pt, new.left_indent_pt),
        (tl!("Right indent"), old.right_indent_pt, new.right_indent_pt),
    ] {
        if let Some(value) = after {
            let from = match before {
                Some(n) if n != value => n.to_string(),
                Some(n) => points(n as f32),
                None => tl!("Automatic").to_string(),
            };
            add(label, from, points(value as f32));
        }
    }
    if new.first_line_indent_pt.is_some() || new.hanging_indent_pt.is_some() {
        let indent = |p: Paragraph| {
            if let Some(n) = p.hanging_indent_pt.filter(|n| *n != 0.0) {
                format!("{} {}", tl!("Hanging"), points(n as f32))
            } else if let Some(n) = p.first_line_indent_pt.filter(|n| *n != 0.0) {
                format!("{} {}", tl!("First line"), points(n as f32))
            } else {
                tl!("None").to_string()
            }
        };
        add(tl!("Special indent"), indent(old), indent(new));
    }
    let name = if row.create { tl!("Body Text (new)") } else { role_name(&row.role) };
    Text::new(format!("{name} · {}", fields.join(" · "))).show(ui);
}

fn alignment(value: Alignment) -> &'static str {
    match value {
        Alignment::Left => tl!("Left"),
        Alignment::Center => tl!("Center"),
        Alignment::Right => tl!("Right"),
        Alignment::Justify => tl!("Justify"),
        Alignment::Distribute => tl!("Distribute"),
    }
}

fn line_spacing(value: LineSpacing) -> String {
    match value {
        LineSpacing::Multiple(n) => format!("{}%", (n * 10000.0).round() / 100.0),
        LineSpacing::Exactly(n) => format!("{} {}", tl!("Exactly"), points(n as f32)),
        LineSpacing::AtLeast(n) => format!("{} {}", tl!("At least"), points(n as f32)),
    }
}

fn swatch(ui: &mut Ui, rgb: wordcraft_doc::Rgb) {
    let color = super::dialogs_para::srgba(rgb);
    Icon::new(IconSpec::swatch(color)).label(format!("#{}", rgb.hex())).show(ui);
}

fn color_name(color: wordcraft_doc::props::ThemeColor) -> &'static str {
    use wordcraft_doc::props::ThemeColor;
    match color {
        ThemeColor::Dark1 => tl!("Dark 1"),
        ThemeColor::Dark2 => tl!("Dark 2"),
        ThemeColor::Light1 => tl!("Light 1"),
        ThemeColor::Light2 => tl!("Light 2"),
        ThemeColor::Accent1 => tl!("Accent 1"),
        ThemeColor::Accent2 => tl!("Accent 2"),
        ThemeColor::Accent3 => tl!("Accent 3"),
        ThemeColor::Accent4 => tl!("Accent 4"),
        ThemeColor::Accent5 => tl!("Accent 5"),
        ThemeColor::Accent6 => tl!("Accent 6"),
        ThemeColor::Hyperlink => tl!("Hyperlink"),
        ThemeColor::FollowedHyperlink => tl!("Followed Hyperlink"),
        ThemeColor::Background1 => tl!("Background 1"),
        ThemeColor::Background2 => tl!("Background 2"),
        ThemeColor::Text1 => tl!("Text 1"),
        ThemeColor::Text2 => tl!("Text 2"),
    }
}

fn points(size: f32) -> String {
    crate::i18n::fmt(tl!("{size} pt"), &[("size", &size.to_string())])
}

fn role_name(role: &str) -> &str {
    match role {
        "title" => tl!("Title"),
        "subtitle" => tl!("Subtitle"),
        "heading1" => tl!("Heading 1"),
        "heading2" => tl!("Heading 2"),
        "heading3" => tl!("Heading 3"),
        "body" | "normal" => tl!("Normal"),
        "bodyText" => tl!("Body Text"),
        "caption" => tl!("Caption"),
        "quote" => tl!("Quote"),
        "emphasis" => tl!("Emphasis"),
        "strong" => tl!("Strong"),
        "hyperlink" => tl!("Hyperlink"),
        "visitedHyperlink" => tl!("Followed Hyperlink"),
        _ => role,
    }
}
