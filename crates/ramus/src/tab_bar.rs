//! The row under the title bar that switches between Changes, History, Stashes and
//! Worktrees. It sends the same actions as ⌘1 to ⌘4.

use gpui::{
    Action, AnimationExt, InteractiveElement, IntoElement, ParentElement, SpringAnimation,
    SpringConfig, StatefulInteractiveElement, Styled, div, px,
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
/// Every tab is this wide, so the line under the active one knows where to go.
const TAB_WIDTH: f32 = 88.;
/// The line under the active tab.
const INDICATOR_HEIGHT: f32 = 2.;
/// How the line slides to a newly picked tab: quick, with a slight settle.
const INDICATOR_SPRING: SpringConfig = SpringConfig::new(500., 40., 1.);

/// The tabs, with `active` marked by a line under its name.
pub fn tab_row(active: Tab, theme: &Theme) -> impl IntoElement {
    let tabs: [(Tab, &'static str, Box<dyn Action>); 4] = [
        (Tab::Changes, "Changes", Box::new(ShowChanges)),
        (Tab::History, "History", Box::new(ShowHistory)),
        (Tab::Stashes, "Stashes", Box::new(ShowStashes)),
        (Tab::Worktrees, "Worktrees", Box::new(ShowWorktrees)),
    ];
    let active_index = tabs
        .iter()
        .position(|(tab, _, _)| *tab == active)
        .unwrap_or_default();
    div()
        .h(px(TAB_ROW_HEIGHT))
        .flex_none()
        .relative()
        .flex()
        .px(px(EDGE_GAP))
        .mb(px(EDGE_GAP))
        .border_b_1()
        .border_color(theme.border)
        .children(tabs.map(|(tab, label, action)| {
            let is_active = tab == active;
            div()
                .id(label)
                .debug_selector(move || format!("tab-{label}"))
                .w(px(TAB_WIDTH))
                .h_full()
                .flex()
                .items_end()
                .justify_center()
                .pb(px(8. + INDICATOR_HEIGHT))
                .cursor_pointer()
                .text_color(if is_active {
                    theme.text
                } else {
                    theme.text_muted
                })
                .font_weight(if is_active {
                    gpui::FontWeight::SEMIBOLD
                } else {
                    gpui::FontWeight::MEDIUM
                })
                .hover(|tab| tab.text_color(theme.text))
                .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
                .child(label)
        }))
        .child(
            div()
                .debug_selector(|| "tab-indicator".into())
                .absolute()
                .bottom_0()
                .w(px(TAB_WIDTH))
                .h(px(INDICATOR_HEIGHT))
                .rounded_t(px(INDICATOR_HEIGHT))
                .bg(theme.text)
                .with_spring(
                    "tab-indicator",
                    SpringAnimation::new(INDICATOR_SPRING)
                        .to(px(EDGE_GAP + active_index as f32 * TAB_WIDTH)),
                    |line, left| line.left(left),
                ),
        )
}
