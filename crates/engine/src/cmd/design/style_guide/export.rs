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

fn snapshot(s: &Session, name: &str) -> Result<Value, CmdError> {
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
        if target_id(s, role).is_none() {
            continue;
        }
        let mut row = json!({});
        let chr = if kind == StyleKind::Paragraph {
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
    if styles == json!({}) {
        return Err(CmdError::Failed("No supported named styles to save.".into()));
    }
    Ok(json!({"schemaVersion":1, "name":name, "theme":{"fonts":{"major":major,"minor":minor},"colors":colors}, "styles":styles}))
}

pub(in crate::cmd::design) fn save_guide(s: &mut Session, params: &Value) -> CmdResult {
    let path = crate::p::req_str(params, "path")?;
    let file = std::path::Path::new(path);
    if !file.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("wss")) {
        return Err(CmdError::Params("choose a .wss file for the style guide".into()));
    }
    let name = file.file_stem().and_then(|s| s.to_str()).unwrap_or_default().trim();
    let guide = snapshot(s, name)?;
    let bytes = serde_json::to_vec_pretty(&guide).map_err(|e| CmdError::Failed(e.to_string()))?;
    // Enforce the same size, palette and role constraints as Load before replacing a file.
    let checked = craft_style_guide::load(bytes.as_slice(), |_| -> std::io::Result<std::io::Empty> {
        Err(std::io::Error::other("a saved guide must be self-contained"))
    })
    .map_err(|e| CmdError::Failed(e.to_string()))?;
    crate::io::write_file(path, &bytes).map_err(CmdError::Failed)?;
    Ok(json!({"path":path, "name":name, "styles":checked.styles.len()}))
}
