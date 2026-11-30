//! Small pieces of UI shared by several views.

use std::path::Path;

use gpui::{
    AnyElement, App, BoxShadow, ClickEvent, Div, ElementId, InteractiveElement, IntoElement,
    Keystroke, ParentElement, RenderOnce, Rgba, SharedString, StatefulInteractiveElement, Styled,
    Svg, Window, div, point, prelude::FluentBuilder, px, svg,
};
use gpui_component::{Sizable, kbd::Kbd, skeleton::Skeleton, spinner::Spinner, tag::Tag};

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

/// How a button looks: the one main action of a place, an ordinary one, or one that
/// throws work away.
#[derive(Clone, Copy)]
enum ButtonStyle {
    Primary,
    Outline,
    Danger,
    /// Outlined in a notice's own colour, so it belongs to that notice.
    Tinted {
        border: Rgba,
        hover: Rgba,
    },
}

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A button in the theme's colours. Disabled or busy, it shows so and ignores clicks.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    style: ButtonStyle,
    disabled: bool,
    busy: bool,
    confirming: bool,
    full_width: bool,
    count: Option<u32>,
    stops_window_drag: bool,
    selector: Option<&'static str>,
    on_click: Option<ClickHandler>,
    theme: Theme,
}

const BUTTON_PADDING: f32 = 12.;
const BUTTON_GAP: f32 = 8.;

impl Button {
    /// An outlined button; `.primary()` or `.danger()` change that.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, theme: &Theme) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            style: ButtonStyle::Outline,
            disabled: false,
            busy: false,
            confirming: false,
            full_width: false,
            count: None,
            stops_window_drag: false,
            selector: None,
            on_click: None,
            theme: theme.clone(),
        }
    }

    /// The one main action of its place, filled in the accent colour.
    pub fn primary(mut self) -> Self {
        self.style = ButtonStyle::Primary;
        self
    }

    /// An action that throws work away, in red.
    pub fn danger(mut self) -> Self {
        self.style = ButtonStyle::Danger;
        self
    }

    /// Outlined in `border`, filling with `hover` under the pointer: for a button inside a
    /// coloured notice.
    pub fn tinted(mut self, border: Rgba, hover: Rgba) -> Self {
        self.style = ButtonStyle::Tinted { border, hover };
        self
    }

    /// Greyed out, for when there is nothing for it to do yet.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Shows a spinner while the action it started runs, and can't be clicked again.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// Filled in red while it waits for the second click that confirms it.
    pub fn confirming(mut self, confirming: bool) -> Self {
        self.confirming = confirming;
        self
    }

    /// As wide as its container, for the button under a form.
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    /// A small count after the label, such as the commits waiting to be pushed.
    pub fn count(mut self, count: Option<u32>) -> Self {
        self.count = count;
        self
    }

    /// For a button in the title bar: pressing it must not start dragging the window.
    pub fn stops_window_drag(mut self) -> Self {
        self.stops_window_drag = true;
        self
    }

    /// The name tests find the button by.
    pub fn debug_selector(mut self, selector: &'static str) -> Self {
        self.selector = Some(selector);
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let theme = self.theme;
        let enabled = !self.disabled && !self.busy;
        // A busy button keeps its colours: the click is being acted on, not refused.
        let (background, text, border) = match (self.style, self.disabled) {
            (ButtonStyle::Primary, false) => (Some(theme.accent), theme.accent_text, None),
            (ButtonStyle::Primary, true) => (Some(theme.pill_active), theme.text_muted, None),
            (ButtonStyle::Outline, false) => (None, theme.text, Some(theme.border)),
            (ButtonStyle::Tinted { border, .. }, false) => (None, theme.text, Some(border)),
            (ButtonStyle::Danger, false) => (
                self.confirming.then_some(theme.error_background),
                theme.error_text,
                Some(theme.error_border),
            ),
            (_, true) => (None, theme.text_muted, Some(theme.border)),
        };
        let hover = match self.style {
            ButtonStyle::Primary => theme.accent_hover,
            ButtonStyle::Outline => theme.surface_selected,
            ButtonStyle::Danger => theme.error_background,
            ButtonStyle::Tinted { hover, .. } => hover,
        };
        div()
            .id(self.id)
            .when_some(self.selector, |button, selector| {
                button.debug_selector(move || selector.to_owned())
            })
            .h(px(theme.metrics.control_height))
            .px(px(BUTTON_PADDING))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(BUTTON_GAP))
            .when(self.full_width, |button| button.w_full())
            .rounded(px(theme.metrics.radius_md))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(text)
            .when_some(background, |button, background| button.bg(background))
            .when_some(border, |button, border| {
                button.border_1().border_color(border)
            })
            .when(self.busy, |button| {
                button.child(Spinner::new().small().color(text.into()))
            })
            .child(div().truncate().child(self.label))
            .when_some(self.count, |button, count| {
                button.child(
                    div()
                        .px(px(7.))
                        .rounded(px(theme.metrics.radius_md))
                        .text_size(px(theme.metrics.text_xs))
                        .bg(theme.accent_chip)
                        .child(count.to_string()),
                )
            })
            .when(self.stops_window_drag, |button| {
                button.on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            })
            .when(enabled, |button| {
                button
                    .cursor_pointer()
                    .hover(move |button| button.bg(hover))
                    .when_some(self.on_click, |button, handler| button.on_click(handler))
            })
    }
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

