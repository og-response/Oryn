use std::path::Path;
use std::rc::Rc;

use gpui_kit::*;

use super::Workspace;
use super::dialog::Dialog;
use crate::actions::OpenNewWindow;

pub(crate) type AskToQuit = Box<dyn Fn()>;

pub(crate) trait NextWindow {
    fn open(&self, folder: &Path, quit: AskToQuit) -> Result<(), String>;
    fn unfinished(&self) -> usize;
}

pub(super) fn system_window() -> Rc<dyn NextWindow> {
    #[cfg(target_os = "macos")]
    return Rc::new(OrganzaWindow);
    #[cfg(not(target_os = "macos"))]
    Rc::new(NoWindow)
}

#[cfg(target_os = "macos")]
struct OrganzaWindow;

#[cfg(target_os = "macos")]
impl NextWindow for OrganzaWindow {
    fn open(&self, folder: &Path, quit: AskToQuit) -> Result<(), String> {
        oryn_ui::host::open(folder, quit)
            .map_err(|error| format!("Could not open the new window: {error}"))
    }

    fn unfinished(&self) -> usize {
        oryn_ui::host::unfinished()
    }
}

#[cfg(not(target_os = "macos"))]
struct NoWindow;

#[cfg(not(target_os = "macos"))]
impl NextWindow for NoWindow {
    fn open(&self, _: &Path, _: AskToQuit) -> Result<(), String> {
        Err("The new window is only on macOS for now.".into())
    }

    fn unfinished(&self) -> usize {
        0
    }
}

impl Workspace {
    pub(super) fn open_new_window(
        &mut self,
        _: &OpenNewWindow,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only(cx) {
            return;
        }
        let folder = self.active_pane().read(cx).op_dir();
        let next = self.next_window.clone();
        let quit = self.quit_from_outside(cx);
        cx.spawn(async move |this, cx| {
            if let Err(message) = next.open(&folder, quit) {
                this.update(cx, |this, cx| this.report(message, cx)).ok();
            }
        })
        .detach();
    }

    fn quit_from_outside(&self, cx: &mut Context<Self>) -> AskToQuit {
        let (window, this, cx) = (self.window_handle, cx.weak_entity(), cx.to_async());
        Box::new(move || {
            let mut cx = cx.clone();
            let asked = window.update(&mut cx, |_, window, cx| {
                this.update(cx, |this, cx| {
                    this.request_quit(window, cx);
                    if matches!(this.dialog, Some(Dialog::Quit { .. })) {
                        window.activate_window();
                    }
                })
            });
            if !matches!(asked, Ok(Ok(()))) {
                cx.update(|cx| cx.quit());
            }
        })
    }
}
