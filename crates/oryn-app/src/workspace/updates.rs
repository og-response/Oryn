use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use oryn_core::format::fmt_size;
use oryn_core::plain_error::plain_error;
use oryn_core::update::{Plan, Release, UpdateProgress, UpdateStep};

use super::Workspace;
use super::dialog::{Choice, Dialog, UpdateStage};
use crate::theme::Palette;

const REFRESH: Duration = Duration::from_millis(120);

fn step_text(progress: &UpdateProgress) -> String {
    match progress.step() {
        UpdateStep::Connecting => "Connecting\u{2026}".into(),
        UpdateStep::Downloading => {
            let done = fmt_size(Some(progress.bytes_done()));
            match progress.bytes_total() {
                Some(total) => format!("Downloading: {done} of {}", fmt_size(Some(total))),
                None => format!("Downloading: {done}"),
            }
        }
        UpdateStep::Checking => "Checking the download\u{2026}".into(),
        UpdateStep::Installing => "Installing\u{2026}".into(),
        UpdateStep::Restarting => "Restarting Oryn\u{2026}".into(),
    }
}

impl Workspace {
    #[cfg(test)]
    pub fn use_updates(
        &mut self,
        source: std::sync::Arc<dyn crate::update::UpdateSource>,
        cx: &mut Context<Self>,
    ) {
        self.updates = source;
        self.look_for_update(cx);
    }

    #[cfg(test)]
    pub fn update_prompt(&self) -> Option<(String, Option<String>)> {
        match &self.dialog {
            Some(Dialog::Update { stage, .. }) => Some((
                format!("{stage:?}"),
                self.dialog_error.as_ref().map(|e| e.to_string()),
            )),
            _ => None,
        }
    }

    pub(super) fn check_updates(&mut self, cx: &mut Context<Self>) {
        if std::env::var_os("ORYN_NO_UPDATE_CHECK").is_none() {
            self.look_for_update(cx);
        }
    }

    fn look_for_update(&mut self, cx: &mut Context<Self>) {
        let source = self.updates.clone();
        let task = cx.background_spawn(async move { source.latest() });
        self._update_task = Some(cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                this.update = found;
                cx.notify();
            });
        }));
    }

    pub(super) fn offer_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(release) = self.update.clone() else {
            return;
        };
        let stage = if self.installing.is_some() {
            UpdateStage::Working
        } else {
            match self.updates.plan(&release) {
                Plan::Automatic(_) => UpdateStage::Offer,
                Plan::Manual(reason) => UpdateStage::Manual(reason),
            }
        };
        self.open_dialog(Dialog::Update { release, stage }, "", window, cx);
    }

    pub(super) fn choose_update(
        &mut self,
        release: Release,
        stage: UpdateStage,
        choice: Choice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (choice, stage) {
            (Choice::Browse, _) | (_, UpdateStage::Manual(_)) => {
                self.updates.open_page(&release.url);
                self.close_prompt(window, cx);
            }
            (Choice::Confirm, UpdateStage::Offer | UpdateStage::Failed) => {
                self.install_update(release, cx)
            }
            (_, stage) => {
                self.dialog = Some(Dialog::Update { release, stage });
                cx.notify();
            }
        }
    }

    pub(crate) fn follow_update(&mut self, progress: Arc<UpdateProgress>, cx: &mut Context<Self>) {
        self.installing = Some(progress);
        self._update_ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        }));
    }

    fn install_update(&mut self, release: Release, cx: &mut Context<Self>) {
        let progress = Arc::new(UpdateProgress::default());
        self.follow_update(progress.clone(), cx);
        self.dialog_error = None;
        self.dialog = Some(Dialog::Update {
            release: release.clone(),
            stage: UpdateStage::Working,
        });
        cx.notify();
        let job = release.clone();
        let source = self.updates.clone();
        let task = cx.background_spawn(async move {
            source
                .install(&job, &progress)
                .map_err(|e| format!("{e:#}"))
        });
        self._update_task = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this._update_ticker = None;
                match result {
                    Ok(relaunch) => {
                        if let Some(progress) = &this.installing {
                            progress.enter(UpdateStep::Restarting);
                        }
                        cx.notify();
                        cx.set_restart_path(relaunch);
                        cx.restart();
                    }
                    Err(error) => {
                        this.installing = None;
                        if matches!(this.dialog, None | Some(Dialog::Update { .. })) {
                            this.dialog = Some(Dialog::Update {
                                release,
                                stage: UpdateStage::Failed,
                            });
                            this.dialog_error = Some(plain_error(&error).into());
                        }
                        cx.notify();
                    }
                }
            });
        }));
    }

    pub(super) fn update_progress(&self, p: &Palette) -> Option<Div> {
        let progress = self.installing.as_ref()?;
        let bar = div()
            .h(px(6.0))
            .w_full()
            .rounded_full()
            .bg(p.ink(0.08))
            .overflow_hidden()
            .children(progress.fraction().map(|fraction| {
                div()
                    .debug_selector(|| "update-bar".to_string())
                    .h_full()
                    .rounded_full()
                    .bg(p.accent)
                    .w(relative(fraction.max(0.02)))
            }));
        Some(
            div()
                .debug_selector(|| "update-progress".to_string())
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(bar)
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(p.text_secondary)
                        .child(step_text(progress)),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{UpdateProgress, UpdateStep, fmt_size, step_text};

    #[test]
    fn every_step_says_what_oryn_does() {
        let progress = UpdateProgress::default();
        assert_eq!(step_text(&progress), "Connecting\u{2026}");
        progress.expect_bytes(None);
        progress.add_bytes(2048);
        assert_eq!(
            step_text(&progress),
            format!("Downloading: {}", fmt_size(Some(2048)))
        );
        progress.expect_bytes(Some(4096));
        progress.add_bytes(2048);
        assert_eq!(
            step_text(&progress),
            format!(
                "Downloading: {} of {}",
                fmt_size(Some(2048)),
                fmt_size(Some(4096))
            )
        );
        progress.enter(UpdateStep::Checking);
        assert_eq!(step_text(&progress), "Checking the download\u{2026}");
        progress.enter(UpdateStep::Installing);
        assert_eq!(step_text(&progress), "Installing\u{2026}");
        progress.enter(UpdateStep::Restarting);
        assert_eq!(step_text(&progress), "Restarting Oryn\u{2026}");
    }
}
