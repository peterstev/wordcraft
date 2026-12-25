use serde_json::json;
use wordcraft_doc::{Document, Pos};

use crate::{Session, io};

const PREVIEW: &str = "design.previewGuideSizes";
const APPLY: &str = "design.applyGuideSizes";

#[test]
fn guide_sizes_preview_apply_and_reopen_without_erasing_direct_formatting() {
    let mut doc = Document::from_text("Project outline\nBody with an override");
    let heading = Pos::body(0, 0);
    doc.para_mut(heading.story, &heading.path).unwrap().props.style = Some("Title".into());
    doc.format_range(&Pos::body(1, 0), &Pos::body(1, 4), &|c| c.size = Some(17.0)).unwrap();
    let mut s = Session::new(io::open_bytes("source.docx", &io::save_bytes("source.docx", &doc).unwrap()).unwrap());
    let before = s.doc.clone();
    let depth = s.undo_depth();
    let params = json!({
        "styles": [
            {"role": "title", "styleId": "Title", "sizePt": 26},
            {"role": "body", "styleId": "Normal", "sizePt": 11.2},
            {"role": "caption", "sizePt": 9}
        ]
    });
    let preview = s.run(PREVIEW, &params).unwrap();
    assert_eq!(preview["styles"][0]["target"]["id"], "Title");
    assert_eq!(preview["styles"][0]["target"]["changes"], true);
    assert_eq!(preview["styles"][1]["sizePt"], 11.0);
    assert!(preview["styles"][2]["target"].is_null());
    assert_eq!(s.doc, before);
    assert_eq!(s.undo_depth(), depth);
    assert!(!s.dirty);

    assert_eq!(s.run(APPLY, &params).unwrap(), preview);
    assert_eq!(s.undo_depth(), depth + 1);
    assert!(s.dirty);
    let edited = &s.doc;
    let saved = io::save_bytes("styled.docx", edited).unwrap();
    let reopened = io::open_bytes("styled.docx", &saved).unwrap();
    assert_eq!(reopened.styles.get("Title").unwrap().chr.size, Some(26.0));
    assert_eq!(reopened.styles.get("Normal").unwrap().chr.size, Some(11.0));
    let body = reopened.para_at(&Pos::body(1, 0)).unwrap();
    assert_eq!(body.props_of_char(0).size, Some(17.0));
    assert_eq!(reopened.plain_text(heading.story), before.plain_text(heading.story));

    let repeat = s.run(APPLY, &params).unwrap();
    assert_eq!(repeat["styles"][0]["target"]["changes"], false);
    assert_eq!(s.undo_depth(), depth + 1);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
}

#[test]
fn rejected_guide_size_batches_leave_the_document_as_it_was() {
    let mut s = Session::new(Document::new());
    let before = s.doc.clone();
    let depth = s.undo_depth();
    for rejected in [
        json!({"role": "body", "styleId": "MissingStyle", "sizePt": 11}),
        json!({"role": "body", "styleId": "DefaultParagraphFont", "sizePt": 11}),
        json!({"role": "body", "styleId": "Normal", "sizePt": 0}),
        json!({"role": "body", "styleId": "Title", "sizePt": 11}),
        json!({"role": "title", "styleId": "Normal", "sizePt": 11}),
    ] {
        let params = json!({"styles": [{"role": "title", "styleId": "Title", "sizePt": 26}, rejected]});
        assert!(s.run(PREVIEW, &params).is_err());
        assert!(s.run(APPLY, &params).is_err());
        assert_eq!(s.doc, before);
        assert_eq!(s.undo_depth(), depth);
    }
}