#[cfg(test)]
mod button_tests {
    use std::{cell::Cell, rc::Rc};

    use gpui::{
        Context, InteractiveElement, IntoElement, ParentElement, Render, Styled, TestAppContext,
        Window, div,
    };

    use super::Button;
    use crate::theme::Theme;

    /// A window holding one button that counts its clicks.
    struct OneButton {
        disabled: bool,
        busy: bool,
        clicks: Rc<Cell<usize>>,
    }

    impl Render for OneButton {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.clicks.clone();
            div().size_full().child(
                Button::new("the-button", "Go", cx.global::<Theme>())
                    .debug_selector("the-button")
                    .disabled(self.disabled)
                    .busy(self.busy)
                    .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
            )
        }
    }

    fn clicks_after_one_click(disabled: bool, busy: bool, cx: &mut TestAppContext) -> usize {
        cx.update(|cx| cx.set_global(Theme::dark()));
        let clicks = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view({
            let clicks = clicks.clone();
            move |_, _| OneButton {
                disabled,
                busy,
                clicks,
            }
        });
        let bounds = cx.debug_bounds("the-button").expect("the button is drawn");

        cx.simulate_click(bounds.center(), gpui::Modifiers::none());

        clicks.get()
    }

    #[gpui::test]
    fn a_button_runs_its_action_when_clicked(cx: &mut TestAppContext) {
        assert_eq!(clicks_after_one_click(false, false, cx), 1);
    }

    #[gpui::test]
    fn a_disabled_button_ignores_clicks(cx: &mut TestAppContext) {
        assert_eq!(clicks_after_one_click(true, false, cx), 0);
    }

    #[gpui::test]
    fn a_busy_button_ignores_clicks(cx: &mut TestAppContext) {
        assert_eq!(clicks_after_one_click(false, true, cx), 0);
    }

    /// A title bar holding one button; it counts the presses that reach it.
    struct TitleBarWithButton {
        presses: Rc<Cell<usize>>,
    }

    impl Render for TitleBarWithButton {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let presses = self.presses.clone();
            div()
                .size_full()
                .on_mouse_down(gpui::MouseButton::Left, move |_, _, _| {
                    presses.set(presses.get() + 1)
                })
                .child(
                    Button::new("in-title-bar", "Go", cx.global::<Theme>())
                        .debug_selector("in-title-bar")
                        .stops_window_drag(),
                )
        }
    }

    #[gpui::test]
    fn pressing_a_title_bar_button_does_not_reach_the_bar_behind_it(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::dark()));
        let presses = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view({
            let presses = presses.clone();
            move |_, _| TitleBarWithButton { presses }
        });
        let bounds = cx
            .debug_bounds("in-title-bar")
            .expect("the button is drawn");

        cx.simulate_click(bounds.center(), gpui::Modifiers::none());

        assert_eq!(presses.get(), 0, "the bar would have started a window drag");
    }
}
