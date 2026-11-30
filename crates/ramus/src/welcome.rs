use gpui::{
    Bounds, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Render, Rgba,
    StatefulInteractiveElement, Styled, Window, canvas, div, fill, point, px, size,
};

use crate::{
    actions::{CloneRepository, OpenRepository},
    theme::Theme,
    ui::key_cap,
};

/// Shown when no repository is open.
pub struct Welcome;

/// The space between the dots behind the Welcome screen.
const DOT_SPACING: f32 = 22.;
const DOT_SIZE: f32 = 2.;
/// How strong the dots are at their strongest, in the middle; they fade out towards the edges.
const DOT_OPACITY: f32 = 0.6;

/// How strongly a dot at (`x`, `y`) from the middle shows: fully at the middle, fading
/// along an ellipse that reaches nothing at the window's sides, top and bottom.
fn dot_strength(x: f32, y: f32, half_width: f32, half_height: f32) -> f32 {
    let distance = ((x / half_width).powi(2) + (y / half_height).powi(2)).sqrt();
    (1. - distance).clamp(0., 1.)
}

/// A grid of small dots, faded towards the edges, painted under the Welcome text.
fn paint_dots(bounds: Bounds<Pixels>, color: Rgba, window: &mut Window) {
    let center = bounds.center();
    let half_width = f32::from(bounds.size.width) / 2.;
    let half_height = f32::from(bounds.size.height) / 2.;
    let columns = (half_width / DOT_SPACING) as i32;
    let rows = (half_height / DOT_SPACING) as i32;
    for row in -rows..=rows {
        for column in -columns..=columns {
            let (x, y) = (column as f32 * DOT_SPACING, row as f32 * DOT_SPACING);
            let strength = dot_strength(x, y, half_width, half_height);
            if strength == 0. {
                continue;
            }
            let dot = Bounds::centered_at(
                point(center.x + px(x), center.y + px(y)),
                size(px(DOT_SIZE), px(DOT_SIZE)),
            );
            let shade = Rgba {
                a: color.a * DOT_OPACITY * strength,
                ..color
            };
            window.paint_quad(fill(dot, shade).corner_radii(px(DOT_SIZE / 2.)));
        }
    }
}

impl Render for Welcome {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let dot_color = theme.text_muted;
        div()
            .size_full()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.surface)
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, _| paint_dots(bounds, dot_color, window),
                )
                .absolute()
                .inset_0(),
            )
            .child(
                div()
                    .w(px(560.))
                    .flex()
                    .flex_col()
                    .gap(px(24.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(theme.metrics.text_title))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child("Open a repository to get started"),
                            )
                            .child(div().text_color(theme.text_muted).child(
                                "Ramus works on any Git repository. Hosting accounts are optional.",
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(action_row(
                                "open-repository",
                                "Open a local repository…",
                                "cmd-o",
                                &theme,
                                cx.listener(|_, _, window, cx| {
                                    window.dispatch_action(Box::new(OpenRepository), cx)
                                }),
                            ))
                            .child(action_row(
                                "clone-repository",
                                "Clone a repository…",
                                "cmd-shift-o",
                                &theme,
                                cx.listener(|_, _, window, cx| {
                                    window.dispatch_action(Box::new(CloneRepository), cx)
                                }),
                            )),
                    ),
            )
    }
}

/// One of the big buttons under the heading: a label and its keyboard shortcut.
fn action_row(
    id: &'static str,
    label: &'static str,
    shortcut: &'static str,
    theme: &Theme,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .h(px(44.))
        .px(px(12.))
        .flex()
        .items_center()
        .rounded(px(theme.metrics.radius_md))
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .cursor_pointer()
        .hover(|style| style.bg(theme.surface_selected))
        .on_click(on_click)
        .child(
            div()
                .flex_1()
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(label),
        )
        .child(key_cap(shortcut))
}

#[cfg(test)]
mod tests {
    use super::dot_strength;

    #[test]
    fn the_dots_are_strongest_in_the_middle_and_gone_at_the_edges() {
        let (half_width, half_height) = (400., 300.);

        let middle = dot_strength(0., 0., half_width, half_height);
        let halfway = dot_strength(200., 0., half_width, half_height);
        let side = dot_strength(400., 0., half_width, half_height);
        let corner = dot_strength(400., 300., half_width, half_height);

        assert_eq!(middle, 1.);
        assert!(0. < halfway && halfway < 1.);
        assert_eq!(side, 0.);
        assert_eq!(corner, 0.);
    }
}
