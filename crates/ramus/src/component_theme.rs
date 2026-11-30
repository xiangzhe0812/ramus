//! Maps Ramus's theme onto gpui-component, so its text inputs match the rest of the UI.

use gpui::{App, Hsla, px};
use gpui_component::ThemeMode;

use crate::theme::{MONO_FONT, Theme, UI_FONT};

pub fn apply(theme: &Theme, cx: &mut App) {
    // Switching modes reloads the library's colors, so set the mode before overriding them.
    let mode = if theme.is_dark() {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    gpui_component::Theme::change(mode, None, cx);

    // `update`, not `global_mut`: the library keeps each color twice, and some components
    // (key caps among them) paint from the second copy, which only `update` keeps in step.
    gpui_component::Theme::update(cx, |component| {
        let colors = &mut component.colors;
        colors.background = theme.background.into();
        colors.foreground = theme.text.into();
        colors.muted = theme.pill_active.into();
        colors.muted_foreground = theme.text_muted.into();
        colors.border = theme.border.into();
        colors.input = theme.border.into();
        colors.caret = theme.text.into();
        colors.ring = theme.focus.into();
        colors.primary = theme.focus.into();
        colors.selection = Hsla::from(theme.focus).opacity(0.35);
        component.font_family = UI_FONT.into();
        component.mono_font_family = MONO_FONT.into();
        component.font_size = px(theme.metrics.text_base);
        component.radius = px(theme.metrics.radius_md);
        component.radius_lg = px(theme.metrics.radius_lg);
    });
}

#[cfg(test)]
mod tests {
    use gpui::{Hsla, TestAppContext};

    use crate::theme::Theme;

    /// gpui-component paints some things, such as key caps, from its tokens rather than its
    /// colors; both must carry ours.
    #[gpui::test]
    fn the_components_paint_with_our_colors_in_light_and_dark(cx: &mut TestAppContext) {
        for theme in [Theme::light(), Theme::dark()] {
            cx.update(|cx| {
                gpui_component::init(cx);

                super::apply(&theme, cx);

                let component = gpui_component::Theme::global(cx);
                assert_eq!(component.tokens.muted.color, Hsla::from(theme.pill_active));
                assert_eq!(
                    component.tokens.background.color,
                    Hsla::from(theme.background)
                );
                assert_eq!(component.tokens.border.color, Hsla::from(theme.border));
            });
        }
    }
}
