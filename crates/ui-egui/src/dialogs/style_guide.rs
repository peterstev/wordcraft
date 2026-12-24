//! Preview a guide and apply its theme and named styles in one edit.

use craft::behavior::ColumnWidth;
use craft::ui::contract::{Gap, Pad, Props as _, Show as _, ShowContainer as _};
use craft::ui::dialog::DialogId;
use craft::ui::display::{Divider, Icon, Text};
use craft::ui::layout_components::{Grid, Row, Stack};
use craft::ui::patterns::form_dialogs::FormCx;
use craft::ui::primitives::IconSpec;
use craft::ui::runtime::env::Label;
use craft::ui::style::TypeRole;
use egui::Ui;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wordcraft_engine::cmd::design::style_guide::{GUIDE_EXTENSIONS, GuidePreview};

use super::host::{Asks, Filed, WordForm, open_form};
use crate::WordApp;
use crate::file_dialogs::AfterPick;

pub(crate) fn open(app: &mut WordApp, name: &str, params: &Value, parent: Option<DialogId>) -> Option<DialogId> {
    if !app.has_document() {
        return None;
    }
    let save = name == "saveStyleGuide";
    let mut request = if save {
        craft::host::PickRequest::save("styleGuide")
            .title(tl!("Save Style Guide"))
            .file_name(format!("{}.wss", app.title_stem()))
            .suggested_extension("wss")
            .filter(tl!("Style guides"), &["wss"])
    } else {
        if let Some(path) = params.get("path").and_then(Value::as_str) {
            return preview_path(app, path, parent).ok();
        }
        craft::host::PickRequest::open("styleGuide").title(tl!("Load Style Guide")).filter(tl!("Style guides"), GUIDE_EXTENSIONS)
    };
    if let Some(folder) = app.session.path.as_deref().and_then(std::path::Path::parent) {
        request = request.directory(folder);
    }
    let _ = app.ask_file(request, AfterPick::StyleGuide { document: app.session.document_id(), save });
    None
}

pub(crate) fn preview_path(app: &mut WordApp, path: &str, parent: Option<DialogId>) -> Result<DialogId, String> {
    let value = app.run("design.readStyleGuide", json!({"path": path}))?;
    let guide = serde_json::from_value(value).map_err(|error| error.to_string())?;
    let dialog = open_form(app, parent, StyleGuideForm { guide, document: app.session.document_id() });
    Ok(dialog)
}

#[derive(Clone, Default, Deserialize, PartialEq, Serialize)]
struct StyleGuideForm {
    guide: GuidePreview,
    document: u64,
}

impl WordForm for StyleGuideForm {
    fn key(&self) -> &'static str {
        "styleGuide"
    }

    fn title(&self) -> Label {
        tl!("Style Guide").into()
    }

    fn ok_label(&self) -> Option<Label> {
        Some(tl!("Apply Style Guide").into())
    }

    fn body(&mut self, ui: &mut Ui, _cx: &mut FormCx<'_, '_>, _asks: &mut Vec<Asks>) -> bool {
        let plan = &self.guide.plan;
        let missing = plan.styles.iter().filter(|row| row.style_id.is_none()).map(|row| role_name(&row.role)).collect::<Vec<_>>();
        Stack::new().gap(Gap::Stack).pad(Pad::Regular).show(ui, |ui, _| {
            Text::new(plan.name.clone()).role(TypeRole::Heading).show(ui);
            if missing.len() == plan.styles.len() {
                Text::new(tl!("No styles in this guide match the document.")).show(ui);
                return;
            }
            Grid::new(&[ColumnWidth::Content; 4]).gap(Gap::Item).show(ui, |ui, _| {
                for title in [tl!("Document Style"), tl!("Font"), tl!("Size"), tl!("Color")] {
                    Text::new(title).role(TypeRole::BodyStrong).show(ui);
                }
                for row in plan.styles.iter().filter(|r| r.style_id.is_some()) {
                    let target = self.guide.sizes.iter().find(|item| item.role == row.role).and_then(|item| item.target.as_ref());
                    let name = if row.create { tl!("Body Text (new)") } else { target.map_or_else(|| role_name(&row.role), |t| t.name.as_str()) };
                    Text::new(name.to_string()).show(ui);
                    let mut font = row.font.clone().unwrap_or_else(|| if row.bold.is_some() { tl!("Inherited").into() } else { "—".into() });
                    if row.bold == Some(true) {
                        font = crate::i18n::fmt(tl!("{font} Bold"), &[("font", &font)]);
                    }
                    Text::new(font).show(ui);
                    let size = match (row.size_pt, target) {
                        (Some(size), Some(old)) if size != old.current_size_pt => {
                            format!("{} → {}", points(old.current_size_pt), points(size))
                        }
                        (Some(size), _) => points(size),
                        _ => "—".to_string(),
                    };
                    Text::new(size).show(ui);
                    if row.automatic_color {
                        Text::new(tl!("Automatic")).show(ui);
                    } else if let Some(rgb) = row.color {
                        Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                            swatch(ui, rgb);
                            let slot = row.theme_color.map_or_else(|| tl!("Fixed"), |theme| color_name(theme.color));
                            Text::new(format!("{slot} · #{}", rgb.hex())).show(ui);
                        });
                    } else {
                        Text::new("—").show(ui);
                    }
                }
            });
            Divider::horizontal().show(ui);
            Row::new().gap(Gap::Item).show(ui, |ui, _| {
                Text::new(tl!("Theme accents")).role(TypeRole::BodyStrong).show(ui);
                for &rgb in &self.guide.accents {
                    swatch(ui, rgb);
                }
            });
            if !missing.is_empty() {
                Text::new(crate::i18n::fmt(tl!("Unmapped styles · {styles}"), &[("styles", &missing.join(", "))])).show(ui);
            }
            for (font, substitute) in &self.guide.substitutions {
                Text::new(crate::i18n::fmt(
                    tl!("{font} is unavailable. WordCraft will display {substitute}."),
                    &[("font", font), ("substitute", substitute)],
                ))
                .show(ui);
            }
            if !self.guide.changes {
                Text::new(tl!("This guide is already applied.")).show(ui);
            }
        });
        self.guide.changes
    }

    fn check(&self, app: &WordApp) -> Result<(), Label> {
        if app.has_document() && self.document == app.session.document_id() {
            Ok(())
        } else {
            Err(tl!("The document changed. Open the guide again to see the current styles.").into())
        }
    }

    fn commands(&self) -> Vec<(String, Value)> {
        vec![("design.applyStyleGuide".into(), json!(self.guide.plan))]
    }

    fn applied(&mut self, app: &mut WordApp, filed: Filed, outcome: Result<&[Value], &str>) {
        if matches!(filed, Filed::Ok) && outcome.is_ok() {
            let message = tl!("Applied the style guide.");
            app.status(message);
            crate::announce::say(app, message.to_string());
        }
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
