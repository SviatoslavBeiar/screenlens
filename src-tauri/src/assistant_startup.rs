use std::sync::Mutex;

use crate::{capture::Display, desktop::Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AssistantView {
    Review(Option<(Display, Rect)>),
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShowAction {
    Create,
    Present(AssistantView),
}

#[derive(Default)]
struct Startup {
    creating: bool,
    created: bool,
    rendered: bool,
    pending: Option<AssistantView>,
}

impl Startup {
    fn take_if_ready(&mut self) -> Option<AssistantView> {
        if self.created && self.rendered {
            self.pending.take()
        } else {
            None
        }
    }
}

#[derive(Default)]
pub struct AssistantStartup(Mutex<Startup>);

impl AssistantStartup {
    pub fn request(&self, view: AssistantView) -> Option<ShowAction> {
        let mut startup = self.0.lock().unwrap();
        startup.pending = Some(view);
        if !startup.created && !startup.creating {
            startup.creating = true;
            return Some(ShowAction::Create);
        }
        startup.take_if_ready().map(ShowAction::Present)
    }

    pub fn created(&self) -> Option<AssistantView> {
        let mut startup = self.0.lock().unwrap();
        startup.creating = false;
        startup.created = true;
        startup.take_if_ready()
    }

    pub fn rendered(&self) -> Option<AssistantView> {
        let mut startup = self.0.lock().unwrap();
        startup.rendered = true;
        startup.take_if_ready()
    }

    pub fn clear_pending(&self) {
        self.0.lock().unwrap().pending = None;
    }

    pub fn creating(&self) -> bool {
        self.0.lock().unwrap().creating
    }

    pub fn creation_failed(&self) {
        *self.0.lock().unwrap() = Startup::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_only_on_request_and_presents_after_creation_and_frontend_ready() {
        let startup = AssistantStartup::default();
        assert!(!startup.creating());
        assert_eq!(
            startup.request(AssistantView::Review(None)),
            Some(ShowAction::Create)
        );
        assert!(startup.creating());
        assert_eq!(startup.request(AssistantView::Settings), None);
        assert_eq!(startup.created(), None);
        assert_eq!(startup.rendered(), Some(AssistantView::Settings));
        assert_eq!(startup.rendered(), None);
        assert_eq!(
            startup.request(AssistantView::Review(None)),
            Some(ShowAction::Present(AssistantView::Review(None)))
        );
    }

    #[test]
    fn handles_early_render_and_clears_superseded_show_requests() {
        let startup = AssistantStartup::default();
        assert_eq!(
            startup.request(AssistantView::Review(None)),
            Some(ShowAction::Create)
        );
        assert_eq!(startup.rendered(), None);
        startup.clear_pending();
        assert_eq!(startup.created(), None);
        assert_eq!(
            startup.request(AssistantView::Settings),
            Some(ShowAction::Present(AssistantView::Settings))
        );
        let startup = AssistantStartup::default();
        assert_eq!(
            startup.request(AssistantView::Settings),
            Some(ShowAction::Create)
        );
        assert_eq!(startup.rendered(), None);
        assert_eq!(startup.created(), Some(AssistantView::Settings));
    }

    #[test]
    fn retries_native_creation_after_failure() {
        let startup = AssistantStartup::default();
        assert_eq!(
            startup.request(AssistantView::Settings),
            Some(ShowAction::Create)
        );
        startup.creation_failed();
        assert!(!startup.creating());
        assert_eq!(
            startup.request(AssistantView::Review(None)),
            Some(ShowAction::Create)
        );
    }
}
