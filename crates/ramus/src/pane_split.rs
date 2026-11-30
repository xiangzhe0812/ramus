//! The draggable divider between a tab's list (files, commits, stashes, worktrees) and the
//! panel beside it. Each tab remembers its own list width in the settings.

use gpui::{
    App, AppContext, CursorStyle, DragMoveEvent, EmptyView, Entity, InteractiveElement, Pixels,
    Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use serde::{Deserialize, Serialize};

use crate::repo_state::RepoState;

/// Narrower than this and names become unreadable.
const MIN_LIST_WIDTH: f32 = 240.;
/// The panel beside the list keeps at least this much when the list is dragged wide.
const MIN_DETAIL_WIDTH: f32 = 320.;
/// Space around the two panels, and between them, where the divider sits.
pub const PANE_GAP: f32 = 12.;

/// The tab whose list is being sized.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ListPane {
    Changes,
    History,
    Stashes,
    Worktrees,
    /// The list of a picked commit's files, inside History's detail panel.
    HistoryFiles,
}

impl ListPane {
    /// The list's width until the user drags the divider.
    pub fn default_width(self) -> f32 {
        match self {
            ListPane::Changes => 330.,
            ListPane::History | ListPane::Stashes | ListPane::Worktrees => 360.,
            ListPane::HistoryFiles => 260.,
        }
    }

    /// Names the list and divider for tests: "history-list", "history-list-divider".
    pub fn name(self) -> &'static str {
        match self {
            ListPane::Changes => "changes",
            ListPane::History => "history",
            ListPane::Stashes => "stashes",
            ListPane::Worktrees => "worktrees",
            ListPane::HistoryFiles => "history-files",
        }
    }
}

/// What is being dragged while a divider moves.
pub struct DraggedDivider;

/// One tab's list width: the remembered one, then whatever the divider is dragged to.
pub struct ListWidth {
    pane: ListPane,
    width: f32,
}

impl ListWidth {
    pub fn new(pane: ListPane, repo_state: &Entity<RepoState>, cx: &App) -> Self {
        let width = repo_state
            .read(cx)
            .list_width(pane)
            .map_or(pane.default_width(), |width| width as f32);
        Self { pane, width }
    }

    /// Follows the divider while it is dragged. True when the width changed.
    pub fn follow(&mut self, event: &DragMoveEvent<DraggedDivider>) -> bool {
        let width = list_width_at(
            f32::from(event.event.position.x),
            f32::from(event.bounds.left()),
            f32::from(event.bounds.size.width),
        );
        let changed = width != self.width;
        self.width = width;
        changed
    }

    /// Remembers the width once the divider is let go.
    pub fn save(&self, repo_state: &Entity<RepoState>, cx: &mut App) {
        let (pane, width) = (self.pane, self.width as u32);
        repo_state.update(cx, |state, cx| state.set_list_width(pane, width, cx));
    }

    /// The width to draw. A width dragged on a bigger screen gives way in a smaller window.
    pub fn shown(&self, window: &Window) -> Pixels {
        px(self
            .width
            .min(widest_list(f32::from(window.viewport_size().width))))
    }

    /// The strip between the two panels that drags.
    pub fn divider(&self) -> Stateful<gpui::Div> {
        let name = format!("{}-list-divider", self.pane.name());
        div()
            .id(gpui::SharedString::from(name.clone()))
            .debug_selector(move || name.clone())
            .w(px(PANE_GAP))
            .flex_none()
            .cursor(CursorStyle::ResizeLeftRight)
            .on_drag(DraggedDivider, |_, _, _, cx| cx.new(|_| EmptyView))
    }
}

/// The list width that puts the divider under `pointer_x`, in whole points, kept between
/// the narrowest readable list and the narrowest usable detail panel. `container_left`
/// and `container_width` are those of the area holding both panels.
fn list_width_at(pointer_x: f32, container_left: f32, container_width: f32) -> f32 {
    let under_pointer = pointer_x - container_left - PANE_GAP - PANE_GAP / 2.;
    under_pointer
        .round()
        .clamp(MIN_LIST_WIDTH, widest_list(container_width))
}

