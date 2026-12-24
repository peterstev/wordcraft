//! Preview and apply document theme settings and named styles in one edit.

use std::collections::HashSet;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wordcraft_doc::props::ThemeRef;
use wordcraft_doc::styles::Style;
use wordcraft_doc::{CharProps, Rgb, StyleKind};

use crate::{CmdError, CmdResult, Session, cmd::para::touch_all};

pub(super) const SIZE_PARAMS: &str =
    r#"{"styles": [{"role": string, "styleId"?: existing paragraph style id (omit for an unmapped role), "sizePt": 1..1638}]} — page sizes only"#;

pub const GUIDE_EXTENSIONS: &[&str] = &["wss", "json"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GuideSizes {
    styles: Vec<GuideSize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GuideSize {
    role: String,
    style_id: Option<String>,
    size_pt: f32,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedSize {
    pub role: String,
    pub size_pt: f32,
    pub target: Option<StyleTarget>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleTarget {
    pub id: String,
    pub name: String,
    pub current_size_pt: f32,
    pub current_complex_size_pt: f32,
    pub changes: bool,
}

#[derive(Clone, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuidePreview {
    #[serde(flatten)]
    pub plan: GuidePlan,
    pub accents: Vec<Rgb>,
    pub sizes: Vec<PlannedSize>,
    pub substitutions: Vec<(String, String)>,
    pub changes: bool,
}

/// Resolved once at preview time. Applying the preview never reopens the guide.
#[derive(Clone, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuidePlan {
    pub name: String,
    pub heading_font: String,
    pub body_font: String,
    pub colors: [Rgb; 12],
    pub styles: Vec<GuideStyle>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GuideStyle {
    pub role: String,
    pub style_id: Option<String>,
    #[serde(default)]
    pub create: bool,
    pub font: Option<String>,
    pub bold: Option<bool>,
    pub color: Option<Rgb>,
    /// The document reference behind the swatch, when DOCX can express the guide color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_color: Option<ThemeRef>,
    #[serde(default)]
    pub automatic_color: bool,
    pub size_pt: Option<f32>,
}

const ROLES: &[(&str, &str, StyleKind)] = &[
    ("title", "Title", StyleKind::Paragraph),
    ("subtitle", "Subtitle", StyleKind::Paragraph),
    ("heading1", "Heading1", StyleKind::Paragraph),
    ("heading2", "Heading2", StyleKind::Paragraph),
    ("heading3", "Heading3", StyleKind::Paragraph),
    ("normal", "Normal", StyleKind::Paragraph),
    ("bodyText", "BodyText", StyleKind::Paragraph),
    ("caption", "Caption", StyleKind::Paragraph),
    ("quote", "Quote", StyleKind::Paragraph),
    ("emphasis", "Emphasis", StyleKind::Character),
    ("strong", "Strong", StyleKind::Character),
    ("hyperlink", "Hyperlink", StyleKind::Character),
    ("visitedHyperlink", "FollowedHyperlink", StyleKind::Character),
];

fn target_id(s: &Session, role: &str) -> Option<&'static str> {
    // Older guides called Normal "body". Export only the canonical roles.
    let role = if role == "body" { "normal" } else { role };
    let &(_, id, kind) = ROLES.iter().find(|(name, _, _)| *name == role)?;
    s.doc.styles.get(id).filter(|style| style.kind == kind).map(|_| id)
}

// Only an explicit bodyText request can add a style. Leave ambiguous names and
// conflicting IDs unmapped, including a character style using the same name.
fn guide_target(s: &Session, role: &str) -> (Option<&'static str>, bool) {
    let id = target_id(s, role);
    if role == "bodyText"
        && id.is_none()
        && target_id(s, "normal").is_some()
        && s.doc.styles.find("BodyText").is_none()
        && s.doc.styles.find("Body Text").is_none()
    {
        return (Some("BodyText"), true);
    }
    (id, false)
}

impl GuidePlan {
    fn theme_changed(&self, s: &Session) -> bool {
        let settings = &s.doc.settings;
        settings.theme_name != self.name
            || settings.major_font != self.heading_font
            || settings.minor_font != self.body_font
            || settings.theme_colors != self.colors
    }

    // Check all targets and prepare patches before changing either the theme or the sheet.
    fn edits(&self, s: &Session) -> Result<Vec<Style>, CmdError> {
        if [&self.name, &self.heading_font, &self.body_font].iter().any(|v| v.trim().is_empty()) {
            return Err(CmdError::Params("a guide needs a name and both theme fonts".into()));
        }
        let mut roles = HashSet::new();
        let mut edits = Vec::new();
        for row in &self.styles {
            let key = if row.role == "body" { "normal" } else { row.role.as_str() };
            if !roles.insert(key) {
                return Err(CmdError::Params(format!("duplicate guide role {key:?} (body is an alias for normal)")));
            }
            if row.role.trim().is_empty() || (row.style_id.as_deref(), row.create) != guide_target(s, &row.role) {
                return Err(CmdError::Params(format!("invalid or stale style mapping for {:?}", row.role)));
            }
            let Some(id) = &row.style_id else { continue };
            let mut style = if row.create {
                Style {
                    id: id.clone(),
                    name: "Body Text".into(),
                    based_on: Some("Normal".into()),
                    kind: StyleKind::Paragraph,
                    builtin: true,
                    quick: true,
                    ..Default::default()
                }
            } else {
                s.doc.styles.get(id).cloned().ok_or_else(|| CmdError::Params(format!("missing style {id:?}")))?
            };
            let chr = &mut style.chr;
            if let Some(font) = &row.font {
                if font.trim().is_empty() {
                    return Err(CmdError::Params(format!("empty typeface for {id:?}")));
                }
                chr.font = Some(font.clone());
            }
            if let Some(bold) = row.bold {
                chr.bold = Some(bold);
                chr.bold_cs = Some(bold);
            }
            if row.automatic_color {
                if row.color.is_some() || row.theme_color.is_some() {
                    return Err(CmdError::Params(format!("ambiguous color for {id:?}")));
                }
                chr.set_color(Some(wordcraft_doc::TextColor::Auto));
            }
            if let Some(theme) = row.theme_color
                && (row.color.is_none() || theme.resolve(&self.colors, s.doc.settings.theme_color_map.as_ref()) != row.color)
            {
                return Err(CmdError::Params(format!("stale theme color for {id:?}")));
            }
            if let Some(color) = row.color {
                super::set_style_color(chr, color, row.theme_color);
            }
            if let Some(size) = row.size_pt {
                let size = page_size(&row.role, size)?;
                chr.size = Some(size);
                chr.size_cs = Some(size);
            }
            if s.doc.styles.get(id) != Some(&style) {
                edits.push(style);
            }
        }
        Ok(edits)
    }
}

pub(super) fn apply_guide(s: &mut Session, params: &Value) -> CmdResult {
    let plan: GuidePlan = serde_json::from_value(params.clone()).map_err(|e| CmdError::Params(e.to_string()))?;
    let edits = plan.edits(s)?;
    if !plan.styles.iter().any(|row| row.style_id.is_some()) {
        return Err(CmdError::Params("no guide styles match this document".into()));
    }
    let changed = !edits.is_empty() || plan.theme_changed(s);
    if changed {
        let sheet = Arc::make_mut(&mut s.doc.styles);
        for style in edits {
            sheet.upsert(style);
        }
        let settings = &mut s.doc.settings;
        settings.theme_name = plan.name;
        settings.major_font = plan.heading_font;
        settings.minor_font = plan.body_font;
        settings.theme_colors = plan.colors.to_vec();
        // Existing themed text and styles outside this guide follow the new palette too.
        s.doc.refresh_theme_colors();
        touch_all(s);
    }
    Ok(json!({ "changed": changed }))
}

#[cfg(not(target_arch = "wasm32"))]
mod export;
#[cfg(not(target_arch = "wasm32"))]
pub(super) use export::save_guide;

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn read_guide(s: &mut Session, params: &Value) -> CmdResult {
    use craft_style_guide::load;
    use std::{io, path::Path};

    let path = crate::p::req_str(params, "path")?;
    let file = Path::new(path);
    if !file.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| GUIDE_EXTENSIONS.iter().any(|valid| ext.eq_ignore_ascii_case(valid))) {
        return Err(CmdError::Params("choose a .wss or .json style guide".into()));
    }
    let manifest = crate::io::read_file_capped(path, 1 << 20, "style guide").map_err(CmdError::Failed)?;
    let guide = load(manifest.as_slice(), |filename| {
        let parent = file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        let directory = parent.canonicalize()?;
        let candidate = directory.join(filename).canonicalize()?;
        if !candidate.starts_with(&directory) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "the theme must be inside the guide folder"));
        }
        let filename = candidate.to_str().ok_or(io::Error::new(io::ErrorKind::InvalidInput, "invalid theme filename"))?;
        let bytes = crate::io::read_file_capped(filename, 16 << 20, "guide theme").map_err(io::Error::other)?;
        Ok(io::Cursor::new(bytes))
    })
    .map_err(|error| CmdError::Failed(error.to_string()))?;

    let heading_font = guide.theme.fonts.major.latin;
    let body_font = guide.theme.fonts.minor.latin;
    let colors = guide.theme.colors.colors.map(|c| Rgb(c.r, c.g, c.b));
    let mut styles = Vec::new();
    for (role, style) in guide.styles {
        if style.page.is_none()
            && (style.slide.is_some() || (style.font.is_none() && style.color.is_none() && style.bold.is_none() && !style.automatic_color))
        {
            continue;
        }
        let size_pt = style.page.map(|page| page_size(&role, page.size_pt as f32)).transpose()?;
        let font = style.font.as_ref().map(|font| {
            let family = match font.theme_role {
                craft_style_guide::ThemeFont::Major => &heading_font,
                craft_style_guide::ThemeFont::Minor => &body_font,
            };
            font.face_name.as_ref().unwrap_or(family).clone()
        });
        let bold = style.font.map(|font| font.weight == 700).or(style.bold);
        let map = s.doc.settings.theme_color_map.as_ref();
        let theme_color = style.color.as_ref().and_then(|color| guide_theme_color(color, map));
        // Use the same byte precision as DOCX for both the swatch and the applied color.
        let color = theme_color.and_then(|theme| theme.resolve(&colors, map)).or_else(|| {
            let c = style.color?.resolve(&guide.theme.colors, None);
            Some(Rgb(c.r, c.g, c.b))
        });
        let (target, create) = guide_target(s, &role);
        let style_id = target.map(str::to_owned);
        styles.push(GuideStyle { role, style_id, create, font, bold, color, theme_color, automatic_color: style.automatic_color, size_pt });
    }
    styles.sort_by_key(|row| ROLES.iter().position(|(name, _, _)| *name == row.role).unwrap_or(ROLES.len()));
    let plan = GuidePlan { name: guide.name, heading_font, body_font, colors, styles };
    // Validate even when the palette changes or every style is unmapped.
    let edits = plan.edits(s)?;
    let changes = plan.styles.iter().any(|row| row.style_id.is_some()) && (plan.theme_changed(s) || !edits.is_empty());
    let mut substitutions = Vec::new();
    let mut checked = HashSet::new();
    for font in plan.styles.iter().filter(|row| row.style_id.is_some()).filter_map(|row| row.font.as_ref()) {
        if checked.insert(font)
            && let Some(actual) = crate::cmd::font::shown_as(&s.doc, font)
        {
            substitutions.push((font.clone(), actual));
        }
    }
    // Keep the size-only preview for existing callers of design.readStyleGuide.
    let sizes: Vec<_> = plan
        .styles
        .iter()
        .filter_map(|row| {
            let size = row.size_pt?;
            let style_id = row.style_id.as_ref().filter(|id| s.doc.styles.get(id).is_some_and(|style| style.kind == StyleKind::Paragraph));
            Some(json!({"role": row.role, "styleId": style_id, "sizePt": size}))
        })
        .collect();
    let sizes = plan_sizes(s, &json!({"styles": sizes}))?;
    Ok(json!(GuidePreview { plan, sizes, changes, accents: colors[4..10].to_vec(), substitutions }))
}

