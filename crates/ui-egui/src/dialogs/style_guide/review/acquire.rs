//! No network during preview. A Get action is limited to a bundled, checked
//! font-store family. Private downloads never opt other Craft apps into network use.
use super::{AfterPick, FontDb, FontReview, Stage, Value, WordApp, WordForm, dialog_id, json};
use crate::dialogs::host::FormHost;
use crate::file_dialogs::Asked;
use craft_font_store::{Caller, Cancel, FontStore, Network};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use wordcraft_engine::cmd::design::style_guide::bundled_font_index;

type Files = Result<Vec<PathBuf>, String>;

pub(super) struct Job {
    cancel: Cancel,
    result: Mutex<mpsc::Receiver<Files>>,
}
impl PartialEq for Job {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

pub(super) fn listed(name: &str) -> bool {
    bundled_font_index().and_then(|index| index.family(name)).is_some_and(|f| f.is_curated() && !f.files.is_empty())
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let name = path.to_str().ok_or_else(|| tl!("Choose a local font file.").to_string())?;
    wordcraft_engine::io::read_file_capped(name, wordcraft_fonts::MAX_FONT_FILE_BYTES as u64, "font file")
}

fn download(name: &str, folder: PathBuf, cancel: &Cancel) -> Files {
    let index = bundled_font_index().ok_or_else(|| tl!("Font index unavailable.").to_string())?;
    let family = index
        .family(name)
        .filter(|f| f.is_curated() && !f.files.is_empty())
        .ok_or_else(|| tl!("Family unavailable in the font index.").to_string())?;
    let store = FontStore::new(folder, Caller::User).with_default_network(Network::On);
    store.install_family(index, family, cancel, &mut |_| {}).map_err(|e| e.to_string())?;
    // Recheck cached files against the built-in index too, before handing
    // anything to a desktop app. No file path or download URL comes from a guide.
    family
        .files
        .iter()
        .map(|file| {
            let path = store.dir().join(family.dir()).join(file.file_name());
            let bytes = read(&path)?;
            craft_font_store::verify_font(file, &bytes).map_err(|e| e.to_string())?;
            craft_font_store::verify_face(family, file, &bytes).map_err(|e| e.to_string())?;
            Ok(path)
        })
        .collect()
}

impl Job {
    fn start(name: String) -> Result<Arc<Self>, String> {
        let parent = FontDb::global()
            .user_font_dir()
            .and_then(|p| p.parent().map(Path::to_owned))
            .ok_or_else(|| tl!("Open WordCraft with a writable profile to download fonts.").to_string())?;
        let (tx, rx) = mpsc::channel();
        let cancel = Cancel::new();
        let signal = cancel.clone();
        std::thread::Builder::new()
            .name("guide-font".into())
            .spawn(move || {
                let _ = tx.send(download(&name, parent.join("guide-fonts"), &signal));
            })
            .map_err(|e| e.to_string())?;
        Ok(Arc::new(Self { cancel, result: Mutex::new(rx) }))
    }
    fn poll(&self) -> Option<Files> {
        match self.result.lock().unwrap_or_else(|e| e.into_inner()).try_recv() {
            Ok(r) => Some(r),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(tl!("Font download stopped. Try again.").to_string())),
        }
    }
}

pub(crate) fn picked_font(app: &mut WordApp, document: u64, name: &str, picked: Option<String>) -> Result<Value, String> {
    let Some(path) = picked else { return Ok(json!({"cancelled":true})) };
    let form = app
        .dialog_host
        .get_mut_by_id::<FormHost<FontReview>>(dialog_id("styleGuideFonts"))
        .map(|h| h.form_mut())
        .filter(|form| form.stage == Stage::Add && form.target == name && form.base.document == document && app.session.document_id() == document)
        .ok_or_else(|| tl!("The font review changed. Choose the file again.").to_string())?;
    form.file = Some(path);
    form.problem = None;
    Ok(json!({"selected":true}))
}

