//! Ramus → About Ramus: which version is running, with a link to the project.

use gpui::{
    Context, DismissEvent, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window,
    div, px,
};

use crate::{actions::ShowUpdate, theme::Theme, update_check::Version};

const PROJECT_PAGE: &str = "https://github.com/xiangzhe0812/ramus";

/// The running version, and the newer release when the update check found one.
pub struct AboutDialog {
    newer: Option<Version>,
    focus_handle: FocusHandle,
}

impl EventEmitter<DismissEvent> for AboutDialog {}

impl Focusable for AboutDialog {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl AboutDialog {
    pub fn new(newer: Option<Version>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        Self {
            newer,
            focus_handle,
        }
    }
}

impl Render for AboutDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();

        let button = |id: &'static str, label: SharedString| {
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

        let mut buttons = div().flex().gap(px(8.)).child(
            button("project-page", "GitHub".into()).on_click(|_, _, cx| cx.open_url(PROJECT_PAGE)),
        );
        if let Some(newer) = self.newer {
            buttons = buttons.child(
                button("about-update", format!("Update to {newer}").into())
                    .bg(theme.accent)
                    .text_color(theme.accent_text)
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(ShowUpdate), cx)),
            );
        }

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
            .child(div().pt(px(10.)).child(buttons))
    }
}