/// A guide names a physical color. Find the document name for it without changing
/// the mapping used by existing text. DOCX can store one tint or shade per color;
/// other DrawingML adjustments keep their appearance as fixed colors.
#[cfg(not(target_arch = "wasm32"))]
fn guide_theme_color(reference: &craft_drawingml::style::ColorRef, map: Option<&[u8; 12]>) -> Option<ThemeRef> {
    use craft_drawingml::color::{ColorTransform, SchemeSlot};
    use craft_drawingml::style::ColorBase;
    use wordcraft_doc::props::ThemeColor;

    let ColorBase::Scheme { slot } = reference.base else { return None };
    let index = SchemeSlot::THEME.iter().position(|s| *s == slot)?;
    let color = ThemeColor::ALL.into_iter().find(|c| c.scheme_index(map) == index)?;
    let (mut scale, mut offset) = (100_000, 0);
    for adjustment in &reference.mods {
        match adjustment {
            ColorTransform::LumMod(m) => scale = *m,
            ColorTransform::LumOff(o) => offset = *o,
            _ => return None,
        }
    }
    let byte = u8::try_from((scale * 255 + 50_000) / 100_000).ok()?;
    let (tint, shade) = match offset {
        0 => (None, (scale != 100_000).then_some(byte)),
        o if o == 100_000 - scale => (Some(byte), None),
        _ => return None,
    };
    Some(ThemeRef { color, tint, shade })
}

