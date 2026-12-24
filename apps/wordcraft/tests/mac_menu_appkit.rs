//! The macOS menu bar as AppKit sees it, on the main thread (`harness = false`): install it through
//! the shared native backend used by WordCraft and read NSApp back. The Window menu must be NSApp's
//! `windowsMenu`: that is where macOS adds Move & Resize, Fill and Center, the targets of the system
//! window tiling shortcuts (Fn+Ctrl+arrows, Fn+F), and lists the open windows.

#[cfg(target_os = "macos")]
#[path = "../src/native_menu.rs"]
#[allow(unused_imports, dead_code)]
mod native_menu;

#[cfg(target_os = "macos")]
/// Inspect and exercise the real AppKit menus on the process's main thread.
fn main() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;

    let mtm = MainThreadMarker::new().expect("harness = false runs on the main thread");
    let nsapp = NSApplication::sharedApplication(mtm);
    nsapp.finishLaunching();

    use craft::ui::shell::embed;
    use craft::ui::testing::Frames;

    let ctx = egui::Context::default();
    let spec =
        craft::ui::InstallSpec::new(craft::host::target::ShellInfo::current(), std::sync::Arc::new(craft::ui::testing::windows::FakeSystem::new()))
            .clipboard(craft::platform::clipboard::Clipboard::new(craft::platform::clipboard::MemoryClipboard::default()));
    embed::install(&ctx, spec, &wordcraft_ui_egui::ui_fonts(wordcraft_ui_egui::i18n::current())).unwrap();
    let mut frames = Frames::over(ctx.clone());
    frames.screen(egui::vec2(1440.0, 920.0));
    let mut app =
        wordcraft_ui_egui::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), wordcraft_ui_egui::Services::default());
    for _ in 0..3 {
        embed::before_input(&ctx, |out| app.frame_input(out));
        frames.frame_without_input(Vec::new(), |ui| {
            app.logic(&ctx);
            app.ui(ui);
        });
    }
    let mut menu = native_menu::AppMenu::install(&ctx, &app).expect("install the native menu");
    fn update(menu: &mut native_menu::AppMenu, app: &mut wordcraft_ui_egui::WordApp, ctx: &egui::Context) {
        menu.poll(ctx);
        menu.update(app, ctx);
    }
    update(&mut menu, &mut app, &ctx);

    let bar = nsapp.mainMenu().expect("a main menu");
    let tops: Vec<String> = (0..bar.numberOfItems()).filter_map(|i| bar.itemAtIndex(i)?.submenu()).map(|m| m.title().to_string()).collect();
    assert!(tops.starts_with(&["WordCraft".into(), "File".into(), "Edit".into(), "View".into(), "Go".into(), "Insert".into()]));
    assert_eq!(nsapp.windowsMenu().map(|m| m.title().to_string()).as_deref(), Some("Window"), "AppKit knows the Window menu");

    // Read the actual AppKit key equivalents, not just our menu description.
    use objc2::rc::Retained;
    use objc2_app_kit::{NSEventModifierFlags, NSMenu, NSMenuItem};
    /// Find an AppKit submenu by its displayed title.
    fn submenu(bar: &NSMenu, name: &str) -> Retained<NSMenu> {
        (0..bar.numberOfItems()).filter_map(|i| bar.itemAtIndex(i)?.submenu()).find(|m| m.title().to_string() == name).unwrap()
    }
    /// Find an item and its native action index by title.
    fn item(menu: &NSMenu, name: &str) -> (isize, Retained<NSMenuItem>) {
        (0..menu.numberOfItems()).filter_map(|i| Some((i, menu.itemAtIndex(i)?))).find(|(_, m)| m.title().to_string() == name).unwrap()
    }
    let application = submenu(&bar, "WordCraft");
    let edit = submenu(&bar, "Edit");
    let file = submenu(&bar, "File");
    let window = submenu(&bar, "Window");
    for (menu, title, key) in [
        (&application, "Settings…", ","),
        (&application, "Hide WordCraft", "h"),
        (&application, "Quit WordCraft", "q"),
        (&window, "Minimize", "m"),
        (&edit, "Undo", "z"),
        (&edit, "Cut", "x"),
        (&edit, "Copy", "c"),
        (&edit, "Paste", "v"),
        (&edit, "Select All", "a"),
    ] {
        let (_, entry) = item(menu, title);
        assert_eq!(entry.keyEquivalent().to_string(), key, "{title}");
        assert!(entry.keyEquivalentModifierMask().contains(NSEventModifierFlags::Command), "{title}");
    }
    let (_, redo) = item(&edit, "Redo");
    assert_eq!(redo.keyEquivalent().to_string().to_lowercase(), "z");
    assert!(redo.keyEquivalentModifierMask().contains(NSEventModifierFlags::Shift));
    for key in ["n", "o", "s", "w", "p"] {
        assert!((0..file.numberOfItems()).filter_map(|i| file.itemAtIndex(i)).any(|m| m.keyEquivalent().to_string() == key), "File shortcut {key}");
    }
    // Native clicks enter the event queue and take the same guarded quit path as the window.
    app.run("text.insert", serde_json::json!({"text":"Keep this writing"})).unwrap();
    let (quit, _) = item(&application, "Quit WordCraft");
    application.performActionForItemAtIndex(quit);
    update(&mut menu, &mut app, &ctx);
    assert!(!app.quit_requested, "dirty documents must not quit immediately");
    assert!(app.dialog_host_mut().shows_modal(), "Quit shows Save Changes");
    assert!(!item(&application, "Settings…").1.isEnabled(), "Settings cannot replace the save prompt");
    assert!(item(&application, "Quit WordCraft").1.isEnabled(), "Quit remains available in dialogs");
    app.run("ui.saveChanges", serde_json::json!({"answer":"cancel"})).unwrap();
    update(&mut menu, &mut app, &ctx);
    assert!(!app.quit_requested);
    assert!(app.session.dirty);
    assert!(item(&application, "Settings…").1.isEnabled());

    // Exercise the actual native Select All / Cut handlers with an egui text field focused.
    // The document behind it must survive unchanged.
    let original = app.session.doc.plain_text(wordcraft_doc::StoryRef::Body);
    let mut field = String::from("Search terms");
    let field_id = egui::Id::unique("native-menu-test-field");
    frames.frame_without_input(Vec::new(), |ui| {
        ui.add(egui::TextEdit::singleline(&mut field).id(field_id)).request_focus();
    });
    // The field sees the requested focus on the next pass.
    frames.frame_without_input(Vec::new(), |ui| {
        ui.add(egui::TextEdit::singleline(&mut field).id(field_id));
    });
    assert!(ctx.text_edit_focused(), "the native menu fixture has a focused text field");
    update(&mut menu, &mut app, &ctx);
    for (title, expected) in [("Select All", "Search terms"), ("Cut", ""), ("Undo", "Search terms"), ("Redo", "")] {
        // AppKit can replace menus when the editing target changes.
        let edit = submenu(&nsapp.mainMenu().expect("a main menu"), "Edit");
        let (index, row) = item(&edit, title);
        assert!(
            row.isEnabled(),
            "{title} is available to a focused field (egui focus: {}, shared field focus: {})",
            ctx.text_edit_focused(),
            craft::ui::runtime::windows::WindowHost::of(&ctx).typing()
        );
        edit.performActionForItemAtIndex(index);
        update(&mut menu, &mut app, &ctx);
        frames.frame_without_input(Vec::new(), |ui| {
            ui.add(egui::TextEdit::singleline(&mut field).id(field_id));
        });
        assert_eq!(field, expected, "{title} targets the focused field");
    }
    assert!(field.is_empty(), "Cut changes the focused field");
    assert_eq!(app.session.doc.plain_text(wordcraft_doc::StoryRef::Body), original);

    /// Check queued actions, disabled items, and document formatting after leaving a field.
    fn check_field_formatting(
        frames: &mut Frames,
        app: &mut wordcraft_ui_egui::WordApp,
        menu: &mut native_menu::AppMenu,
        nsapp: &NSApplication,
        field_id: egui::Id,
        field: &mut String,
    ) {
        let ctx = frames.ctx.clone();
        let format_menu = || submenu(&nsapp.mainMenu().expect("a main menu"), "Format");
        // A native action queued before a field takes focus must be checked again on dispatch.
        // Once focus returns to the document, the same actions must still format the selection.
        app.run("select.text", serde_json::json!({"text":"Keep this writing"})).unwrap();
        for title in ["Bold", "Italic", "Underline"] {
            ctx.memory_mut(|m| m.surrender_focus(field_id));
            frames.frame_without_input(Vec::new(), |ui| {
                ui.add(egui::TextEdit::singleline(field).id(field_id));
            });
            update(menu, app, &ctx);
            let format = format_menu();
            let (index, entry) = item(&format, title);
            assert!(entry.isEnabled(), "{title} available for the document");
            let before = serde_json::to_value(&app.session.doc).unwrap();
            format.performActionForItemAtIndex(index);
            frames.frame_without_input(Vec::new(), |ui| {
                ui.add(egui::TextEdit::singleline(field).id(field_id)).request_focus();
            });
            frames.frame_without_input(Vec::new(), |ui| {
                ui.add(egui::TextEdit::singleline(field).id(field_id));
            });
            assert!(ctx.text_edit_focused());
            update(menu, app, &ctx);
            assert_eq!(serde_json::to_value(&app.session.doc).unwrap(), before, "queued {title} must respect field focus");
            let format = format_menu();
            let (index, entry) = item(&format, title);
            assert!(!entry.isEnabled(), "{title} disabled while a field owns the keyboard");
            format.performActionForItemAtIndex(index);
            update(menu, app, &ctx);
            assert_eq!(serde_json::to_value(&app.session.doc).unwrap(), before);
            ctx.memory_mut(|m| m.surrender_focus(field_id));
            frames.frame_without_input(Vec::new(), |ui| {
                ui.add(egui::TextEdit::singleline(field).id(field_id));
            });
            update(menu, app, &ctx);
            let format = format_menu();
            let (index, entry) = item(&format, title);
            assert!(entry.isEnabled());
            format.performActionForItemAtIndex(index);
            update(menu, app, &ctx);
            assert_ne!(serde_json::to_value(&app.session.doc).unwrap(), before, "{title} still formats the document");
            app.run("edit.undo", serde_json::json!({})).unwrap();
        }
    }
    check_field_formatting(&mut frames, &mut app, &mut menu, &nsapp, field_id, &mut field);

    println!("mac_menu_appkit: menus, shortcuts, focused-field formatting, input routing, and guarded Quit passed");
}

#[cfg(not(target_os = "macos"))]
/// Keep the custom harness portable; AppKit assertions run only on macOS.
fn main() {}
