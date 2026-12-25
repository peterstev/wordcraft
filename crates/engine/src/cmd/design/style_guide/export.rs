//! A self-contained page style snapshot. No document text, direct formatting or file references.

use craft_drawingml::color::SchemeSlot;
use serde_json::{Value, json};
use wordcraft_doc::{CharProps, Settings, StyleKind, TextColor};

use super::{ROLES, page_size, target_id};
use crate::{CmdError, CmdResult, Session};

fn linked_color(chr: &CharProps, settings: &Settings) -> Option<Value> {
    let source = chr.color_sources.as_ref()?.color?;
    let map = settings.theme_color_map.as_ref();
    let theme = source.theme;
    if !source.holds(chr.color) || theme.resolve(&settings.theme_colors, map).map(TextColor::Rgb) != chr.color {
        return None;
    }
    let slot = SchemeSlot::THEME.get(theme.color.scheme_index(map))?;
    let mut color = json!({"slot":slot.xml_name()});
    // DOCX stores the retained luminance as a byte. The guide uses 100000ths.
    if let Some(byte) = theme.tint.or(theme.shade) {
        let scale = (u32::from(byte) * 100_000 + 127) / 255;
        color["lumMod"] = json!(scale);
        if theme.tint.is_some() {
            color["lumOff"] = json!(100_000 - scale);
        }
    }
    Some(color)
}

fn snapshot(s: &Session, name: &str, roles: Option<&[String]>, omitted: &mut Vec<String>) -> Result<Value, CmdError> {
    let settings = &s.doc.settings;
    let sheet = &s.doc.styles;
    let major = &settings.major_font;
    let minor = &settings.minor_font;
    let mut colors = json!({});
    for (slot, rgb) in SchemeSlot::THEME.iter().zip(&settings.theme_colors) {
        colors[slot.xml_name()] = json!(format!("#{}", rgb.hex()));
    }
    let mut styles = json!({});
    for &(role, id, kind) in ROLES {
        if roles.is_some_and(|r| !r.iter().any(|key| key == role)) || target_id(s, role).is_none() {
            continue;
        }
        let mut row = json!({});
        let chr = if kind == StyleKind::Paragraph {
            if let Some(style) = sheet.get(id) {
                let paragraph = super::paragraph::snapshot(&style.para, role, omitted);
                if paragraph != Default::default() {
                    row["paragraph"] = json!(paragraph);
                }
            }
            let resolved = sheet.resolve_char(Some(id), &CharProps::default());
            row["page"] = json!({"sizePt":page_size(role, resolved.size)?});
            sheet.para_style_props(id).1
        } else {
            // A character style inherits from the surrounding paragraph. Capture
            // just its own attributes and its base styles, never the selection.
            let mut chr = CharProps::default();
            for style in sheet.chain(id) {
                chr.overlay(&style.chr);
            }
            if let Some(size) = chr.size {
                row["page"] = json!({"sizePt":page_size(role, size)?});
            }
            chr
        };
        if let Some(font) = chr.font.as_ref() {
            let heading = font == major && (major != minor || role.starts_with("heading") || role == "title");
            let family = if heading { "major" } else { "minor" };
            row["font"] = json!({"themeRole":family,"weight":if chr.bold == Some(true) {700} else {400}});
            if font != major && font != minor {
                row["font"]["faceName"] = json!(font);
            }
        } else if let Some(bold) = chr.bold {
            row["bold"] = json!(bold);
        }
        if let Some(color) = linked_color(&chr, settings) {
            row["color"] = color;
        } else if let Some(TextColor::Rgb(rgb)) = chr.color {
            row["color"] = json!({"rgb":format!("#{}",rgb.hex())});
        } else if chr.color == Some(TextColor::Auto) || kind == StyleKind::Paragraph {
            row["automaticColor"] = json!(true);
        }
        if row != json!({}) {
            styles[role] = row;
        }
    }
    if let Some(keys) = roles
        && (keys.is_empty() || keys.len() != styles.as_object().map_or(0, |m| m.len()))
    {
        return Err(CmdError::Params("select one or more distinct, available style roles".into()));
    }
    if styles == json!({}) {
        return Err(CmdError::Failed("No supported named styles to save.".into()));
    }
    let mut guide = json!({"schemaVersion":1, "name":name, "theme":{"fonts":{"major":major,"minor":minor},"colors":colors}, "styles":styles});
    // A subset still exports the complete reference theme. Never infer
    // instructions from a displayed substitute or a link suggested by the app.
    for (role, family, source) in [("major", major, &s.doc.major_font_source), ("minor", minor, &s.doc.minor_font_source)] {
        if let Some(source) = source
            && source.family == *family
        {
            guide["fontSources"][role] = json!(source.advice);
        }
    }
    Ok(guide)
}

fn check(bytes: &[u8]) -> Result<craft_style_guide::Guide, CmdError> {
    // Enforce the same size, palette and role constraints as Load before replacing a file.
    craft_style_guide::load(bytes, |_| -> std::io::Result<std::io::Empty> { Err(std::io::Error::other("a saved guide must be self-contained")) })
        .map_err(|e| CmdError::Failed(e.to_string()))
}

pub(in crate::cmd::design) fn preview_export(s: &mut Session, _: &Value) -> CmdResult {
    let value = snapshot(s, "Document", None, &mut Vec::new())?;
    let bytes = serde_json::to_vec(&value).map_err(|e| CmdError::Failed(e.to_string()))?;
    let preview = super::from_guide(s, check(&bytes)?)?.preview(s, None)?;
    Ok(json!(preview))
}

pub(in crate::cmd::design) fn save_guide(s: &mut Session, params: &Value) -> CmdResult {
    let path = crate::p::req_str(params, "path")?;
    let file = std::path::Path::new(path);
    if !file.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("wss")) {
        return Err(CmdError::Params("choose a .wss file for the style guide".into()));
    }
    let name = file.file_stem().and_then(|s| s.to_str()).unwrap_or_default().trim();
    let mut omitted = Vec::new();
    if params.get("selection").is_some() {
        return Err(CmdError::Params("specify roles for export. The theme is required.".into()));
    }
    let roles =
        params.get("roles").map(|v| serde_json::from_value::<Vec<String>>(v.clone())).transpose().map_err(|e| CmdError::Params(e.to_string()))?;
    let guide = snapshot(s, name, roles.as_deref(), &mut omitted)?;
    let bytes = serde_json::to_vec_pretty(&guide).map_err(|e| CmdError::Failed(e.to_string()))?;
    let checked = check(&bytes)?;
    crate::io::write_file(path, &bytes).map_err(CmdError::Failed)?;
    Ok(json!({"path":path, "name":name, "styles":checked.styles.len(),"omittedParagraphProperties":omitted}))
}
