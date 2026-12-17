//! The dialog the title bar's Update pill opens: install the newer release and restart,
//! or, when this copy can't replace itself, the command that installs it.

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use gpui::{
    ClipboardItem, Context, DismissEvent, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Render, SharedString, Styled, Task, Window, div,
    prelude::FluentBuilder, px,
};

use crate::{
    github::Endpoints,
    theme::{MONO_FONT, Theme},
    ui::Button,
    update_check::{INSTALL_COMMAND, Version, release_page},
    update_install::{Stage, download_release, install_disk_image, reopen_after_quit},
};

/// How often the dialog looks for news from the install running on another thread.
const PROGRESS_POLL: Duration = Duration::from_millis(100);

/// What installing from the app needs: where releases are, and the app to replace.
pub struct Installer {
    pub endpoints: Endpoints,
    pub app: PathBuf,
}

/// Where installing from the dialog is up to.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Install {
    NotStarted,
    Running(Stage),
    Failed(String),
}

/// The newer release `version`: an Install button when `installer` is there, and always
/// the install command, with Copy and a link to the release notes.
pub struct UpdateDialog {
    version: Version,
    installer: Option<Installer>,
    install: Install,
    /// Set when the dialog goes away, so a download still running stops.
    cancelled: Arc<AtomicBool>,
    _install_task: Option<Task<()>>,
    /// Copy was clicked, so the button says so.
    copied: bool,
    focus_handle: FocusHandle,
}

impl EventEmitter<DismissEvent> for UpdateDialog {}

impl Focusable for UpdateDialog {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Drop for UpdateDialog {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl UpdateDialog {
    pub fn new(
        version: Version,
        installer: Option<Installer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        Self {
            version,
            installer,
            install: Install::NotStarted,
            cancelled: Arc::default(),
            _install_task: None,
            copied: false,
            focus_handle,
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(INSTALL_COMMAND.to_owned()));
        self.copied = true;
        cx.notify();
    }