fn page_size(role: &str, size: f32) -> Result<f32, CmdError> {
    if !(1.0..=1638.0).contains(&size) {
        return Err(CmdError::Params(format!("sizePt for {role:?} must be between 1 and 1638")));
    }
    // DOCX stores font sizes in half points.
    Ok((size * 2.0).round() / 2.0)
}

fn plan_sizes(s: &Session, params: &Value) -> Result<Vec<PlannedSize>, CmdError> {
    let guide: GuideSizes = serde_json::from_value(params.clone()).map_err(|e| CmdError::Params(e.to_string()))?;
    let mut roles = HashSet::new();
    let mut targets = HashSet::new();
    let styles = &s.doc.styles;
    let mut plan = Vec::with_capacity(guide.styles.len());
    for size in &guide.styles {
        if size.role.trim().is_empty() || !roles.insert(&size.role) {
            return Err(CmdError::Params(format!("expected a unique, nonempty guide role, got {:?}", size.role)));
        }
        let size_pt = page_size(&size.role, size.size_pt)?;
        let target = if let Some(id) = &size.style_id {
            let style = styles
                .get(id)
                .filter(|style| style.kind == StyleKind::Paragraph)
                .ok_or_else(|| CmdError::Params(format!("guide role {:?} has no paragraph style with id {id:?}", size.role)))?;
            if !targets.insert(id) {
                return Err(CmdError::Params(format!("paragraph style {id:?} is mapped more than once")));
            }
            let current = styles.resolve_char(Some(id), &CharProps::default());
            Some(StyleTarget {
                id: id.clone(),
                name: style.name.clone(),
                current_size_pt: current.size,
                current_complex_size_pt: current.size_cs,
                changes: style.chr.size != Some(size_pt) || style.chr.size_cs != Some(size_pt),
            })
        } else {
            None
        };
        plan.push(PlannedSize { role: size.role.clone(), size_pt, target });
    }
    Ok(plan)
}

pub(super) fn preview_sizes(s: &mut Session, params: &Value) -> CmdResult {
    Ok(json!({ "styles": plan_sizes(s, params)? }))
}

pub(super) fn apply_sizes(s: &mut Session, params: &Value) -> CmdResult {
    let plan = plan_sizes(s, params)?;
    let mut changed = false;
    for item in &plan {
        if let Some(target) = item.target.as_ref().filter(|target| target.changes) {
            let style = Arc::make_mut(&mut s.doc.styles)
                .get_mut(&target.id)
                .ok_or_else(|| CmdError::Params(format!("no paragraph style with id {:?}", target.id)))?;
            style.chr.size = Some(item.size_pt);
            style.chr.size_cs = Some(item.size_pt);
            changed = true;
        }
    }
    if changed {
        touch_all(s);
    }
    Ok(json!({ "styles": plan }))
}
