//! The row under the title bar that switches between Changes, History, Stashes and
//! Worktrees. It sends the same actions as ⌘1 to ⌘4.

use gpui::{
    Action, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::FluentBuilder, px,
};

use crate::{
    actions::{ShowChanges, ShowHistory, ShowStashes, ShowWorktrees},
    theme::Theme,
};

/// The views the window can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Changes,
    History,
    Stashes,
    Worktrees,
}

const TAB_ROW_HEIGHT: f32 = 36.;
/// Matches the space around the panels below.
const EDGE_GAP: f32 = 12.;
/// The line under the active tab.
const INDICATOR_HEIGHT: f32 = 2.;

/// The tabs, with `active` marked by a line under its name.
pub fn tab_row(active: Tab, theme: &Theme) -> impl IntoElement {
    let tabs: [(Tab, &'static str, Box<dyn Action>); 4] = [
        (Tab::Changes, "Changes", Box::new(ShowChanges)),
        (Tab::History, "History", Box::new(ShowHistory)),
        (Tab::Stashes, "Stashes", Box::new(ShowStashes)),
        (Tab::Worktrees, "Worktrees", Box::new(ShowWorktrees)),
    ];
    div()
        .h(px(TAB_ROW_HEIGHT))
        .flex_none()
        .flex()
        .items_end()
        .gap(px(20.))
        .px(px(EDGE_GAP + 4.))
        .mb(px(EDGE_GAP))
        .border_b_1()
        .border_color(theme.border)
        .children(tabs.map(|(tab, label, action)| {
            let is_active = tab == active;
            div()
                .id(label)
                .debug_selector(move || format!("tab-{label}"))
                .h_full()
                .flex()
                .flex_col()
                .justify_end()
                .cursor_pointer()
                .text_color(if is_active {
                    theme.text
                } else {
                    theme.text_muted
                })
                .hover(|tab| tab.text_color(theme.text))
                .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
                .child(
                    div()
                        .pb(px(8.))
                        .font_weight(if is_active {
                            gpui::FontWeight::SEMIBOLD
                        } else {
                            gpui::FontWeight::MEDIUM
                        })
                        .child(label),
                )
                .child(
                    div()
                        .h(px(INDICATOR_HEIGHT))
                        .rounded_t(px(INDICATOR_HEIGHT))
                        .when(is_active, |line| line.bg(theme.text)),
                )
        }))
}