    /// Downloads, checks and installs the release on a background thread, showing each
    /// stage; then reopens the new app and quits this one.
    fn install(&mut self, cx: &mut Context<Self>) {
        let Some(installer) = &self.installer else {
            return;
        };
        if matches!(self.install, Install::Running(_)) {
            return;
        }
        let (endpoints, app, version) = (
            installer.endpoints.clone(),
            installer.app.clone(),
            self.version,
        );
        let cancelled = self.cancelled.clone();
        let (stages, news) = mpsc::channel();
        let finished: Arc<Mutex<Option<Result<(), String>>>> = Arc::default();
        cx.background_executor()
            .spawn({
                let finished = finished.clone();
                async move {
                    let mut report = |stage| {
                        let _ = stages.send(stage);
                    };
                    let result =
                        install_release(&endpoints, version, &app, &cancelled, &mut report);
                    *finished.lock().expect("result slot") = Some(result);
                }
            })
            .detach();
        self.install = Install::Running(Stage::Downloading(None));
        cx.notify();
        // The install reports from another thread, so look for news a few times a second.
        self._install_task = Some(cx.spawn(async move |this, cx| {
            let result = loop {
                cx.background_executor().timer(PROGRESS_POLL).await;
                let latest = news.try_iter().last();
                let done = finished.lock().expect("result slot").take();
                let alive = this.update(cx, |this, cx| {
                    if let Some(stage) = latest {
                        this.install = Install::Running(stage);
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    return;
                }
                if let Some(result) = done {
                    break result;
                }
            };
            let _ = this.update(cx, |this, cx| match result {
                // The new app opens once this one has quit.
                Ok(()) => cx.quit(),
                Err(error) => {
                    this.install = Install::Failed(error);
                    cx.notify();
                }
            });
        }));
    }
}

/// Downloads, checks and installs `version` in place of `app`, then arranges for the new
/// app to open once this one quits. Blocks.
fn install_release(
    endpoints: &Endpoints,
    version: Version,
    app: &std::path::Path,
    cancelled: &AtomicBool,
    report: &mut dyn FnMut(Stage),
) -> Result<(), String> {
    let folder =
        tempfile::tempdir().map_err(|error| format!("couldn't make a download folder: {error}"))?;
    let dmg = download_release(endpoints, version, folder.path(), cancelled, report)?;
    report(Stage::Installing);
    install_disk_image(&dmg, app)?;
    reopen_after_quit(app)
}

/// What the Install button says while the install runs.
fn stage_label(stage: Stage) -> String {
    match stage {
        Stage::Downloading(Some(percent)) => format!("Downloading… {percent}%"),
        Stage::Downloading(None) => "Downloading…".into(),
        Stage::Checking => "Checking…".into(),
        Stage::Installing => "Installing…".into(),
    }
}

impl Render for UpdateDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let version = self.version;
        let can_install = self.installer.is_some();
        let running = matches!(self.install, Install::Running(_));

        let button = |id: &'static str, label: &'static str| Button::new(id, label, &theme);
        let install_label: SharedString = match &self.install {
            Install::NotStarted => "Install and restart".into(),
            Install::Running(stage) => stage_label(*stage).into(),
            Install::Failed(_) => "Try again".into(),
        };
        let error = match &self.install {
            Install::Failed(error) => Some(error.clone()),
            _ => None,
        };
        let command_intro = if can_install {
            "Or quit Ramus (⌘Q) and run this in Terminal:"
        } else {
            "Quit Ramus (⌘Q), then run this in Terminal to install it:"
        };

        let copy = button(
            "copy-install-command",
            if self.copied {
                "Copied"
            } else {
                "Copy command"
            },
        )
        .debug_selector("copy-install-command")
        .when(!can_install, |copy| copy.primary())
        .on_click(cx.listener(|this, _, _, cx| this.copy(cx)));
        let notes = button("release-notes", "Release notes")
            .on_click(move |_, _, cx| cx.open_url(&release_page(version)));

        div()
            .id("update")
            .track_focus(&self.focus_handle)
            .w(px(560.))
            .flex()
            .flex_col()
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .rounded(px(theme.metrics.radius_md))
            .shadow_lg()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|_, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.emit(DismissEvent);
                }
            }))
            .child(
                div()
                    .h(px(44.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .border_b_1()
                    .border_color(theme.border)
                    .text_size(px(theme.metrics.text_lg))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(SharedString::from(format!("Ramus {version} is out"))),
            )
            .child(
                div()
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .when(can_install, |body| {
                        body.child(
                            div()
                                .text_color(theme.text_muted)
                                .child("Ramus downloads it, checks it, and restarts to finish."),
                        )
                        .children(error.map(|error| {
                            div()
                                .debug_selector(|| "install-error".into())
                                .text_color(theme.error_text)
                                .child(error)
                        }))
                        .child(
                            div()
                                .flex()
                                .gap(px(8.))
                                .child(
                                    Button::new("install-update", install_label, &theme)
                                        .debug_selector("install-update")
                                        .primary()
                                        .busy(running)
                                        .on_click(cx.listener(|this, _, _, cx| this.install(cx))),
                                )
                                .child(notes),
                        )
                    })
                    .child(div().text_color(theme.text_muted).child(command_intro))
                    .child(
                        div()
                            .p(px(10.))
                            .rounded(px(theme.metrics.radius_md))
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.background)
                            .font_family(MONO_FONT)
                            .text_size(px(theme.metrics.text_sm))
                            .child(INSTALL_COMMAND),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(copy)
                            .when(!can_install, |row| {
                                row.child(
                                    button("release-notes", "Release notes").on_click(
                                        move |_, _, cx| cx.open_url(&release_page(version)),
                                    ),
                                )
                            }),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{Modifiers, TestAppContext, VisualTestContext};

    use super::{Install, Installer, UpdateDialog};
    use crate::{
        github::{Endpoints, fake::Fake},
        theme::Theme,
        update_check::{INSTALL_COMMAND, Version},
    };

    fn open(
        installer: Option<Installer>,
        cx: &mut TestAppContext,
    ) -> (gpui::Entity<UpdateDialog>, &mut VisualTestContext) {
        cx.update(|cx| cx.set_global(Theme::dark()));
        let version = Version::parse_tag("v9.9.9").unwrap();
        let (dialog, cx) =
            cx.add_window_view(|window, cx| UpdateDialog::new(version, installer, window, cx));
        cx.run_until_parked();
        (dialog, cx)
    }

    #[gpui::test]
    fn copy_puts_the_install_command_on_the_clipboard(cx: &mut TestAppContext) {
        let (_, cx) = open(None, cx);
        let copy = cx
            .debug_bounds("copy-install-command")
            .expect("Copy is drawn");

        cx.simulate_click(copy.center(), Modifiers::none());

        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some(INSTALL_COMMAND));
    }

    #[gpui::test]
    fn a_copy_that_cannot_replace_itself_offers_only_the_command(cx: &mut TestAppContext) {
        let (_, cx) = open(None, cx);

        assert!(cx.debug_bounds("install-update").is_none());
        assert!(cx.debug_bounds("copy-install-command").is_some());
    }

    #[gpui::test]
    fn an_install_that_fails_says_why(cx: &mut TestAppContext) {
        // The release page is up, but its files aren't built yet.
        let fake = Fake::default().reply(
            "/xiangzhe0812/ramus/releases/download/v9.9.9/SHA256SUMS.txt",
            &["STATUS 404"],
        );
        let address = fake.serve();
        let app = tempfile::tempdir().unwrap();
        let installer = Installer {
            endpoints: Endpoints {
                web: address.clone(),
                api: address,
            },
            app: app.path().join("Ramus.app"),
        };
        let (dialog, cx) = open(Some(installer), cx);
        let install = cx.debug_bounds("install-update").expect("Install is drawn");

        cx.simulate_click(install.center(), Modifiers::none());
        // The fake answers on real threads, so step the clock until the dialog hears back.
        for _ in 0..200 {
            cx.executor().advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
            if matches!(
                dialog.read_with(cx, |d, _| d.install.clone()),
                Install::Failed(_)
            ) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }

        let install = dialog.read_with(cx, |dialog, _| dialog.install.clone());
        assert!(
            matches!(&install, Install::Failed(error) if error.contains("isn't ready to download yet")),
            "{install:?}"
        );
        assert!(cx.debug_bounds("install-error").is_some());
    }
}
