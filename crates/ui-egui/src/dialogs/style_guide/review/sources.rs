//! Review a publisher page in the browser. Only the bundled catalog may
//! supply files to the in-app downloader. Preview never follows a guide URL.
use super::*;

type Link = (String, String);

// A family reference can still help when there is no standalone download.
// Keep these separate from the publisher download list and from .wss exports.
fn reference(name: &str) -> Option<Link> {
    let page = match name.to_ascii_lowercase().as_str() {
        "calibri" | "calibri light" => "calibri",
        "cambria" => "cambria",
        "arial" => "arial",
        "times new roman" => "times-new-roman",
        _ => return None,
    };
    publisher_link(&format!("https://learn.microsoft.com/en-us/typography/font-list/{page}"))
}

fn publisher_caption(host: &str, url: &str) -> String {
    let label = if host == "www.microsoft.com" && url.contains("/download/details.aspx?id=106087") {
        tl!("Proprietary font available from {host}.")
    } else {
        tl!("Font source · {host}")
    };
    crate::i18n::fmt(label, &[("host", host)])
}

fn browser(ui: &mut Ui, label: String, url: &str) {
    if Button::new(label).tooltip(url.to_owned()).show(ui).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(url.to_owned()));
    }
}

fn open_caption(ui: &mut Ui, host: &str) {
    Text::new(crate::i18n::fmt(tl!("Open source font available from {host}."), &[("host", host)])).show(ui);
}

impl FontReview {
    pub(super) fn has_details(&self, check: &GuideFontCheck) -> bool {
        !check.simulated_bold.is_empty()
            || check.theme_roles.iter().filter_map(|r| self.base.guide.plan.font_sources.get(r)).any(|source| {
                if check.theme_roles.len() > 1 && source.alternative_for(&check.family).is_some() {
                    return true;
                }
                let Some(notes) = &source.install_notes else { return false };
                if check.shown_as.is_none() {
                    return true;
                }
                // Keep custom instructions available without repeating the visible source.
                if let Some((host, url)) = source.publisher_url.as_deref().and_then(publisher_link) {
                    return notes != &publisher_caption(&host, &url);
                }
                reference(&check.family).is_none() || notes != tl!("Proprietary font included with some Microsoft products.")
            })
    }

    pub(super) fn original_actions(&mut self, ui: &mut Ui, asks: &mut Vec<Asks>, check: &GuideFontCheck) {
        let mut download = None;
        let mut information = reference(&check.family);
        let links: BTreeSet<_> =
            check.theme_roles.iter().filter_map(|r| self.base.guide.plan.font_sources.get(r)?.publisher_url.as_deref()).collect();
        for raw in links {
            let Some((host, url)) = publisher_link(raw) else {
                Text::new(tl!("This link is unavailable. Ask the designer for a valid HTTPS address.")).show(ui);
                continue;
            };
            // Existing guides used publisherUrl for these information pages.
            if host == "learn.microsoft.com" && url.contains("/typography/font-list/") {
                information = Some((host, url));
            } else if download.is_none() {
                download = Some((host, url));
            } else {
                browser(ui, crate::i18n::fmt(tl!("Download from {host}…"), &[("host", &host)]), &url);
            }
        }
        let link = download.or_else(|| check.publisher_url.as_deref().and_then(publisher_link));
        if link.is_none()
            && let Some((host, url)) = information
        {
            if reference(&check.family).is_some() {
                Text::new(tl!("Proprietary font included with some Microsoft products.")).show(ui);
            } else {
                Text::new(crate::i18n::fmt(tl!("Font source · {host}"), &[("host", &host)])).show(ui);
            }
            browser(ui, tl!("Font information…").to_owned(), &url);
        }
        if link.is_none()
            && let Some(host) = acquire::open_source(&check.family)
        {
            open_caption(ui, &host);
        }
        self.actions(ui, asks, &check.family, link);
    }

    pub(super) fn alternative_actions(&mut self, ui: &mut Ui, asks: &mut Vec<Asks>, name: &str, installed: bool) {
        let host = acquire::open_source(name);
        let description = match (host.is_some(), installed) {
            (true, true) => tl!("Open Source Alternative · {font} (already installed)"),
            (true, false) => tl!("Open Source Alternative · {font}"),
            (false, true) => tl!("Recommended alternative · {font} (already installed)"),
            (false, false) => tl!("Recommended alternative · {font}"),
        };
        Text::new(named(description, name)).role(TypeRole::BodyStrong).show(ui);
        if let Some(host) = &host {
            open_caption(ui, host);
        }
        if !installed {
            let link = wordcraft_fonts::download::download_for(name).and_then(|d| publisher_link(&d.url));
            self.actions(ui, asks, name, link);
        }
    }

    fn actions(&mut self, ui: &mut Ui, asks: &mut Vec<Asks>, name: &str, link: Option<Link>) {
        let cached = self.downloaded.contains(name);
        if cached {
            Text::new(named(tl!("{font} downloaded."), name)).show(ui);
        } else if let Some((host, url)) = &link {
            Text::new(publisher_caption(host, url)).show(ui);
        }
        Row::new().gap(Gap::Item).show(ui, |ui, _| {
            if !cached {
                if let Some((_, url)) = &link {
                    browser(ui, named(tl!("Download {font}…"), name), url);
                } else {
                    let available = acquire::listed(name);
                    let hint = if available {
                        tl!("Download the font files. You choose where to install them.")
                    } else {
                        tl!("No download is available for this font.")
                    };
                    if Button::new(named(tl!("Download {font}"), name)).enabled(available).tooltip(hint).show(ui).clicked() && available {
                        self.target = name.to_owned();
                        asks.push(Asks::Act(3));
                    }
                }
            }
            let hint = if cached { tl!("Choose where to install the downloaded font.") } else { tl!("Choose a font file on this computer.") };
            if Button::new(named(tl!("Install {font}…"), name)).tooltip(hint).show(ui).clicked() {
                self.clear_feedback();
                self.target = name.to_owned();
                self.file = None;
                self.mac = false;
                if cached {
                    self.stage = Stage::Add;
                } else {
                    asks.push(Asks::Act(2));
                }
            }
        });
    }
}