fn check_file(path: &Path, family: &str) -> Result<(), String> {
    if !path.is_absolute() || !path.is_file() || !path.to_str().is_some_and(wordcraft_fonts::is_font_file_name) {
        return Err(tl!("Choose a local font file.").to_string());
    }
    if !FontDb::file_has_family(&read(path)?, family).map_err(|e| e.to_string())? {
        return Err(crate::i18n::fmt(tl!("This file does not contain {font}. Choose another file."), &[("font", family)]));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn open_in_font_book(files: &[PathBuf]) -> Result<(), String> {
    if files
        .iter()
        .any(|p| !p.extension().and_then(|v| v.to_str()).is_some_and(|x| ["ttf", "otf", "ttc", "otc"].iter().any(|e| e.eq_ignore_ascii_case(x))))
    {
        return Err(tl!("For Font Book, choose an OpenType or TrueType file.").to_string());
    }
    let status = std::process::Command::new("/usr/bin/open").args(["-b", "com.apple.FontBook"]).args(files).status().map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(tl!("Could not open Font Book.").to_string()) }
}

impl FontReview {
    pub(super) fn choose(&mut self, app: &mut WordApp) -> Result<(), String> {
        let req = craft::host::PickRequest::open("font").title(tl!("Choose Font File")).filter(tl!("Fonts"), wordcraft_fonts::FONT_FILE_EXTS);
        match app.ask_file(req, AfterPick::GuideFont { document: self.base.document, family: self.target.clone() }) {
            Asked::Busy => Err(tl!("A file dialog is already open.").to_string()),
            Asked::Done(result) => {
                result?;
                if let Some(host) = app.dialog_host.get_by_id::<FormHost<Self>>(dialog_id(self.key())) {
                    self.file.clone_from(&host.form().file);
                }
                Ok(())
            }
            Asked::Pending => Ok(()),
        }
    }
    pub(super) fn start_add(&mut self, app: &mut WordApp) -> Result<(), String> {
        if wordcraft_engine::file_access::current().is_some() {
            return Err(tl!("Add fonts directly in WordCraft.").to_string());
        }
        if let Some(path) = &self.file {
            return self.install(app, vec![PathBuf::from(path)]);
        }
        if self.get && listed(&self.target) && self.job.is_none() {
            self.job = Some(Job::start(self.target.clone())?);
        }
        Ok(())
    }
    pub(super) fn poll_job(&mut self, app: &mut WordApp) {
        if let Some(result) = self.job.as_ref().and_then(|j| j.poll()) {
            self.job = None;
            if let Err(error) = result.and_then(|paths| self.install(app, paths)) {
                self.problem = Some(error);
            }
        }
    }
    pub(super) fn stop(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel.cancel();
        }
    }
    fn install(&mut self, app: &mut WordApp, files: Vec<PathBuf>) -> Result<(), String> {
        if app.session.document_id() != self.base.document || self.stage != Stage::Add || files.is_empty() {
            return Err(tl!("The document or selection changed. Review the guide again.").to_string());
        }
        for file in &files {
            check_file(file, &self.target)?;
        }
        #[cfg(target_os = "macos")]
        if self.mac {
            open_in_font_book(&files)?;
            self.stage = Stage::Book;
            return Ok(());
        }
        let mut warnings = Vec::new();
        for file in &files {
            match app.run("font.add", json!({"path":file})) {
                Ok(value) => {
                    if let Some(warning) = value["warning"].as_str() {
                        warnings.push(warning.to_owned())
                    }
                }
                Err(e) => warnings.push(e),
            }
        }
        if let Err(error) = self.finish_add(app) {
            warnings.push(error);
            return Err(warnings.join(" "));
        }
        if !warnings.is_empty() {
            self.problem = Some(warnings.join(" "));
        }
        Ok(())
    }
    pub(super) fn finish_add(&mut self, app: &mut WordApp) -> Result<(), String> {
        self.base.recheck(app, false);
        if !FontDb::global().has_family(&self.target) {
            return Err(crate::i18n::fmt(tl!("{font} is still unavailable. Check the installation and try again."), &[("font", &self.target)]));
        }
        self.stage = Stage::Font;
        self.file = None;
        self.replacements.remove(&self.target);
        self.notice = Some(crate::i18n::fmt(tl!("{font} is available."), &[("font", &self.target)]));
        Ok(())
    }
}
