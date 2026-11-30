//! The dialog the title bar's Update pill opens: the command that installs the newer release.

use gpui::{
    ClipboardItem, Context, DismissEvent, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Render, SharedString, StatefulInteractiveElement,
    Styled, Window, div, px,
};

use crate::{
    theme::{MONO_FONT, Theme},
    update_check::{INSTALL_COMMAND, Version, release_page},
};

/// How to install `version`, the newer release, with Copy and a link to its notes.
pub struct UpdateDialog {
    version: Version,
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

impl UpdateDialog {
    pub fn new(version: Version, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        Self {
            version,
            copied: false,
            focus_handle,
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(INSTALL_COMMAND.to_owned()));
        self.copied = true;
        cx.notify();
    }
}

impl Render for UpdateDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let version = self.version;

        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .h(px(theme.metrics.control_height))
                .px(px(10.))
                .flex()
                .items_center()
                .rounded(px(theme.metrics.radius_md))
                .cursor_pointer()
                .border_1()
                .border_color(theme.border)
                .hover(|b| b.bg(theme.surface_selected))
                .child(label)
        };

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
                    .child(
                        div()
                            .text_color(theme.text_muted)
                            .child("Quit Ramus (⌘Q), then run this in Terminal to install it:"),
                    )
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
                            .child(
                                button(
                                    "copy-install-command",
                                    if self.copied {
                                        "Copied"
                                    } else {
                                        "Copy command"
                                    },
                                )
                                .debug_selector(|| "copy-install-command".into())
                                .bg(theme.accent)
                                .text_color(theme.accent_text)
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .on_click(cx.listener(|this, _, _, cx| this.copy(cx))),
                            )
                            .child(
                                button("release-notes", "Release notes")
                                    .on_click(move |_, _, cx| cx.open_url(&release_page(version))),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext};

    use super::UpdateDialog;
    use crate::{
        theme::Theme,
        update_check::{INSTALL_COMMAND, Version},
    };

    #[gpui::test]
    fn copy_puts_the_install_command_on_the_clipboard(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::dark()));
        let version = Version::parse_tag("v9.9.9").unwrap();
        let (_, cx) = cx.add_window_view(|window, cx| UpdateDialog::new(version, window, cx));
        cx.run_until_parked();
        let copy = cx
            .debug_bounds("copy-install-command")
            .expect("Copy is drawn");

        cx.simulate_click(copy.center(), Modifiers::none());

        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some(INSTALL_COMMAND));
    }
}