#[test]
fn guide_size_preview_is_available_when_formatting_is_protected() {
    let mut s = Session::new(Document::new());
    s.run("review.restrict", &json!({"formatting": true})).unwrap();
    let before = s.doc.clone();
    let params = json!({"styles": [{"role": "body", "styleId": "Normal", "sizePt": 11}]});
    assert!(s.run(PREVIEW, &params).is_ok());
    assert!(s.run(APPLY, &params).is_err());
    assert_eq!(s.doc, before);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn guide_colors_fonts_and_sizes_apply_together_and_survive_save() {
    use wordcraft_doc::{Rgb, TextColor};

    let mut doc = Document::from_text("A title\nAn override");
    let title = Pos::body(0, 0);
    doc.para_mut(title.story, &title.path).unwrap().props.style = Some("Title".into());
    doc.format_range(&Pos::body(1, 0), &Pos::body(1, 2), &|chr| {
        chr.font = Some("Courier".into());
        chr.color = Some(TextColor::Rgb(Rgb(1, 2, 3)));
    })
    .unwrap();
    let mut s = Session::new(doc);
    let before = s.doc.clone();
    let depth = s.undo_depth();
    let path = std::env::temp_dir().join(format!("wordcraft-style-guide-{}.WSS", std::process::id()));
    let guide = print_guide();
    std::fs::write(&path, guide.to_string()).unwrap();
    let preview = s.run("design.readStyleGuide", &json!({"path":path})).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(before, s.doc);
    assert_eq!(preview["changes"], true);
    let mut invalid = preview.clone();
    invalid["styles"][1]["sizePt"] = json!(0);
    assert!(s.run("design.applyStyleGuide", &invalid).is_err());
    assert_eq!(before, s.doc);
    s.run("design.applyStyleGuide", &preview).unwrap();
    assert_eq!(s.undo_depth(), depth + 1);
    let saved = io::save_bytes("guide.docx", &s.doc).unwrap();
    let reopened = io::open_bytes("guide.docx", &saved).unwrap();
    assert_eq!(reopened.settings.theme_colors, s.doc.settings.theme_colors);
    assert_eq!(reopened.settings.major_font, "Baskerville");
    assert_eq!(reopened.settings.minor_font, "Georgia");
    let heading = &reopened.styles.get("Title").unwrap().chr;
    assert_eq!(heading.font.as_deref(), Some("Baskerville"));
    assert_eq!(heading.bold, Some(true));
    assert_eq!(heading.color, Some(TextColor::Rgb(Rgb(128, 0, 0))));
    assert_eq!(heading.size, Some(32.0));
    assert_eq!(reopened.styles.get("Normal").unwrap().chr.font.as_deref(), Some("Georgia"));
    assert_eq!(reopened.styles.get("Hyperlink").unwrap().chr.color, Some(TextColor::Rgb(Rgb(51, 85, 119))));
    let direct = reopened.para_at(&Pos::body(1, 0)).unwrap().props_of_char(0);
    assert_eq!(direct.font.as_deref(), Some("Courier"));
    assert_eq!(direct.color, Some(TextColor::Rgb(Rgb(1, 2, 3))));
    assert_eq!(s.run("design.applyStyleGuide", &preview).unwrap()["changed"], false);
    assert_eq!(s.undo_depth(), depth + 1);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
    s.run("review.restrict", &json!({"formatting":true})).unwrap();
    assert!(s.run("design.applyStyleGuide", &preview).is_err());
}

#[cfg(not(target_arch = "wasm32"))]
fn print_guide() -> serde_json::Value {
    json!({
        "name":"Print", "schemaVersion":1,
        "theme":{"fonts":{"major":"Baskerville","minor":"Georgia"},
            "colors":{"dk1":"131724","lt1":"FFFFFF","dk2":"435259","lt2":"F8F7F6",
                "accent1":"FF0000","accent2":"106865","accent3":"112233","accent4":"223344",
                "accent5":"334455","accent6":"445566","hlink":"335577","folHlink":"883399"}},
        "styles":{
            "title":{"font":{"themeRole":"major","weight":700},"color":{"slot":"accent1","lumMod":50000},"page":{"sizePt":32}},
            "body":{"font":{"themeRole":"minor"},"color":{"slot":"dk1"},"page":{"sizePt":12}},
            "hyperlink":{"color":{"slot":"hlink"}},
            "custom":{"color":{"slot":"accent2"},"page":{"sizePt":14}}
        }
    })
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn guide_heading_follows_its_accent_after_reopen_and_palette_switch() {
    use wordcraft_doc::props::{ThemeColor, ThemeRef};
    use wordcraft_doc::{Rgb, TextColor};

    let mut doc = Document::from_text("Heading with an override");
    let start = Pos::body(0, 0);
    doc.para_mut(start.story, &start.path).unwrap().props.style = Some("Heading1".into());
    let fixed = Some(TextColor::Rgb(Rgb(0x10, 0x68, 0x65)));
    doc.format_range(&start, &Pos::body(0, 1), &|chr| chr.set_color(fixed)).unwrap();
    std::sync::Arc::make_mut(&mut doc.styles).get_mut("Heading3").unwrap().chr.set_color(fixed);
    let mut s = Session::new(doc);
    let mut guide = print_guide();
    guide["styles"]["heading1"] = json!({"color":{"slot":"accent2"},"page":{"sizePt":22}});
    guide["styles"]["heading2"] = json!({"color":{"slot":"accent6","lumMod":60000,"lumOff":40000}});
    let path = std::env::temp_dir().join(format!("wordcraft-theme-links-{}.wss", std::process::id()));
    std::fs::write(&path, guide.to_string()).unwrap();
    let preview = s.run("design.readStyleGuide", &json!({"path":path})).unwrap();
    std::fs::remove_file(path).unwrap();
    s.run("design.applyStyleGuide", &preview).unwrap();
    let reopen = |d: &Document| io::open_bytes("links.docx", &io::save_bytes("links.docx", d).unwrap()).unwrap();
    let mut s = Session::new(reopen(&s.doc));
    let before = s.doc.clone();
    assert_eq!(before.styles.get("Heading1").unwrap().chr.color, fixed);
    let check = |doc: &Document, accents: &[Rgb; 6]| {
        let palette = &doc.settings.theme_colors;
        assert_eq!(&palette[4..10], accents);
        let color = |id: &str| doc.styles.get(id).unwrap().chr.color;
        let tint = ThemeRef { color: ThemeColor::Accent6, tint: Some(153), shade: None };
        let shade = ThemeRef { color: ThemeColor::Accent1, tint: None, shade: Some(128) };
        assert_eq!(color("Heading1"), Some(TextColor::Rgb(accents[1])));
        assert_eq!(color("Heading2"), tint.resolve(palette, None).map(TextColor::Rgb));
        assert_eq!(color("Title"), shade.resolve(palette, None).map(TextColor::Rgb));
        assert_eq!(color("Heading3"), fixed);
        assert_eq!(doc.para_at(&start).unwrap().props_of_char(0).color, fixed);
    };
    let gallery = crate::cmd::design::THEMES.iter().find(|t| t.0 == "Gallery").unwrap();
    s.run("design.themeColors", &json!({"name":gallery.0})).unwrap();
    check(&s.doc, &gallery.3);
    let mut switched = Session::new(reopen(&s.doc));
    check(&switched.doc, &gallery.3);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
    let studio = crate::cmd::design::THEMES.iter().find(|t| t.0 == "Studio").unwrap();
    switched.run("design.theme", &json!({"name":studio.0})).unwrap();
    check(&switched.doc, &studio.3);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn guide_respects_document_color_mapping_and_reports_unrepresentable_colors() {
    use wordcraft_doc::TextColor;
    use wordcraft_doc::props::ThemeColor;

    let mut s = Session::new(Document::from_text("A remapped document"));
    let mut guide = print_guide();
    guide["styles"]["heading1"] = json!({"color":{"slot":"accent2"}});
    guide["styles"]["heading2"] = json!({"color":{"slot":"accent3","lumMod":50000,"lumOff":25000}});
    let path = std::env::temp_dir().join(format!("wordcraft-mapped-{}.wss", std::process::id()));
    std::fs::write(&path, guide.to_string()).unwrap();
    let read = |s: &mut Session| s.run("design.readStyleGuide", &json!({"path":path})).unwrap();
    let stale = read(&mut s);
    let mut map = std::array::from_fn(|i| i as u8);
    map.swap(4, 5);
    s.doc.settings.theme_color_map = Some(map);
    let before = s.doc.clone();
    assert!(s.run("design.applyStyleGuide", &stale).is_err());
    assert_eq!(before, s.doc);
    let preview = read(&mut s);
    std::fs::remove_file(path).unwrap();
    let row = |role: &str| preview["styles"].as_array().unwrap().iter().find(|r| r["role"] == role).unwrap();
    assert_eq!(row("heading1")["themeColor"]["color"], json!(ThemeColor::Accent1));
    assert!(row("heading2")["themeColor"].is_null());
    s.run("design.applyStyleGuide", &preview).unwrap();
    let color = |s: &Session, id: &str| s.doc.styles.get(id).unwrap().chr.color;
    let accent2 = |s: &Session| Some(TextColor::Rgb(s.doc.settings.theme_colors[5]));
    let fixed = color(&s, "Heading2");
    assert!(fixed.is_some());
    assert_eq!(color(&s, "Heading1"), accent2(&s));
    s.run("design.themeColors", &json!({"name":"Gallery"})).unwrap();
    assert_eq!(color(&s, "Heading1"), accent2(&s));
    assert_eq!(color(&s, "Heading2"), fixed);
    assert_eq!(s.doc.settings.theme_color_map, Some(map));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn style_guide_export_roundtrips_named_styles_without_content_or_direct_overrides() {
    use wordcraft_doc::{Rgb, TextColor};
    let mut s = Session::new(Document::from_text("Private content stays in the document"));
    let base = std::env::temp_dir().join(format!("guide-export-{}", std::process::id()));
    let input = base.with_extension("json");
    let output = base.with_extension("wss");
    let mut guide = print_guide();
    guide["styles"]["heading1"] = json!({"color":{"slot":"accent2","lumMod":60000,"lumOff":40000},"page":{"sizePt":23}});
    guide["styles"]["heading2"] = json!({"color":{"rgb":"#335550"},"page":{"sizePt":17}});
    guide["styles"]["heading3"] = json!({"automaticColor":true});
    std::fs::write(&input, guide.to_string()).unwrap();
    let apply = |s: &mut Session, path: &std::path::Path| {
        let preview = s.run("design.readStyleGuide", &json!({"path":path})).unwrap();
        s.run("design.applyStyleGuide", &preview).unwrap();
    };
    apply(&mut s, &input);
    std::fs::remove_file(input).unwrap();
    s.run("design.themeColors", &json!({"name":"Gallery"})).unwrap();
    s.doc.format_range(&Pos::body(0, 0), &Pos::body(0, 2), &|c| c.font = Some("Inline Override".into())).unwrap();
    let before = s.doc.clone();
    let depth = s.undo_depth();
    let dirty = s.dirty;
    s.run("design.saveStyleGuide", &json!({"path":output})).unwrap();
    assert_eq!(s.doc, before);
    assert_eq!(s.undo_depth(), depth);
    assert_eq!(s.dirty, dirty);
    let file = std::fs::read_to_string(&output).unwrap();
    assert!(!file.contains("Private content") && !file.contains("Inline Override"));
    let mut target = Session::new(Document::from_text("Another document"));
    apply(&mut target, &output);
    std::fs::remove_file(output).unwrap();
    assert_eq!(target.doc.settings.theme_colors, s.doc.settings.theme_colors);
    assert_eq!(target.doc.styles.get("Heading1").unwrap().chr.size, Some(23.0));
    assert_eq!(target.doc.styles.get("Heading3").unwrap().chr.color, Some(TextColor::Auto));
    for doc in [&mut s, &mut target] {
        doc.run("design.themeColors", &json!({"name":"Studio"})).unwrap();
    }
    for id in ["Heading1", "Title", "Normal", "Hyperlink"] {
        assert_eq!(target.doc.styles.get(id).unwrap().chr.color, s.doc.styles.get(id).unwrap().chr.color, "{id}");
    }
    assert_eq!(target.doc.styles.get("Heading2").unwrap().chr.color, Some(TextColor::Rgb(Rgb(0x33, 0x55, 0x50))));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn guide_separates_normal_and_body_text_through_preview_undo_and_export() {
    let mut s = Session::new(Document::from_text("A paragraph"));
    let original = s.doc.clone();
    let path = std::env::temp_dir().join(format!("independent-styles-{}.wss", std::process::id()));
    let mut guide = print_guide();
    guide["styles"] = json!({
        "normal": {"page":{"sizePt":10},"color":{"slot":"dk1"}},
        "bodyText": {"page":{"sizePt":13},"font":{"themeRole":"minor"},"color":{"slot":"accent2"}}
    });
    std::fs::write(&path, guide.to_string()).unwrap();
    let preview = s.run("design.readStyleGuide", &json!({"path":path})).unwrap();
    assert_eq!(s.doc, original);
    assert_eq!(preview["styles"][0]["styleId"], "Normal");
    assert_eq!(preview["styles"][1]["styleId"], "BodyText");
    assert_eq!(preview["styles"][1]["create"], true);
    s.run("design.applyStyleGuide", &preview).unwrap();
    assert_eq!(s.doc.para_at(&Pos::body(0, 0)).unwrap().props.style, original.para_at(&Pos::body(0, 0)).unwrap().props.style);
    let doc = io::open_bytes("report.docx", &io::save_bytes("report.docx", &s.doc).unwrap()).unwrap();
    let body = doc.styles.get("BodyText").unwrap();
    let normal = doc.styles.get("Normal").unwrap();
    assert_eq!(body.based_on.as_deref(), Some("Normal"));
    assert_ne!(body.chr.size, normal.chr.size);
    assert_ne!(body.chr.color, normal.chr.color);
    assert_eq!(body.chr.font.as_deref(), Some("Georgia"));
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, original);

    let mut reopened = Session::new(doc);
    let checked = reopened.run("design.readStyleGuide", &json!({"path":path})).unwrap();
    assert_eq!(checked["changes"], false);
    reopened.run("design.saveStyleGuide", &json!({"path":path})).unwrap();
    let snapshot: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for role in ["normal", "bodyText"] {
        let size = |sheet: &serde_json::Value| sheet["styles"][role]["page"]["sizePt"].as_f64().unwrap();
        assert_eq!(size(&snapshot), size(&guide));
    }
    assert!(snapshot["styles"].get("body").is_none());

    guide["styles"] = json!({"bodyText":{"page":{"sizePt":15}}});
    std::fs::write(&path, guide.to_string()).unwrap();
    let before = reopened.doc.clone();
    let plan = reopened.run("design.readStyleGuide", &json!({"path":path})).unwrap();
    reopened.run("design.applyStyleGuide", &plan).unwrap();
    assert_eq!(before.styles.get("Normal"), reopened.doc.styles.get("Normal"));
    assert_ne!(before.styles.get("BodyText"), reopened.doc.styles.get("BodyText"));
    std::fs::remove_file(path).unwrap();
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn guide_rejects_competing_normal_roles_before_any_edit() {
    let mut s = Session::new(Document::from_text("Unchanged"));
    let before = s.doc.clone();
    let path = std::env::temp_dir().join(format!("competing-roles-{}.wss", std::process::id()));
    let mut guide = print_guide();
    guide["styles"]["normal"] = json!({"bold":true});
    std::fs::write(&path, guide.to_string()).unwrap();
    let result = s.run("design.readStyleGuide", &json!({"path":path}));
    std::fs::remove_file(path).unwrap();
    assert!(result.is_err());
    assert_eq!(s.doc, before);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn guide_refuses_to_create_body_text_over_a_conflicting_style() {
    let mut s = Session::new(Document::from_text("Existing custom style"));
    let mut guide = print_guide();
    guide["styles"]["bodyText"] = json!({"page":{"sizePt":15}});
    let path = std::env::temp_dir().join(format!("style-conflict-{}.wss", std::process::id()));
    std::fs::write(&path, guide.to_string()).unwrap();
    let preview = s.run("design.readStyleGuide", &json!({"path":path})).unwrap();
    let mut custom = s.doc.styles.get("Strong").unwrap().clone();
    custom.name = "Body Text".into();
    std::sync::Arc::make_mut(&mut s.doc.styles).upsert(custom.clone());
    let before = s.doc.clone();
    assert!(s.run("design.applyStyleGuide", &preview).is_err());
    assert_eq!(s.doc, before);
    let current = s.run("design.readStyleGuide", &json!({"path":path})).unwrap();
    std::fs::remove_file(path).unwrap();
    let row = current["styles"].as_array().unwrap().iter().find(|r| r["role"] == "bodyText").unwrap();
    assert!(row["styleId"].is_null());
    s.run("design.applyStyleGuide", &current).unwrap();
    assert_eq!(s.doc.styles.get("Strong"), Some(&custom));
    assert!(s.doc.styles.get("BodyText").is_none());
    assert_eq!(s.doc.styles.get("Normal").unwrap().chr.font.as_deref(), Some("Georgia"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn paragraph_guide_changes_only_named_properties_and_round_trips() {
    use wordcraft_doc::Align;
    use wordcraft_doc::props::LineSpacing;
    let mut s = Session::new(Document::from_text("Styled prose"));
    let mut body = s.doc.styles.get("Normal").unwrap().clone();
    body.id = "BodyText".into();
    body.name = "Body Text".into();
    body.based_on = Some("Normal".into());
    body.para = wordcraft_doc::ParaProps {
        space_before: Some(7.0),
        space_after_auto: Some(true),
        indent_first_chars: Some(2.0),
        keep_next: Some(true),
        line_spacing: Some(LineSpacing::Exactly(17.0)),
        ..Default::default()
    };
    std::sync::Arc::make_mut(&mut s.doc.styles).upsert(body);
    let pos = Pos::body(0, 0);
    let direct = &mut s.doc.para_mut(pos.story, &pos.path).unwrap().props;
    direct.style = Some("BodyText".into());
    direct.space_after = Some(22.0);
    let original = s.doc.clone();
    let depth = s.undo_depth();
    let path = std::env::temp_dir().join(format!("paragraph-guide-{}.wss", std::process::id()));
    let mut guide = print_guide();
    let fields = json!({"alignment":"justify","lineSpacing":{"rule":"multiple","value":1.15},"spaceAfterPt":6.8,
                       "leftIndentPt":18.0,"rightIndentPt":-3.0,"hangingIndentPt":9.0});
    guide["styles"] = json!({"bodyText":{"paragraph":fields}});
    std::fs::write(&path, guide.to_string()).unwrap();
    let params = json!({"path":path});
    let plan = s.run("design.readStyleGuide", &params).unwrap();
    let row = &plan["styles"][0];
    assert_eq!(row["paragraph"], fields);
    assert_eq!(row["currentParagraph"]["lineSpacing"]["rule"], "exactly");
    assert!(row["currentParagraph"].get("spaceAfterPt").is_none());
    assert_eq!(original, s.doc);
    s.run("design.applyStyleGuide", &plan).unwrap();
    assert_eq!(s.undo_depth(), depth + 1);
    assert_eq!(original.styles.get("Normal"), s.doc.styles.get("Normal"));
    assert_eq!(s.doc.para_at(&pos).unwrap().props, original.para_at(&pos).unwrap().props);
    let saved = io::save_bytes("guide.docx", &s.doc).unwrap();
    let mut target = Session::new(io::open_bytes("guide.docx", &saved).unwrap());
    let p = target.doc.styles.get("BodyText").unwrap().para.clone();
    assert_eq!(p.space_before, original.styles.get("BodyText").unwrap().para.space_before);
    assert_eq!(p.line_spacing, Some(LineSpacing::Multiple(1.15)));
    assert_eq!(p.space_after, Some(6.8));
    assert_eq!(p.align, Some(Align::Justify));
    assert_eq!(p.indent_first, Some(-9.0));
    assert_eq!(p.keep_next, Some(true));
    let rp = target.doc.styles.resolve_para(&wordcraft_doc::ParaProps { style: Some("BodyText".into()), ..Default::default() });
    assert_eq!(rp.space_after, p.space_after.unwrap());
    assert_eq!(rp.indent_first, p.indent_first.unwrap());
    assert_eq!(target.run("design.readStyleGuide", &params).unwrap()["changes"], false);
    target.run("design.saveStyleGuide", &params).unwrap();
    let file: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for (key, value) in fields.as_object().unwrap() {
        assert_eq!(&file["styles"]["bodyText"]["paragraph"][key], value);
    }
    assert!(file["styles"]["emphasis"].get("paragraph").is_none());
    let mut fresh = Session::new(Document::new());
    let exported = fresh.run("design.readStyleGuide", &params).unwrap();
    fresh.run("design.applyStyleGuide", &exported).unwrap();
    let reapplied = &fresh.doc.styles.get("BodyText").unwrap().para;
    assert_eq!(reapplied.line_spacing, p.line_spacing);
    assert_eq!(reapplied.indent_first, p.indent_first);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, original);
    std::fs::remove_file(path).unwrap();
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn invalid_and_stale_paragraph_plans_leave_the_entire_document_untouched() {
    let mut s = Session::new(Document::new());
    let path = std::env::temp_dir().join(format!("unsafe-paragraph-{}.wss", std::process::id()));
    let mut file = print_guide();
    let params = json!({"path":path});
    file["styles"]["emphasis"] = json!({"paragraph":{"alignment":"left"}});
    std::fs::write(&path, file.to_string()).unwrap();
    assert!(s.run("design.readStyleGuide", &params).is_err());
    file["styles"] =
        json!({"normal":{"page":{"sizePt":18}},"bodyText":{"paragraph":{"firstLineIndentPt":10,"lineSpacing":{"rule":"atLeast","value":16}}}});
    std::fs::write(&path, file.to_string()).unwrap();
    let preview = s.run("design.readStyleGuide", &params).unwrap();
    std::fs::remove_file(path).unwrap();
    let mut invalid = preview.clone();
    invalid["styles"][1]["paragraph"]["hangingIndentPt"] = json!(1);
    let original = s.doc.clone();
    assert!(s.run("design.applyStyleGuide", &invalid).is_err());
    assert_eq!(s.doc, original);
    std::sync::Arc::make_mut(&mut s.doc.styles).get_mut("Normal").unwrap().para.indent_first = Some(8.0);
    let edited = s.doc.clone();
    assert!(s.run("design.applyStyleGuide", &preview).is_err());
    assert_eq!(s.doc, edited);
    let mut clean = Session::new(original);
    clean.run("design.applyStyleGuide", &preview).unwrap();
    let p = &clean.doc.styles.get("BodyText").unwrap().para;
    assert_eq!(p.indent_first, Some(10.0));
    assert_eq!(p.line_spacing, Some(wordcraft_doc::props::LineSpacing::AtLeast(16.0)));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn style_guide_body_only_uses_the_document_theme_and_exports_no_base_style() {
    let mut s = Session::new(Document::from_text("Unchanged content"));
    let path = std::env::temp_dir().join(format!("guide-selection-{}.wss", std::process::id()));
    let mut source = print_guide();
    source["styles"]["bodyText"] = json!({
        "font":{"themeRole":"minor"},"color":{"slot":"accent2"},
        "page":{"sizePt":16},"paragraph":{"spaceAfterPt":8}
    });
    std::fs::write(&path, source.to_string()).unwrap();
    let before = s.doc.clone();
    let selection = json!({"roles":["bodyText"]});
    let preview = s.run("design.readStyleGuide", &json!({"path":path, "selection":selection})).unwrap();
    let row = preview["styles"].as_array().unwrap().iter().find(|r| r["role"] == "bodyText").unwrap();
    assert_eq!(row["color"], json!(before.settings.theme_colors[5]));
    assert_eq!(row["font"], before.settings.minor_font);
    for roles in [json!([]), json!(["bodyText", "bodyText"]), json!(["custom"]), json!(["missing"])] {
        let mut invalid = preview.clone();
        invalid["selection"]["roles"] = roles;
        assert!(s.run("design.applyStyleGuide", &invalid).is_err());
        assert_eq!(s.doc, before);
    }
    s.run("design.applyStyleGuide", &preview).unwrap();
    assert_eq!(s.doc.settings, before.settings);
    assert_eq!(s.doc.styles.get("Normal"), before.styles.get("Normal"));
    let body = s.doc.styles.get("BodyText").unwrap();
    assert_eq!(body.chr.color, Some(wordcraft_doc::TextColor::Rgb(before.settings.theme_colors[5])));
    assert_eq!(body.chr.font.as_ref(), Some(&before.settings.minor_font));
    assert_eq!(body.para.space_after, Some(8.0));
    assert_eq!(s.run("design.readStyleGuide", &json!({"path":path, "selection":selection})).unwrap()["changes"], false);
    s.run("design.saveStyleGuide", &json!({"path":path,"roles":["bodyText"]})).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(saved["styles"].as_object().unwrap().len(), 1);
    assert_eq!(saved["styles"]["bodyText"]["color"]["slot"], "accent2");
    assert_eq!(saved["theme"]["fonts"]["minor"], before.settings.minor_font);
    for roles in [json!([]), json!(["normal", "normal"]), json!(["bodyText", "missing"])] {
        assert!(s.run("design.saveStyleGuide", &json!({"path":path,"roles":roles})).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
    std::fs::remove_file(path).unwrap();
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn style_guide_theme_components_can_be_chosen_independently() {
    let mut s = Session::new(Document::from_text("Sample"));
    let path = std::env::temp_dir().join(format!("guide-components-{}.wss", std::process::id()));
    let mut source = print_guide();
    source["styles"]["bodyText"] = json!({"font":{"themeRole":"major","faceName":"Arial"},"color":{"rgb":"#879ABC"}});
    std::fs::write(&path, source.to_string()).unwrap();
    let mut plan = s.run("design.readStyleGuide", &json!({"path":path})).unwrap();
    std::fs::remove_file(path).unwrap();
    let before = s.doc.clone();
    plan["selection"] = json!({"roles":[],"colors":true});
    s.run("design.applyStyleGuide", &plan).unwrap();
    assert_ne!(s.doc.settings.theme_colors, before.settings.theme_colors);
    assert_eq!(s.doc.settings.major_font, before.settings.major_font);
    assert_eq!(s.doc.settings.theme_name, before.settings.theme_name);
    assert!(s.doc.styles.get("BodyText").is_none());
    s.run("edit.undo", &json!({})).unwrap();
    plan["selection"] = json!({"roles":["bodyText"],"fonts":true});
    s.run("design.applyStyleGuide", &plan).unwrap();
    assert_ne!(s.doc.settings.major_font, before.settings.major_font);
    assert_eq!(s.doc.settings.theme_colors, before.settings.theme_colors);
    let body = s.doc.styles.get("BodyText").unwrap();
    assert_eq!(body.chr.font.as_deref(), Some("Arial"));
    assert_eq!(body.chr.color, Some(wordcraft_doc::TextColor::Rgb(wordcraft_doc::Rgb(0x87, 0x9a, 0xbc))));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn guide_checks_only_requested_fonts_and_keeps_advice_with_its_theme() {
    let mut s = Session::new(Document::new());
    let before = s.doc.clone();
    let path = std::env::temp_dir().join(format!("guide-fonts-{}.wss", std::process::id()));
    let mut guide = print_guide();
    guide["theme"]["fonts"] = json!({"major":"Absent Summit", "minor":"Absent Valley"});
    guide["fontSources"] = json!({"minor":{"fallback":"Suggested", "installNotes":"Ask the designer."}});
    guide["styles"]["bodyText"] = json!({"font":{"themeRole":"minor","faceName":"Absent Explicit"}});
    std::fs::write(&path, guide.to_string()).unwrap();
    let mut preview = |choice| s.run("design.readStyleGuide", &json!({"path":path,"selection":choice})).unwrap();
    let theme = preview(json!({"roles":[],"fonts":true}));
    assert_eq!(theme["substitutions"].as_array().unwrap().len(), 2);
    assert_eq!(theme["fontSources"], guide["fontSources"]);
    assert!(
        theme["fontChecks"].as_array().unwrap().iter().all(|c| c["roles"] == json!([]) && c["shownAs"].is_string() && c["shownAs"] != "Suggested")
    );
    let mixed = preview(json!({"roles":["title","bodyText"],"fonts":true}));
    assert_eq!(mixed["fontChecks"].as_array().unwrap().len(), 3);
    assert_eq!(mixed["fontChecks"][0]["roles"], json!(["title"]));
    let explicit = preview(json!({"roles":["bodyText"]}));
    assert_eq!(explicit["fontChecks"][0]["family"], "Absent Explicit");
    assert_eq!(explicit["fontChecks"][0]["themeRoles"], json!([]));
    assert!(explicit.get("fontSources").is_none());
    let inherited = preview(json!({"roles":["title"]}));
    assert_eq!(inherited["fontChecks"][0]["family"], before.settings.major_font);
    assert_eq!(preview(json!({"roles":[],"colors":true}))["fontChecks"], json!([]));
    std::fs::remove_file(path).unwrap();
    assert_eq!(s.doc, before);
    assert!(!s.dirty);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn guide_export_keeps_only_applied_instructions_for_the_current_theme() {
    let mut s = Session::new(Document::from_text("Document text"));
    let before = s.doc.clone();
    let path = std::env::temp_dir().join(format!("guide-instructions-{}.wss", std::process::id()));
    let mut guide = print_guide();
    guide["fontSources"] = json!({
        "major":{"publisherUrl":"https://example.invalid/fonts", "installNotes":"Ask the designer."},
        "minor":{"fallback":"Suggested body", "installNotes":"Use the licensed file."}
    });
    std::fs::write(&path, guide.to_string()).unwrap();
    let mut plan = s.run("design.readStyleGuide", &json!({"path":path})).unwrap();
    std::fs::remove_file(&path).unwrap();
    plan["selection"] = json!({"roles":[],"colors":true});
    s.run("design.applyStyleGuide", &plan).unwrap();
    assert!(s.run("design.previewStyleGuideExport", &json!({})).unwrap().get("fontSources").is_none());
    s.run("edit.undo", &json!({})).unwrap();
    plan["selection"] = json!({"roles":[],"fonts":true});
    s.run("design.applyStyleGuide", &plan).unwrap();
    assert_eq!(s.run("design.applyStyleGuide", &plan).unwrap()["changed"], false);
    s.run("design.saveStyleGuide", &json!({"path":path,"roles":["title"]})).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(saved["fontSources"], guide["fontSources"]);
    assert_eq!(saved["styles"].as_object().unwrap().len(), 1);
    let docx = io::save_bytes("working.docx", &s.doc).unwrap();
    let mut reopened = Session::new(io::open_bytes("working.docx", &docx).unwrap());
    assert!(reopened.run("design.previewStyleGuideExport", &json!({})).unwrap().get("fontSources").is_none());
    let update = reopened.run("design.applyStyleGuide", &plan).unwrap();
    assert_eq!(update["changed"], false);
    assert_eq!(update["instructionsChanged"], true);
    assert_eq!(reopened.undo_depth(), 0);
    assert!(!reopened.dirty);
    assert_eq!(reopened.run("design.previewStyleGuideExport", &json!({})).unwrap()["fontSources"], guide["fontSources"]);
    s.run("design.themeFonts", &json!({"heading":"New Heading", "body":guide["theme"]["fonts"]["minor"]})).unwrap();
    let sources = s.run("design.previewStyleGuideExport", &json!({})).unwrap()["fontSources"].clone();
    assert!(sources.get("major").is_none());
    assert_eq!(sources["minor"], guide["fontSources"]["minor"]);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.run("design.previewStyleGuideExport", &json!({})).unwrap()["fontSources"], guide["fontSources"]);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn guide_font_replacement_changes_only_selected_bindings_and_undo_restores_them() {
    let mut s = Session::new(Document::from_text("A heading"));
    let before = s.doc.clone();
    let mut source = print_guide();
    let path = std::env::temp_dir().join(format!("replace-font-{}.wss", std::process::id()));
    let requested = "Absent Heading 62";
    let body = "Absent Text 62";
    let substitute = "Source Sans 3";
    source["theme"]["fonts"] = json!({"major":requested,"minor":body});
    source["fontSources"] = json!({"major":{"installNotes":"Heading notes"},"minor":{"fallback":substitute}});
    std::fs::write(&path, source.to_string()).unwrap();
    let mut plan = s.run("design.readStyleGuide", &json!({"path":path})).unwrap();
    std::fs::remove_file(path).unwrap();
    let alt = crate::cmd::font::shown_as(&s.doc, requested).unwrap();
    assert!(plan["fontChecks"].as_array().unwrap().iter().any(|c| c["family"] == body && c["shownAs"] == substitute));
    plan["fontReplacements"] = json!({(requested):"Also absent 62"});
    assert!(s.run("design.applyStyleGuide", &plan).is_err());
    assert_eq!(s.doc, before);
    plan["fontReplacements"] = json!({(requested):alt});
    s.run("design.applyStyleGuide", &plan).unwrap();
    assert!(s.doc.major_font_source.is_none());
    assert_eq!(s.doc.settings.major_font, alt);
    assert_eq!(s.doc.settings.minor_font, body);
    assert_eq!(crate::cmd::font::shown_as(&s.doc, body).as_deref(), Some(substitute));
    assert_eq!(s.doc.styles.get("Title").unwrap().chr.font.as_ref(), Some(&alt));
    let reopened = io::open_bytes("result.docx", &io::save_bytes("result.docx", &s.doc).unwrap()).unwrap();
    assert_eq!(reopened.settings.minor_font, body);
    assert_eq!(reopened.settings.major_font, alt);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
    plan["selection"] = json!({"roles":[],"colors":true});
    assert!(s.run("design.applyStyleGuide", &plan).is_err());
    assert_eq!(s.doc, before);
}
