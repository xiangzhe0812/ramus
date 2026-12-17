//! Ramus → About Ramus: which version is running, with a link to the project.

use gpui::{
    Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Render, SharedString, Styled, Subscription, Window,
    div, prelude::FluentBuilder, px,
};

use crate::{
    actions::ShowUpdate,
    theme::Theme,
    ui::{Button, icon},
    update_check::{UpdateCheck, UpdateStatus},
};

const PROJECT_PAGE: &str = "https://github.com/xiangzhe0812/ramus";

/// The running version, and what the update check knows: up to date, still checking,
/// couldn't check, or the newer release, with a button to install it.
pub struct AboutDialog {
    update_check: Entity<UpdateCheck>,
    focus_handle: FocusHandle,
    _observe: Subscription,
}

impl EventEmitter<DismissEvent> for AboutDialog {}

impl Focusable for AboutDialog {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl AboutDialog {
    pub fn new(
        update_check: Entity<UpdateCheck>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        // A check that finishes while About is open changes what it says.
        let _observe = cx.observe(&update_check, |_, _, cx| cx.notify());
        Self {
            update_check,
            focus_handle,
            _observe,
        }
    }
}

impl Render for AboutDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();

        let button = |id: &'static str, label: SharedString| Button::new(id, label, &theme);

        let status = self.update_check.read(cx).status();
        let mut buttons = div().flex().gap(px(8.)).child(
            button("project-page", "GitHub".into()).on_click(|_, _, cx| cx.open_url(PROJECT_PAGE)),
        );
        if let UpdateStatus::Newer(newer) = status {
            buttons = buttons.child(
                button("about-update", format!("Update to {newer}").into())
                    .debug_selector("about-update")
                    .primary()
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(ShowUpdate), cx)),
            );
        }
        let update_line = |selector: &'static str, text: &'static str| {
            div()
                .debug_selector(move || selector.into())
                .flex()
                .items_center()
                .gap(px(4.))
                .text_color(theme.text_muted)
                .text_size(px(theme.metrics.text_sm))
                .when(selector == "about-up-to-date", |line| {
                    line.child(icon("check", 12., theme.diff_added_sign))
                })
                .child(text)
        };
        let update_line = match status {
            UpdateStatus::UpToDate => Some(update_line("about-up-to-date", "You're up to date")),
            UpdateStatus::Checking => Some(update_line("about-checking", "Checking for updates…")),
            UpdateStatus::CouldNotCheck => Some(update_line(
                "about-could-not-check",
                "Couldn't check for updates",
            )),
            // The Update button says it.
            UpdateStatus::Newer(_) => None,
        };

        div()
            .id("about")
            .track_focus(&self.focus_handle)
            .w(px(320.))
            .p(px(20.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .rounded(px(theme.metrics.radius_md))
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|_, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.emit(DismissEvent);
                }
            }))
            .child(
                div()
                    .text_size(px(theme.metrics.text_lg))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child("Ramus"),
            )
            .child(
                div()
                    .debug_selector(|| "about-version".into())
                    .text_color(theme.text_muted)
                    .child(concat!("Version ", env!("CARGO_PKG_VERSION"))),
            )
            .child(
                div()
                    .text_color(theme.text_muted)
                    .text_size(px(theme.metrics.text_sm))
                    .child("A Git desktop client for macOS"),
            )
            .children(update_line)
            .child(div().pt(px(10.)).child(buttons))
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext, TestAppContext};

    use super::AboutDialog;
    use crate::{
        github::Endpoints,
        theme::Theme,
        update_check::{UpdateCheck, UpdateStatus},
    };

    /// The selector About draws its update line under, for `status`.
    fn update_line_for(status: UpdateStatus, cx: &mut TestAppContext) -> Option<&'static str> {
        cx.update(|cx| cx.set_global(Theme::dark()));
        let check = cx.new(|_| UpdateCheck::new(Endpoints::default()));
        check.update(cx, |check, _| check.set_status(status));
        let (_, cx) = cx.add_window_view(|window, cx| AboutDialog::new(check, window, cx));
        cx.run_until_parked();
        [
            "about-up-to-date",
            "about-checking",
            "about-could-not-check",
            "about-update",
        ]
        .into_iter()
        .find(|selector| cx.debug_bounds(selector).is_some())
    }

    #[gpui::test]
    fn about_says_when_ramus_is_up_to_date(cx: &mut TestAppContext) {
        assert_eq!(
            update_line_for(UpdateStatus::UpToDate, cx),
            Some("about-up-to-date")
        );
    }

    #[gpui::test]
    fn about_says_while_it_is_checking(cx: &mut TestAppContext) {
        assert_eq!(
            update_line_for(UpdateStatus::Checking, cx),
            Some("about-checking")
        );
    }

    #[gpui::test]
    fn about_says_when_it_could_not_check(cx: &mut TestAppContext) {
        assert_eq!(
            update_line_for(UpdateStatus::CouldNotCheck, cx),
            Some("about-could-not-check")
        );
    }

    #[gpui::test]
    fn about_offers_the_newer_release(cx: &mut TestAppContext) {
        let newer = crate::update_check::Version::parse_tag("v99.0.0").unwrap();
        assert_eq!(
            update_line_for(UpdateStatus::Newer(newer), cx),
            Some("about-update")
        );
    }
}
