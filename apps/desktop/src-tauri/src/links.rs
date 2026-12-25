use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Emitter, Manager, Runtime, State, Url};

const SCHEME: &str = "folio";
const LINK_EVENT: &str = "link-opened";

#[derive(Default)]
pub struct OpenedLink(Mutex<Option<String>>);

impl OpenedLink {
    fn put(&self, link: String) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(link);
    }
}

pub fn receive<R: Runtime>(app: &AppHandle<R>, urls: &[Url]) {
    show_window(app);
    let Some(link) = urls.iter().find_map(link_in) else {
        return;
    };
    app.state::<OpenedLink>().put(link);
    if let Err(e) = app.emit(LINK_EVENT, ()) {
        eprintln!("folio: couldn't announce the opened link: {e}");
    }
}

pub fn show_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        #[cfg(not(target_os = "android"))]
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn link_in(url: &Url) -> Option<String> {
    if url.scheme() != SCHEME {
        return None;
    }
    url.query_pairs()
        .find(|(key, _)| key == "link")
        .map(|(_, link)| link.into_owned())
        .filter(|link| folio_sync::parse_invite(link).is_some())
}

#[tauri::command]
pub fn take_opened_link(opened: State<'_, OpenedLink>) -> Option<String> {
    opened
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_folio_links_with_a_code_are_taken() {
        let pin = "ab".repeat(32);
        let link = format!("https://203.0.113.9:8443/invite/abc123#pin={pin}");
        let mut url = Url::parse("folio://open").unwrap();
        url.query_pairs_mut().append_pair("link", &link);
        assert_eq!(link_in(&url), Some(link));
        for other in [
            "folio://open",
            "folio://open?link=javascript%3Aalert(1)",
            "folio://open?link=https%3A%2F%2Fexample.com%2F",
            "https://example.com/?link=https%3A%2F%2Fexample.com%2Finvite%2Fabc",
        ] {
            assert_eq!(link_in(&Url::parse(other).unwrap()), None, "{other}");
        }
    }
}
