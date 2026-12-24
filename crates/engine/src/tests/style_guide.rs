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
