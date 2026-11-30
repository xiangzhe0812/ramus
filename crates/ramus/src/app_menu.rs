//! The macOS menu bar: the Ramus menu (About, Hide, Quit), plus File, Edit, View and
//! Window menus that list what the keyboard shortcuts already do.

use gpui::{App, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType};
use gpui_component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};

use crate::actions::{
    CloneRepository, Hide, HideOthers, Minimize, OpenRepository, Quit, ShowAbout, ShowAll,
    ShowChanges, ShowHistory, ShowStashes, ShowWorktrees, ToggleBranches, TogglePalette,
    ToggleRepositories, ToggleWorktrees, Zoom,
};

/// Handles the app-wide actions and binds their standard macOS shortcuts. The menu items
/// show those shortcuts next to their names.
pub fn install(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Minimize, cx| {
        if let Some(window) = cx.active_window() {
            window
                .update(cx, |_, window, _| window.minimize_window())
                .ok();
        }
    });
    cx.on_action(|_: &Zoom, cx| {
        if let Some(window) = cx.active_window() {
            window.update(cx, |_, window, _| window.zoom_window()).ok();
        }
    });
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-m", Minimize, None),
    ]);
    cx.set_menus(menus());
}

fn menus() -> Vec<Menu> {
    vec![
        Menu::new("Ramus").items([
            MenuItem::action("About Ramus", ShowAbout),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide Ramus", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit Ramus", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("Open Repository…", OpenRepository),
            MenuItem::action("Clone Repository…", CloneRepository),
            MenuItem::separator(),
            MenuItem::action("Switch Repository…", ToggleRepositories),
        ]),
        // The text fields come from gpui-component; these are its own editing actions.
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::os_action("Redo", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("View").items([
            MenuItem::action("Changes", ShowChanges),
            MenuItem::action("History", ShowHistory),
            MenuItem::action("Stashes", ShowStashes),
            MenuItem::action("Worktrees", ShowWorktrees),
            MenuItem::separator(),
            MenuItem::action("Branches…", ToggleBranches),
            MenuItem::action("Worktree Switcher…", ToggleWorktrees),
            MenuItem::action("Command Palette…", TogglePalette),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
        ]),
    ]
}

#[cfg(test)]
mod tests {
    use gpui::MenuItem;

    use super::menus;

    fn names(items: &[MenuItem]) -> Vec<&str> {
        items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action { name, .. } => Some(name.as_ref()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_ramus_menu_starts_with_about_and_ends_with_quit() {
        let menus = menus();

        let ramus = &menus[0];
        let items = names(&ramus.items);
        assert_eq!(ramus.name.as_ref(), "Ramus");
        assert_eq!(items.first(), Some(&"About Ramus"));
        assert_eq!(items.last(), Some(&"Quit Ramus"));
    }

    #[test]
    fn the_menu_bar_has_the_standard_macos_menus_in_order() {
        let menus = menus();

        let titles: Vec<&str> = menus.iter().map(|menu| menu.name.as_ref()).collect();

        assert_eq!(titles, ["Ramus", "File", "Edit", "View", "Window"]);
    }
}
