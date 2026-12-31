//! The entry of Oryn in the Explorer of Windows. Other systems have none to offer.

#[cfg(windows)]
pub use here::{renew, run, set_menu, set_opens, state};

#[cfg(windows)]
mod here {
    use std::io;

    use oryn_core::explorer::{Chosen, CurrentUser, Explorer, Request};
    use oryn_core::plain_error::plain_error;
    use oryn_core::settings::Settings;
    use oryn_words::{Language, tr};

    fn explorer() -> io::Result<Explorer<CurrentUser>> {
        let program = std::env::current_exe()?;
        let label = tr!("Open in Oryn");
        Ok(Explorer::new(CurrentUser::here(), program, label))
    }

    fn said(done: io::Result<()>) -> Result<(), String> {
        done.map_err(|error| plain_error(&error.to_string()))
    }

    /// None when the keys cannot be read, so that the settings do not offer it.
    pub fn state() -> Option<Chosen> {
        explorer().and_then(|explorer| explorer.state()).ok()
    }

    pub fn set_menu(on: bool) -> Result<(), String> {
        said(explorer().and_then(|explorer| explorer.set_menu(on)))
    }

    pub fn set_opens(on: bool) -> Result<(), String> {
        said(explorer().and_then(|explorer| explorer.set_opens(on)))
    }

    /// Writes the words of the menu in the language that is spoken now.
    pub fn renew() {
        let _ = explorer().and_then(|explorer| explorer.renew());
    }

    /// Does what the installer asks, in the language of the window, and returns the code
    /// to exit with.
    pub fn run(request: Option<Request>) -> i32 {
        let Some(request) = request else {
            return 2;
        };
        let chosen = Settings::load().language;
        let chosen = chosen.as_deref().and_then(Language::of_code);
        chosen
            .unwrap_or_else(|| Language::first_of(sys_locale::get_locales()))
            .speak();
        match explorer().and_then(|explorer| explorer.apply(request)) {
            Ok(()) => 0,
            Err(_) => 1,
        }
    }
}