/// The widest the list may be in an area `container_width` wide and still leave the
/// detail panel its room.
fn widest_list(container_width: f32) -> f32 {
    (container_width - 3. * PANE_GAP - MIN_DETAIL_WIDTH).max(MIN_LIST_WIDTH)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use gpui::{
        AppContext, Entity, Modifiers, MouseButton, Render, TestAppContext, VisualTestContext,
        Window, point, px,
    };
    use tempfile::TempDir;

    use super::{ListPane, MIN_DETAIL_WIDTH, MIN_LIST_WIDTH, PANE_GAP};
    use crate::{
        changes_view::ChangesView, history_view::HistoryView, repo_state::RepoState,
        settings::Settings, stash_view::StashView, testutil::git, theme::Theme,
        worktrees_view::WorktreesView,
    };

    const PANES: [ListPane; 4] = [
        ListPane::Changes,
        ListPane::History,
        ListPane::Stashes,
        ListPane::Worktrees,
    ];

    /// `pane`'s tab over a repository with one commit and one changed file, its settings
    /// saved to `settings.json` in `dir`.
    fn tab<'a>(
        cx: &'a mut TestAppContext,
        dir: &TempDir,
        pane: ListPane,
        settings: Settings,
    ) -> &'a mut VisualTestContext {
        let repo = dir.path().join("repo");
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "base"]);
        fs::write(repo.join("a.txt"), "a\n").unwrap();
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_global(Theme::dark());
        });
        let settings_path = dir.path().join("settings.json");
        let state = cx.new(|_| RepoState::with_settings(settings, Some(settings_path)));
        state.update(cx, |state, cx| state.open(repo, cx));
        cx.run_until_parked();
        let cx = match pane {
            ListPane::Changes => window(cx, |window, cx| ChangesView::new(state, window, cx)),
            ListPane::History => window(cx, |window, cx| HistoryView::new(state, window, cx)),
            ListPane::Stashes => window(cx, |window, cx| StashView::new(state, window, cx)),
            ListPane::Worktrees => window(cx, |window, cx| WorktreesView::new(state, window, cx)),
            ListPane::HistoryFiles => unreachable!("History's file list is tested in history_view"),
        };
        cx.run_until_parked();
        cx
    }

    fn window<V: Render + 'static>(
        cx: &mut TestAppContext,
        build: impl FnOnce(&mut Window, &mut gpui::Context<V>) -> V,
    ) -> &mut VisualTestContext {
        let (_, cx): (Entity<V>, _) = cx.add_window_view(build);
        cx
    }

    /// The debug selectors of `pane`'s list and its divider.
    fn selectors(pane: ListPane) -> (&'static str, &'static str) {
        match pane {
            ListPane::Changes => ("changes-list", "changes-list-divider"),
            ListPane::History => ("history-list", "history-list-divider"),
            ListPane::Stashes => ("stashes-list", "stashes-list-divider"),
            ListPane::Worktrees => ("worktrees-list", "worktrees-list-divider"),
            ListPane::HistoryFiles => ("history-files", "history-files-divider"),
        }
    }

    fn list_width(cx: &mut VisualTestContext, pane: ListPane) -> f32 {
        let bounds = cx
            .debug_bounds(selectors(pane).0)
            .unwrap_or_else(|| panic!("the {} list is drawn", pane.name()));
        f32::from(bounds.size.width)
    }

    /// Drags `pane`'s divider sideways by `by` points.
    fn drag_divider(cx: &mut VisualTestContext, pane: ListPane, by: f32) {
        let start = cx
            .debug_bounds(selectors(pane).1)
            .expect("the divider is drawn")
            .center();
        let end = point(start.x + px(by), start.y);
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(
            point(start.x + px(by / 2.), start.y),
            MouseButton::Left,
            Modifiers::none(),
        );
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
    }

    #[gpui::test]
    async fn dragging_each_tabs_divider_widens_its_list_and_remembers_only_that_width(
        cx: &mut TestAppContext,
    ) {
        for pane in PANES {
            let dir = TempDir::new().unwrap();
            let cx = tab(cx, &dir, pane, Settings::default());
            let before = list_width(cx, pane);
            assert_eq!(
                before,
                pane.default_width(),
                "{pane:?} starts at its default"
            );

            drag_divider(cx, pane, 100.);

            assert_eq!(list_width(cx, pane), before + 100., "{pane:?}");
            let saved = Settings::load(&dir.path().join("settings.json"));
            let widths = [
                (ListPane::Changes, saved.changes_list_width),
                (ListPane::History, saved.history_list_width),
                (ListPane::Stashes, saved.stashes_list_width),
                (ListPane::Worktrees, saved.worktrees_list_width),
            ];
            for (other, width) in widths {
                let expected = (other == pane).then_some((before + 100.) as u32);
                assert_eq!(width, expected, "{other:?} after dragging {pane:?}");
            }
        }
    }

    #[gpui::test]
    async fn the_list_stops_at_its_narrowest_width(cx: &mut TestAppContext) {
        let dir = TempDir::new().unwrap();
        let cx = tab(cx, &dir, ListPane::History, Settings::default());

        drag_divider(cx, ListPane::History, -300.);

        assert_eq!(list_width(cx, ListPane::History), MIN_LIST_WIDTH);
    }

    #[gpui::test]
    async fn the_list_opens_at_the_remembered_width(cx: &mut TestAppContext) {
        let dir = TempDir::new().unwrap();
        let settings = Settings {
            stashes_list_width: Some(500),
            ..Settings::default()
        };

        let cx = tab(cx, &dir, ListPane::Stashes, settings);

        assert_eq!(list_width(cx, ListPane::Stashes), 500.);
    }

    #[gpui::test]
    async fn a_remembered_width_too_wide_for_the_window_leaves_the_detail_its_room(
        cx: &mut TestAppContext,
    ) {
        let dir = TempDir::new().unwrap();
        let settings = Settings {
            worktrees_list_width: Some(5000),
            ..Settings::default()
        };

        let cx = tab(cx, &dir, ListPane::Worktrees, settings);

        let window_width = f32::from(cx.update(|window, _| window.viewport_size().width));
        assert_eq!(
            list_width(cx, ListPane::Worktrees),
            window_width - 3. * PANE_GAP - MIN_DETAIL_WIDTH
        );
    }
}
