//! Small pieces of UI shared by several views.

use std::path::Path;

use gpui::{
    AnyElement, BoxShadow, Div, IntoElement, Keystroke, ParentElement, Rgba, SharedString, Styled,
    Svg, div, point, px, svg,
};
use gpui_component::{kbd::Kbd, skeleton::Skeleton, spinner::Spinner, tag::Tag};

use crate::theme::Theme;

/// One of the rounded panels the views are made of: surface colour, hairline border, and the
/// soft drop shadow the design gives them.
pub fn panel(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .rounded(px(theme.metrics.radius_lg))
        .shadow(vec![BoxShadow {
            color: theme.panel_shadow.into(),
            offset: point(px(0.), px(8.)),
            blur_radius: px(24.),
            spread_radius: px(0.),
            inset: false,
        }])
        .overflow_hidden()
}

/// One of the bundled icons (`"repository"`, `"worktree"`, `"branch"`, `"search"`, `"clone"`,
/// `"close"`, `"check"`), drawn in `color`.
pub fn icon(name: &str, size: f32, color: Rgba) -> Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
        .flex_none()
        .text_color(color)
}

/// What a status tag says about the thing it labels, which picks its colour.
#[derive(Clone, Copy)]
pub enum Tone {
    /// A plain fact: a count, "main".
    Neutral,
    /// All is well: "open".
    Good,
    /// Worth a look: "locked".
    Caution,
    /// Something is wrong: "missing".
    Bad,
}

/// A small coloured label, in the theme's colours for `tone`.
pub fn status_tag(text: impl Into<SharedString>, tone: Tone, theme: &Theme) -> Tag {
    let (background, foreground) = match tone {
        Tone::Neutral => (theme.pill_active, theme.text_muted),
        Tone::Good => (theme.added.background, theme.added.text),
        Tone::Caution => (theme.modified.background, theme.modified.text),
        Tone::Bad => (theme.deleted.background, theme.deleted.text),
    };
    Tag::custom(background.into(), foreground.into(), background.into())
        .flex_none()
        .child(text.into())
}

/// Rows that stand in for a list while it loads: a title bar and a shorter detail bar each.
pub fn skeleton_rows(count: usize) -> AnyElement {
    /// Varied widths, so the placeholder reads as a list and not as a pattern.
    const TITLE_WIDTHS: [f32; 4] = [220., 180., 240., 160.];
    div()
        .flex_1()
        .min_h_0()
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(18.))
        .children((0..count).map(|row| {
            let width = TITLE_WIDTHS[row % TITLE_WIDTHS.len()];
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(Skeleton::new().h(px(12.)).w(px(width)))
                .child(Skeleton::new().secondary().h(px(10.)).w(px(width * 0.6)))
        }))
        .into_any_element()
}

/// A spinner with a short note beside it, centred in the space it is given.
pub fn loading(text: impl Into<SharedString>, theme: &Theme) -> AnyElement {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .text_color(theme.text_muted)
        .child(Spinner::new().color(theme.text_muted.into()))
        .child(text.into())
        .into_any_element()
}

/// A keyboard shortcut drawn as key caps, from a keystroke such as `"cmd-shift-o"`.
/// The strings are written in the code, so one that doesn't parse is a bug.
pub fn key_cap(keystroke: &'static str) -> Kbd {
    let stroke = Keystroke::parse(keystroke)
        .ok()
        .unwrap_or_else(|| panic!("{keystroke:?} is not a keystroke"));
    Kbd::new(stroke)
}

/// `path` as the user would write it: the home folder shortened to `~`. Compared by path
/// component, so `/Users/me2/x` is not mistaken for something inside `/Users/me`.
pub fn abbreviate_home(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::abbreviate_home;

    #[test]
    fn the_home_folder_becomes_a_tilde() {
        let home = Some(Path::new("/Users/me"));
        assert_eq!(
            abbreviate_home(Path::new("/Users/me/dev/ramus"), home),
            "~/dev/ramus"
        );
        assert_eq!(abbreviate_home(Path::new("/Users/me"), home), "~");
    }

    #[test]
    fn a_folder_that_only_shares_a_prefix_is_left_alone() {
        let home = Some(Path::new("/Users/me"));
        assert_eq!(
            abbreviate_home(Path::new("/Users/me2/x"), home),
            "/Users/me2/x"
        );
        assert_eq!(abbreviate_home(Path::new("/tmp/x"), home), "/tmp/x");
    }

    #[test]
    fn without_a_home_nothing_is_shortened() {
        assert_eq!(
            abbreviate_home(Path::new("/Users/me/x"), None),
            "/Users/me/x"
        );
    }
}
