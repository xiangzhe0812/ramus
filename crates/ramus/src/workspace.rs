use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, PathPromptOptions, Render, SharedString,
    Styled, Task, Window, div, ease_out_quint, prelude::FluentBuilder, px,
};

use git_core::FailureKind;

use crate::{
    about_dialog::AboutDialog,
    accounts::AccountsState,
    accounts_view::AccountsView,
    actions::{
        AddRemote, CloneRepository, DiscardSelected, NewBranchHere, OpenRepository, ShowAbout,
        ShowAccounts, ShowChanges, ShowHistory, ShowStashes, ShowUpdate, ShowWorktrees,
        ToggleBranches, TogglePalette, ToggleRepositories, ToggleWorktrees,
    },
    add_remote_dialog::AddRemoteDialog,
    branch_popover::BranchPopover,
    changes_view::{ChangesEvent, ChangesView},
    clone_dialog::CloneDialog,
    component_theme,
    conflicts_view::{ConflictsView, abort_label, operation_summary},
    error_banner,
    github::Endpoints,
    history_view::HistoryView,
    palette::{Command, Target},
    palette_view::{PaletteView, RunEntry},
    pull_requests::{PrLink, PullRequestState},
    repo_state::RepoState,
    repository_popover::RepositoryPopover,
    settings::Appearance,
    stash_view::StashView,
    tab_bar::{Tab, tab_row},
    theme::{MONO_FONT, Theme, UI_FONT},
    title_bar::{BRANCH_PILL_LEFT, POPOVER_TOP, REPO_PILL_LEFT, TitleBar, WORKTREE_PILL_LEFT},
    ui::{Button, icon},
    update_check::UpdateCheck,
    update_dialog::{Installer, UpdateDialog},
    update_install::installed_app,
    welcome::Welcome,
    worktree_popover::WorktreePopover,
    worktrees_view::WorktreesView,
};

/// Puts the theme for `choice` in place, given what macOS is using right now, and redraws.
fn apply_theme(choice: Appearance, window: &mut Window, cx: &mut App) {
    let theme = Theme::resolve(choice, window.appearance());
    component_theme::apply(&theme, cx);
    cx.set_global(theme);
    window.refresh();
}

/// How often the open repository is fetched in the background.
const AUTO_FETCH_EVERY: std::time::Duration = std::time::Duration::from_secs(300);

/// An overlay drawn over the window. Only one can be open at a time, so opening any of
/// them closes whichever was showing.
enum Modal {
    Repositories(Entity<RepositoryPopover>),
    Branches(Entity<BranchPopover>),
    Worktrees(Entity<WorktreePopover>),
    Palette(Entity<PaletteView>),
    Clone(Entity<CloneDialog>),
    Accounts(Entity<AccountsView>),
    AddRemote(Entity<AddRemoteDialog>),
    Update(Entity<UpdateDialog>),
    About(Entity<AboutDialog>),
}

/// How long a dialog or popover takes to appear.
const APPEAR_DURATION: Duration = Duration::from_millis(180);
/// How long a closed dialog or popover takes to fade away.
const DISAPPEAR_DURATION: Duration = Duration::from_millis(120);
/// How far a dialog or popover rises as it appears.
const APPEAR_RISE: f32 = 6.;

/// An overlay that fades in, rather than snapping on.
fn fade_in<E: Styled + IntoElement + 'static>(id: &'static str, overlay: E) -> impl IntoElement {
    overlay.with_animation(
        id,
        Animation::new(APPEAR_DURATION).with_easing(ease_out_quint()),
        |overlay, shown| overlay.opacity(shown),
    )
}

/// A dialog or popover that rises the last few pixels into place as its overlay fades in.
fn rise_in(id: &'static str, content: impl IntoElement) -> impl IntoElement {
    div().child(content).with_animation(
        id,
        Animation::new(APPEAR_DURATION).with_easing(ease_out_quint()),
        |content, shown| content.mt(px(APPEAR_RISE * (1. - shown))),
    )
}

pub struct Workspace {
    repo_state: Entity<RepoState>,
    title_bar: Entity<TitleBar>,
    changes: Entity<ChangesView>,
    history: Entity<HistoryView>,
    conflicts: Entity<ConflictsView>,
    stashes: Entity<StashView>,
    worktrees: Entity<WorktreesView>,
    tab: Tab,
    welcome: Entity<Welcome>,
    /// The one overlay that can be open (branches, palette, Clone, Accounts, Add remote).
    modal: Option<Modal>,
    /// The overlay just closed, still fading out, and when it closed.
    closing: Option<(Modal, Instant)>,
    /// Drops the faded-out overlay once it is gone.
    _closing_cleanup: Option<Task<()>>,
    accounts: Entity<AccountsState>,
    /// The current branch's pull request on GitHub.
    pull_requests: Entity<PullRequestState>,
    /// Whether a newer release is out, for the update dialog.
    update_check: Entity<UpdateCheck>,
    error_details_open: bool,
    /// Files the user asked to discard, waiting for them to confirm.
    pending_discard: Option<Vec<git_core::FileChange>>,
    focus_handle: FocusHandle,
}

impl Workspace {
    pub fn new(
        repo_state: Entity<RepoState>,
        accounts: Entity<AccountsState>,
        update_check: Entity<UpdateCheck>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&repo_state, |_, _, cx| cx.notify()).detach();

        apply_theme(repo_state.read(cx).appearance(), window, cx);
        // macOS switching between light and dark while the app is open.
        cx.observe_window_appearance(window, |this, window, cx| this.apply_theme(window, cx))
            .detach();

        // Edits made outside the app (a terminal commit, an editor save) show up on return.
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.repo_state.update(cx, |state, cx| state.refresh(cx));
            }
        })
        .detach();

        // Look for news on the remote now and then, so "behind" stays honest.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(AUTO_FETCH_EVERY).await;
                let alive = this.update(cx, |this, cx| {
                    this.repo_state.update(cx, |state, cx| state.auto_fetch(cx));
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let changes = cx.new(|cx| ChangesView::new(repo_state.clone(), window, cx));
        let history = cx.new(|cx| HistoryView::new(repo_state.clone(), window, cx));
        let stashes = cx.new(|cx| StashView::new(repo_state.clone(), window, cx));
        let worktrees = cx.new(|cx| WorktreesView::new(repo_state.clone(), window, cx));
        let conflicts = cx.new(|cx| ConflictsView::new(repo_state.clone(), window, cx));
        let pull_requests = cx.new(|cx| {
            PullRequestState::new(
                repo_state.clone(),
                accounts.clone(),
                Endpoints::default(),
                cx,
            )
        });
        let title_bar = cx.new(|cx| {
            TitleBar::new(
                repo_state.clone(),
                update_check.clone(),
                pull_requests.clone(),
                cx,
            )
        });
        cx.subscribe_in(
            &changes,
            window,
            |this, _, event: &ChangesEvent, window, cx| {
                let ChangesEvent::DiscardRequested(files) = event;
                this.pending_discard = Some(files.clone());
                // Keys (Enter, Escape) are handled by the workspace, so it must hold focus.
                window.focus(&this.focus_handle, cx);
                cx.notify();
            },
        )
        .detach();

        Self {
            title_bar,
            changes,
            history,
            conflicts,
            stashes,
            worktrees,
            tab: Tab::Changes,
            welcome: cx.new(|_| Welcome),
            modal: None,
            closing: None,
            _closing_cleanup: None,
            accounts,
            pull_requests,
            update_check,
            error_details_open: false,
            pending_discard: None,
            repo_state,
            focus_handle,
        }
    }

    fn show(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        cx.notify();
    }

    fn confirm_discard(&mut self, cx: &mut Context<Self>) {
        if let Some(files) = self.pending_discard.take() {
            self.repo_state
                .update(cx, |state, cx| state.discard(files, cx));
            cx.notify();
        }
    }

    fn cancel_discard(&mut self, cx: &mut Context<Self>) {
        if self.pending_discard.take().is_some() {
            cx.notify();
        }
    }

    fn discard_selected(&mut self, _: &DiscardSelected, _: &mut Window, cx: &mut Context<Self>) {
        self.changes
            .update(cx, |changes, cx| changes.request_discard(cx));
    }

    /// The confirmation shown before anything is discarded.
    fn discard_dialog(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let files = self.pending_discard.as_ref()?;
        let what = match files.as_slice() {
            [one] => one.path.clone(),
            many => format!("{} files", many.len()),
        };
        Some(fade_in(
            "discard-backdrop",
            div()
                .id("discard-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme.scrim_strong)
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.cancel_discard(cx)),
                )
                .child(
                    div()
                        .w(px(440.))
                        .p(px(20.))
                        .flex()
                        .flex_col()
                        .gap(px(14.))
                        .rounded(px(theme.metrics.radius_lg))
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.surface)
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .text_size(px(theme.metrics.text_lg))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child("Discard changes?"),
                        )
                        .child(div().text_color(theme.text_muted).child(format!(
                            "Your changes to {what} will be removed. Ramus keeps a backup, so you can undo this right afterwards."
                        )))
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.))
                                .child(
                                    Button::new("cancel-discard", "Cancel", theme)
                                        .on_click(cx.listener(|this, _, _, cx| this.cancel_discard(cx))),
                                )
                                .child(
                                    // This dialog is the second step, so the button is
                                    // already in its confirming red.
                                    Button::new("confirm-discard", "Discard", theme)
                                        .danger()
                                        .confirming(true)
                                        .on_click(cx.listener(|this, _, _, cx| this.confirm_discard(cx))),
                                ),
                        ),
                ),
        ))
    }

    /// "Discarded changes to x. Undo", shown until dismissed or replaced.
    fn undo_banner(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let message = self.repo_state.read(cx).last_discard()?.to_owned();
        Some(
            div()
                .mx(px(12.))
                .mb(px(12.))
                .min_h(px(40.))
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(12.))
                .rounded(px(theme.metrics.radius_lg))
                .border_1()
                .border_color(theme.info.text.alpha(0.35))
                .bg(theme.info.background)
                .child(icon("info", 16., theme.info.text))
                .child(div().flex_1().child(message))
                .child(
                    Button::new("undo-discard", "Undo", theme)
                        .primary()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.repo_state
                                .update(cx, |state, cx| state.undo_discard(cx));
                        })),
                )
                .child(
                    Button::new("dismiss-discard", "Dismiss", theme).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.repo_state
                                .update(cx, |state, cx| state.dismiss_discard(cx));
                        },
                    )),
                ),
        )
    }

    /// Closes whatever overlay is open and gives the keyboard back to the workspace
    /// (its shortcuts only work while it holds focus).
    fn close_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(modal) = self.modal.take() {
            // A sign-in nobody can see any more shouldn't keep polling.
            if matches!(modal, Modal::Accounts(_)) {
                self.accounts.update(cx, |accounts, cx| accounts.cancel(cx));
            }
            window.focus(&self.focus_handle, cx);
            if !cx.reduce_motion() {
                self.closing = Some((modal, cx.background_executor().now()));
                self._closing_cleanup = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(DISAPPEAR_DURATION).await;
                    this.update(cx, |this, cx| {
                        this.closing = None;
                        cx.notify();
                    })
                    .ok();
                }));
            }
            cx.notify();
        }
    }

    /// Shows `modal` as the only overlay. The caller closes the previous one *before*
    /// building the new view, because closing hands focus back to the workspace and would
    /// take it from the new view's input.
    fn show_modal(&mut self, modal: Modal, cx: &mut Context<Self>) {
        self.closing = None;
        self._closing_cleanup = None;
        self.modal = Some(modal);
        cx.notify();
    }

    /// Closes the overlay when the view it shows asks to be dismissed.
    fn close_on_dismiss<V: gpui::EventEmitter<gpui::DismissEvent> + 'static>(
        &self,
        view: &Entity<V>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.subscribe_in(
            view,
            window,
            |this, _, _: &gpui::DismissEvent, window, cx| this.close_modal(window, cx),
        )
        .detach();
    }

    fn open_add_remote(&mut self, _: &AddRemote, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.modal, Some(Modal::AddRemote(_)))
            || self.repo_state.read(cx).repo().is_none()
        {
            return;
        }
        self.close_modal(window, cx);
        let dialog = cx.new(|cx| AddRemoteDialog::new(self.repo_state.clone(), window, cx));
        self.close_on_dismiss(&dialog, window, cx);
        self.show_modal(Modal::AddRemote(dialog), cx);
    }

    /// Opens the branch popover already asking for a new branch's name.
    fn new_branch_here(&mut self, _: &NewBranchHere, window: &mut Window, cx: &mut Context<Self>) {
        self.close_modal(window, cx);
        self.toggle_branches(&ToggleBranches, window, cx);
        if let Some(Modal::Branches(popover)) = &self.modal {
            popover.update(cx, |popover, cx| popover.start_creating(window, cx));
        }
    }

    fn open_accounts(&mut self, _: &ShowAccounts, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.modal, Some(Modal::Accounts(_))) {
            return;
        }
        self.close_modal(window, cx);
        let view = cx.new(|cx| AccountsView::new(self.accounts.clone(), window, cx));
        self.close_on_dismiss(&view, window, cx);
        self.show_modal(Modal::Accounts(view), cx);
    }

    /// Installing the newer release, when there is one.
    fn open_update(&mut self, _: &ShowUpdate, window: &mut Window, cx: &mut Context<Self>) {
        let Some(version) = self.update_check.read(cx).available() else {
            return;
        };
        if matches!(self.modal, Some(Modal::Update(_))) {
            return;
        }
        self.close_modal(window, cx);
        let installer = installed_app().map(|app| Installer {
            endpoints: self.update_check.read(cx).endpoints().clone(),
            app,
        });
        let dialog = cx.new(|cx| UpdateDialog::new(version, installer, window, cx));
        self.close_on_dismiss(&dialog, window, cx);
        self.show_modal(Modal::Update(dialog), cx);
    }

    /// Ramus → About Ramus: the running version, and the newer one if there is one.
    fn open_about(&mut self, _: &ShowAbout, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.modal, Some(Modal::About(_))) {
            return;
        }
        self.close_modal(window, cx);
        let newer = self.update_check.read(cx).available();
        let dialog = cx.new(|cx| AboutDialog::new(newer, window, cx));
        self.close_on_dismiss(&dialog, window, cx);
        self.show_modal(Modal::About(dialog), cx);
    }

    fn open_clone(&mut self, _: &CloneRepository, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.modal, Some(Modal::Clone(_))) {
            return;
        }
        self.close_modal(window, cx);
        let token = self.accounts.read(cx).token().cloned();
        let dialog = cx.new(|cx| {
            CloneDialog::new(
                self.repo_state.clone(),
                token,
                Endpoints::default(),
                window,
                cx,
            )
        });
        self.close_on_dismiss(&dialog, window, cx);
        self.show_modal(Modal::Clone(dialog), cx);
    }

    fn toggle_palette(&mut self, _: &TogglePalette, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.modal, Some(Modal::Palette(_))) {
            self.close_modal(window, cx);
            return;
        }
        self.close_modal(window, cx);
        let pull_request = self.pull_requests.read(cx).link();
        let palette =
            cx.new(|cx| PaletteView::new(self.repo_state.clone(), pull_request, window, cx));
        self.close_on_dismiss(&palette, window, cx);
        cx.subscribe_in(&palette, window, |this, _, event: &RunEntry, window, cx| {
            // Close first: the commands below expect the workspace to hold focus.
            this.close_modal(window, cx);
            this.run(event.0.clone(), window, cx);
        })
        .detach();
        self.show_modal(Modal::Palette(palette), cx);
    }

    /// Re-applies the theme for the current choice and macOS appearance.
    fn apply_theme(&self, window: &mut Window, cx: &mut Context<Self>) {
        apply_theme(self.repo_state.read(cx).appearance(), window, cx);
    }

    fn run(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let command = match target {
            Target::SwitchTo(branch) => {
                self.repo_state
                    .update(cx, |state, cx| state.switch_branch(branch, cx));
                return;
            }
            Target::Command(command) => command,
        };
        match command {
            Command::OpenRepository => window.dispatch_action(Box::new(OpenRepository), cx),
            Command::CloneRepository => window.dispatch_action(Box::new(CloneRepository), cx),
            Command::SwitchRepository => window.dispatch_action(Box::new(ToggleRepositories), cx),
            Command::ShowAccounts => window.dispatch_action(Box::new(ShowAccounts), cx),
            Command::SwitchBranch => window.dispatch_action(Box::new(ToggleBranches), cx),
            Command::SwitchWorktree => window.dispatch_action(Box::new(ToggleWorktrees), cx),
            Command::ShowChanges => self.show(Tab::Changes, cx),
            Command::ShowHistory => self.show(Tab::History, cx),
            Command::ShowStashes => self.show(Tab::Stashes, cx),
            Command::ShowWorktrees => self.show(Tab::Worktrees, cx),
            Command::StashChanges => self
                .repo_state
                .update(cx, |state, cx| state.stash_changes(String::new(), cx)),
            Command::DiscardSelected => window.dispatch_action(Box::new(DiscardSelected), cx),
            Command::Sync(kind) => self.repo_state.update(cx, |state, cx| state.sync(kind, cx)),
            Command::StageAll => self.repo_state.update(cx, |state, cx| state.stage_all(cx)),
            Command::UnstageAll => self
                .repo_state
                .update(cx, |state, cx| state.unstage_all(cx)),
            Command::OpenPullRequest => {
                if let Some(PrLink::Create { url } | PrLink::Open { url, .. }) =
                    self.pull_requests.read(cx).link()
                {
                    cx.open_url(&url);
                }
            }
            Command::UndoLastCommit => {
                let head = self
                    .repo_state
                    .read(cx)
                    .status()
                    .and_then(|status| status.branch.oid.clone());
                if let Some(head) = head {
                    self.repo_state
                        .update(cx, |state, cx| state.undo_last_commit(head, cx));
                }
            }
            Command::SetAppearance(appearance) => {
                self.repo_state
                    .update(cx, |state, cx| state.set_appearance(appearance, cx));
                self.apply_theme(window, cx);
            }
        }
    }

    fn toggle_branches(&mut self, _: &ToggleBranches, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.modal, Some(Modal::Branches(_))) {
            self.close_modal(window, cx);
            return;
        }
        if self.repo_state.read(cx).repo().is_none() {
            return;
        }
        self.close_modal(window, cx);
        let popover = cx.new(|cx| BranchPopover::new(self.repo_state.clone(), window, cx));
        self.close_on_dismiss(&popover, window, cx);
        self.show_modal(Modal::Branches(popover), cx);
    }

    /// Unlike branches and worktrees, the list opens with no repository open: it is how
    /// one gets opened.
    fn toggle_repositories(
        &mut self,
        _: &ToggleRepositories,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.modal, Some(Modal::Repositories(_))) {
            self.close_modal(window, cx);
            return;
        }
        self.close_modal(window, cx);
        let popover = cx.new(|cx| RepositoryPopover::new(self.repo_state.clone(), window, cx));
        self.close_on_dismiss(&popover, window, cx);
        self.show_modal(Modal::Repositories(popover), cx);
    }

    fn toggle_worktrees(
        &mut self,
        _: &ToggleWorktrees,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.modal, Some(Modal::Worktrees(_))) {
            self.close_modal(window, cx);
            return;
        }
        if self.repo_state.read(cx).repo().is_none() {
            return;
        }
        self.close_modal(window, cx);
        let popover = cx.new(|cx| WorktreePopover::new(self.repo_state.clone(), window, cx));
        self.close_on_dismiss(&popover, window, cx);
        self.show_modal(Modal::Worktrees(popover), cx);
    }

    /// The layer drawn over everything for the open overlay.
    fn modal_layer(&self, modal: &Modal, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        // Centered dialogs sit on a dimmed scrim. `dismiss_on_outside_click` is off where
        // losing a half-typed address to a stray click would be worse than a closed dialog.
        let scrim =
            |id: &'static str, top: f32, dismiss_on_outside_click: bool, child: AnyElement| {
                let overlay = div()
                    .id(id)
                    .absolute()
                    .inset_0()
                    .flex()
                    .justify_center()
                    // A dialog takes its own height, rather than stretching to the bottom.
                    .items_start()
                    .pt(px(top))
                    .bg(theme.scrim)
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            if dismiss_on_outside_click {
                                this.close_modal(window, cx);
                            }
                            // The press is the overlay's either way: it must not reach a
                            // pill or the title bar's window drag underneath.
                            cx.stop_propagation();
                        }),
                    )
                    .child(rise_in("dialog-rise", child));
                fade_in(id, overlay).into_any_element()
            };
        // A popover hangs under its title-bar button on a clear layer: a click anywhere
        // else closes it.
        let under_pill = |left: f32, popover: gpui::AnyView| {
            let overlay = div()
                .id("popover-backdrop")
                .absolute()
                .inset_0()
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.close_modal(window, cx);
                        // Clicking the pill that opened the list closes it; the press
                        // must not also reach that pill and open it again.
                        cx.stop_propagation();
                    }),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(POPOVER_TOP))
                        .left(px(left))
                        .child(rise_in("popover-rise", popover)),
                );
            fade_in("popover-backdrop", overlay).into_any_element()
        };
        match modal {
            Modal::Repositories(popover) => under_pill(REPO_PILL_LEFT, popover.clone().into()),
            Modal::Branches(popover) => under_pill(BRANCH_PILL_LEFT, popover.clone().into()),
            Modal::Worktrees(popover) => under_pill(WORKTREE_PILL_LEFT, popover.clone().into()),
            Modal::Palette(palette) => scrim(
                "palette-backdrop",
                80.,
                true,
                palette.clone().into_any_element(),
            ),
            Modal::Accounts(view) => scrim(
                "accounts-backdrop",
                120.,
                true,
                view.clone().into_any_element(),
            ),
            Modal::Clone(dialog) => scrim(
                "clone-backdrop",
                120.,
                false,
                dialog.clone().into_any_element(),
            ),
            Modal::AddRemote(dialog) => scrim(
                "add-remote-backdrop",
                120.,
                false,
                dialog.clone().into_any_element(),
            ),
            Modal::Update(dialog) => scrim(
                "update-backdrop",
                120.,
                true,
                dialog.clone().into_any_element(),
            ),
            Modal::About(dialog) => scrim(
                "about-backdrop",
                120.,
                true,
                dialog.clone().into_any_element(),
            ),
        }
    }

    fn open_repository(&mut self, _: &OpenRepository, _: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open".into()),
        });
        let repo_state = self.repo_state.clone();
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            if let Some(path) = paths.into_iter().next() {
                repo_state.update(cx, |state, cx| state.open(path, cx));
            }
        })
        .detach();
    }

    fn error_banner(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let state = self.repo_state.read(cx);
        let message = state.error()?.clone();
        let present = error_banner::present(&message);
        let idle = state.operation().is_none();
        let offer_fix = present.kind == FailureKind::Rejected && state.is_trusted() && idle;
        let offer_retry = present.kind != FailureKind::Rejected && state.can_retry();
        let open = self.error_details_open && present.has_details;

        let outline = |id: &'static str, label: &'static str| {
            Button::new(id, label, theme).tinted(theme.error_border, theme.error_border)
        };

        Some(
            div()
                .mx(px(12.))
                .mb(px(12.))
                .flex()
                .flex_col()
                .rounded(px(theme.metrics.radius_lg))
                .border_1()
                .border_color(theme.error_border)
                .bg(theme.error_background)
                .text_color(theme.error_text)
                .child(
                    div()
                        .min_h(px(40.))
                        .px(px(12.))
                        .py(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(icon("circle-x", 16., theme.error_text))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .child(SharedString::from(present.title.clone())),
                                )
                                .children(present.hint.clone().map(|hint| {
                                    div()
                                        .text_size(px(theme.metrics.text_sm))
                                        .child(SharedString::from(hint))
                                })),
                        )
                        .when(offer_fix, |row| {
                            row.child(
                                Button::new("pull-then-push", "Pull, then push", theme)
                                    .primary()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.repo_state
                                            .update(cx, |state, cx| state.pull_then_push(cx));
                                    })),
                            )
                        })
                        .when(offer_retry, |row| {
                            row.child(outline("retry-sync", "Retry").on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.repo_state.update(cx, |state, cx| state.retry_sync(cx));
                                },
                            )))
                        })
                        .when(present.has_details, |row| {
                            row.child(
                                outline(
                                    "error-details",
                                    if open { "Details ▾" } else { "Details ▸" },
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.error_details_open = !this.error_details_open;
                                        cx.notify();
                                    },
                                )),
                            )
                        })
                        .child(outline("dismiss-error", "Dismiss").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.error_details_open = false;
                                this.repo_state
                                    .update(cx, |state, cx| state.dismiss_error(cx));
                            },
                        ))),
                )
                .when(open, |banner| {
                    banner.child(
                        div()
                            .px(px(12.))
                            .py(px(10.))
                            .border_t_1()
                            .border_color(theme.error_border)
                            .font_family(MONO_FONT)
                            .text_size(px(theme.metrics.text_sm))
                            .child(message),
                    )
                }),
        )
    }

    /// Shown on every tab while a merge, cherry-pick or revert waits on its conflicts.
    fn operation_banner(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let state = self.repo_state.read(cx);
        let progress = state.in_progress()?.clone();
        let branch = state
            .status()
            .map(|status| match &status.branch.head {
                git_core::Head::Branch(name) => name.clone(),
                git_core::Head::Detached(sha) => format!("detached {sha}"),
            })
            .unwrap_or_default();
        let open = state.conflicted_paths().len();
        let text = operation_summary(progress.kind, progress.merging.as_deref(), &branch, open);
        Some(
            div()
                .mx(px(12.))
                .mb(px(12.))
                .h(px(40.))
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(12.))
                .rounded(px(theme.metrics.radius_lg))
                .border_1()
                .border_color(theme.modified.text)
                .bg(theme.modified.background)
                .text_color(theme.modified.text)
                .child(icon("triangle-alert", 16., theme.modified.text))
                .child(div().flex_1().min_w_0().truncate().child(text))
                .child(
                    Button::new("abort-operation", abort_label(progress.kind), theme)
                        .tinted(theme.modified.text, theme.modified.background)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.repo_state
                                .update(cx, |state, cx| state.abort_operation(cx));
                        })),
                ),
        )
    }

    /// Shown while the open repository isn't trusted yet.
    fn restricted_banner(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let state = self.repo_state.read(cx);
        if state.repo().is_none() || state.is_trusted() {
            return None;
        }
        Some(
            div()
                .mx(px(12.))
                .mb(px(12.))
                .min_h(px(40.))
                .px(px(12.))
                .py(px(8.))
                .flex()
                .items_center()
                .gap(px(12.))
                .rounded(px(theme.metrics.radius_lg))
                .border_1()
                .border_color(theme.modified.text)
                .bg(theme.modified.background)
                .text_color(theme.modified.text)
                .child(icon("triangle-alert", 16., theme.modified.text))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child("Restricted mode"),
                        )
                        .child(div().text_size(px(theme.metrics.text_sm)).child(
                            "You can view changes and stage files. Committing and syncing are off, \
                             because this repository's own settings can run programs (hooks, credential \
                             helpers). Trust it only if you trust where it came from.",
                        )),
                )
                .child(
                    Button::new("trust-repository", "Trust repository", theme)
                        .primary()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.repo_state.update(cx, |state, cx| state.trust(cx));
                        })),
                ),
        )
    }

    fn status_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.repo_state.read(cx);
        let summary = state.status().map(|status| {
            let branch = &status.branch;
            let sync = match &branch.upstream {
                Some(upstream) => format!(
                    "{} ahead · {} behind {upstream}",
                    branch.ahead, branch.behind
                ),
                None => "No upstream branch".to_owned(),
            };
            let changes = match status.files.len() {
                0 => "Working tree clean".to_owned(),
                1 => "1 uncommitted change".to_owned(),
                n => format!("{n} uncommitted changes"),
            };
            (sync, changes)
        });
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let path = state
            .repo()
            .map(|repo| crate::ui::abbreviate_home(repo.root(), home.as_deref()));

        div()
            .h(px(24.))
            .flex_none()
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(16.))
            .text_size(px(theme.metrics.text_sm))
            .text_color(theme.text_muted)
            .when_some(summary, |bar, (sync, changes)| {
                bar.child(sync).child(changes)
            })
            .when(path.is_none(), |bar| bar.child("No repository open"))
            .child(div().flex_1())
            .when_some(path, |bar, path| {
                bar.child(div().font_family(MONO_FONT).child(path))
            })
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let has_repo = self.repo_state.read(cx).repo().is_some();

        let resolving = {
            let state = self.repo_state.read(cx);
            state.in_progress().is_some() || !state.conflicted_paths().is_empty()
        };
        let body = if has_repo {
            match self.tab {
                // While a merge waits on conflicts, the Changes tab is where they are resolved.
                Tab::Changes if resolving => self.conflicts.clone().into_any_element(),
                Tab::Changes => self.changes.clone().into_any_element(),
                Tab::History => self.history.clone().into_any_element(),
                Tab::Stashes => self.stashes.clone().into_any_element(),
                Tab::Worktrees => self.worktrees.clone().into_any_element(),
            }
        } else {
            div()
                .flex_1()
                .min_h_0()
                .px(px(12.))
                .pb(px(12.))
                .child(
                    div()
                        .size_full()
                        .rounded(px(theme.metrics.radius_lg))
                        .border_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .child(self.welcome.clone()),
                )
                .into_any_element()
        };

        let modal = match (&self.modal, &self.closing) {
            (Some(modal), _) => Some(self.modal_layer(modal, &theme, cx)),
            (None, Some((modal, closed_at))) => {
                let faded = (cx.background_executor().now() - *closed_at).as_secs_f32()
                    / DISAPPEAR_DURATION.as_secs_f32();
                (faded < 1.).then(|| {
                    window.request_animation_frame();
                    div()
                        .absolute()
                        .inset_0()
                        .opacity(1. - faded)
                        .child(self.modal_layer(modal, &theme, cx))
                        // A closed overlay takes no clicks while it fades.
                        .child(div().absolute().inset_0().occlude())
                        .into_any_element()
                })
            }
            (None, None) => None,
        };

        div()
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::open_repository))
            .on_action(cx.listener(Self::toggle_branches))
            .on_action(cx.listener(Self::toggle_worktrees))
            .on_action(cx.listener(Self::toggle_repositories))
            .on_action(cx.listener(Self::toggle_palette))
            .on_action(cx.listener(Self::open_clone))
            .on_action(cx.listener(Self::open_accounts))
            .on_action(cx.listener(Self::open_update))
            .on_action(cx.listener(Self::open_about))
            .on_action(cx.listener(Self::open_add_remote))
            .on_action(cx.listener(Self::new_branch_here))
            .on_action(cx.listener(Self::discard_selected))
            .on_action(cx.listener(|this, _: &ShowChanges, _, cx| this.show(Tab::Changes, cx)))
            .on_action(cx.listener(|this, _: &ShowHistory, _, cx| this.show(Tab::History, cx)))
            .on_action(cx.listener(|this, _: &ShowStashes, _, cx| this.show(Tab::Stashes, cx)))
            .on_action(cx.listener(|this, _: &ShowWorktrees, _, cx| this.show(Tab::Worktrees, cx)))
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                if this.pending_discard.is_some() {
                    match event.keystroke.key.as_str() {
                        "escape" => this.cancel_discard(cx),
                        "enter" => this.confirm_discard(cx),
                        _ => {}
                    }
                }
            }))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.text)
            .text_size(px(theme.metrics.text_base))
            .font_family(UI_FONT)
            .child(self.title_bar.clone())
            .children(self.restricted_banner(&theme, cx))
            .children(self.operation_banner(&theme, cx))
            .children(self.error_banner(&theme, cx))
            .children(self.undo_banner(&theme, cx))
            .when(self.repo_state.read(cx).repo().is_some(), |workspace| {
                workspace.child(tab_row(self.tab, &theme))
            })
            .child(body)
            .child(self.status_bar(&theme, cx))
            .children(modal)
            .children(self.discard_dialog(&theme, cx))
    }
}

#[cfg(test)]
impl Workspace {
    /// Which overlay is showing, by name.
    fn modal_name(&self) -> &'static str {
        match self.modal {
            None => "none",
            Some(Modal::Repositories(_)) => "repositories",
            Some(Modal::Branches(_)) => "branches",
            Some(Modal::Worktrees(_)) => "worktrees",
            Some(Modal::Palette(_)) => "palette",
            Some(Modal::Clone(_)) => "clone",
            Some(Modal::Accounts(_)) => "accounts",
            Some(Modal::AddRemote(_)) => "add-remote",
            Some(Modal::Update(_)) => "update",
            Some(Modal::About(_)) => "about",
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpui::{Action, TestAppContext, VisualTestContext};

    use super::*;
    use crate::{secrets::MemoryStore, settings::Appearance, testutil, update_check::Version};

    /// A workspace over a real repository, with an in-memory account store, so nothing
    /// here can reach the user's keychain.
    fn open<'a>(
        cx: &'a mut TestAppContext,
        dir: &std::path::Path,
    ) -> (Entity<Workspace>, &'a mut VisualTestContext) {
        testutil::git(dir, &["init", "-q", "-b", "main"]);
        testutil::git(dir, &["commit", "-q", "--allow-empty", "-m", "base"]);
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_global(Theme::dark());
        });
        let repo_state = cx.new(|_| RepoState::default());
        repo_state.update(cx, |state, cx| state.open(dir.to_owned(), cx));
        cx.run_until_parked();
        let accounts = cx.new(|_| {
            AccountsState::new(
                Arc::new(MemoryStore::default()),
                Endpoints::default(),
                String::new(),
            )
        });
        // Never started, so tests don't reach GitHub.
        let update_check = cx.new(|_| UpdateCheck::new(Endpoints::default()));
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(repo_state, accounts, update_check, window, cx)
        });
        cx.run_until_parked();
        (workspace, cx)
    }

    #[gpui::test]
    async fn the_theme_follows_macos_until_a_choice_is_picked(cx: &mut TestAppContext) {
        let dir = tempfile::TempDir::new().unwrap();
        let (workspace, cx) = open(cx, dir.path());
        // The test window reports macOS's light appearance.
        assert!(!cx.update(|_, cx| cx.global::<Theme>().is_dark()));

        workspace.update_in(cx, |workspace, window, cx| {
            workspace.run(
                Target::Command(Command::SetAppearance(Appearance::Dark)),
                window,
                cx,
            );
            // What a macOS appearance change runs: it must not undo the choice.
            workspace.apply_theme(window, cx);
        });

        assert!(cx.update(|_, cx| cx.global::<Theme>().is_dark()));
        let choice = workspace.update(cx, |workspace, cx| {
            workspace.repo_state.read(cx).appearance()
        });
        assert_eq!(choice, Appearance::Dark);
    }

    fn show(cx: &mut VisualTestContext, action: impl Action) {
        cx.dispatch_action(action);
        cx.run_until_parked();
    }

    fn name(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> &'static str {
        workspace.read_with(cx, |w, _| w.modal_name())
    }

    #[gpui::test]
    fn each_overlay_replaces_whichever_was_open(cx: &mut TestAppContext) {
        let dir = tempfile::TempDir::new().unwrap();
        let (workspace, cx) = open(cx, dir.path());
        assert_eq!(name(&workspace, cx), "none");

        // Every overlay opened over every other one: only the newest may remain.
        type Opener = fn(&mut VisualTestContext);
        workspace.update(cx, |w, cx| {
            w.update_check.update(cx, |check, _| {
                check.set_available(Version::parse_tag("v99.0.0"))
            })
        });
        let openers: [(&str, Opener); 9] = [
            ("clone", |cx| show(cx, CloneRepository)),
            ("repositories", |cx| show(cx, ToggleRepositories)),
            ("branches", |cx| show(cx, ToggleBranches)),
            ("worktrees", |cx| show(cx, ToggleWorktrees)),
            ("accounts", |cx| show(cx, ShowAccounts)),
            ("palette", |cx| show(cx, TogglePalette)),
            ("add-remote", |cx| show(cx, AddRemote)),
            ("update", |cx| show(cx, ShowUpdate)),
            ("about", |cx| show(cx, ShowAbout)),
        ];
        for (first, open_first) in &openers {
            for (second, open_second) in &openers {
                if first == second {
                    continue;
                }
                open_first(cx);
                assert_eq!(name(&workspace, cx), *first, "opening {first}");
                open_second(cx);
                assert_eq!(
                    name(&workspace, cx),
                    *second,
                    "{second} opened over {first} should replace it"
                );
                // Back to nothing for the next pair.
                cx.simulate_keystrokes("escape");
                cx.run_until_parked();
                assert_eq!(name(&workspace, cx), "none", "escape closes {second}");
            }
        }
    }

    #[gpui::test]
    fn clicking_a_tab_under_the_title_bar_shows_that_view(cx: &mut TestAppContext) {
        let dir = tempfile::TempDir::new().unwrap();
        let (workspace, cx) = open(cx, dir.path());
        let history = cx
            .debug_bounds("tab-History")
            .expect("the History tab is drawn");

        cx.simulate_click(history.center(), gpui::Modifiers::none());
        cx.run_until_parked();

        assert_eq!(workspace.read_with(cx, |w, _| w.tab), Tab::History);
    }

    #[gpui::test]
    fn a_dialog_rises_into_the_place_it_settles_in(cx: &mut TestAppContext) {
        let dir = tempfile::TempDir::new().unwrap();
        let (_workspace, cx) = open(cx, dir.path());
        cx.update(|_, cx| cx.set_reduce_motion(true));
        show(cx, ShowAbout);
        let settled = cx.debug_bounds("about-version").expect("About is open");
        show(cx, ShowAbout);
        cx.update(|_, cx| cx.set_reduce_motion(false));

        show(cx, ShowAbout);
        let appearing = cx.debug_bounds("about-version").expect("About is open");
        cx.executor().advance_clock(APPEAR_DURATION * 2);
        cx.update(|window, _| window.refresh());

        assert!(appearing.top() > settled.top(), "it starts a little lower");
        let landed = cx.debug_bounds("about-version").expect("About is open");
        assert_eq!(landed.top(), settled.top());
    }

    #[gpui::test]
    fn a_closed_dialog_fades_out_before_it_is_gone(cx: &mut TestAppContext) {
        let dir = tempfile::TempDir::new().unwrap();
        let (workspace, cx) = open(cx, dir.path());
        show(cx, ShowAbout);

        cx.simulate_keystrokes("escape");
        cx.run_until_parked();

        assert_eq!(name(&workspace, cx), "none", "closed at once");
        assert!(
            cx.debug_bounds("about-version").is_some(),
            "still drawn while it fades"
        );
        cx.executor().advance_clock(DISAPPEAR_DURATION * 2);
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        assert!(
            cx.debug_bounds("about-version").is_none(),
            "gone once faded"
        );
    }

    #[gpui::test]
    fn the_tab_underline_moves_under_the_tab_clicked(cx: &mut TestAppContext) {
        let dir = tempfile::TempDir::new().unwrap();
        let (_workspace, cx) = open(cx, dir.path());
        // With Reduce motion on, the line lands at once rather than sliding there.
        cx.update(|_, cx| cx.set_reduce_motion(true));
        let history = cx
            .debug_bounds("tab-History")
            .expect("the History tab is drawn");

        cx.simulate_click(history.center(), gpui::Modifiers::none());
        cx.run_until_parked();

        let line = cx
            .debug_bounds("tab-indicator")
            .expect("the underline is drawn");
        assert_eq!(line.left(), history.left());
        assert_eq!(line.size.width, history.size.width);
    }

    #[gpui::test]
    fn there_is_no_update_dialog_without_a_newer_release(cx: &mut TestAppContext) {
        let dir = tempfile::TempDir::new().unwrap();
        let (workspace, cx) = open(cx, dir.path());

        show(cx, ShowUpdate);

        assert_eq!(name(&workspace, cx), "none");
    }

    #[gpui::test]
    fn the_shortcut_for_an_open_overlay_closes_it(cx: &mut TestAppContext) {
        let dir = tempfile::TempDir::new().unwrap();
        let (workspace, cx) = open(cx, dir.path());
        show(cx, TogglePalette);
        assert_eq!(name(&workspace, cx), "palette");
        show(cx, TogglePalette);
        assert_eq!(name(&workspace, cx), "none");
        show(cx, ToggleBranches);
        show(cx, ToggleBranches);
        assert_eq!(name(&workspace, cx), "none");
    }

    #[gpui::test]
    fn the_worktree_action_opens_the_list_and_closes_it_again(cx: &mut TestAppContext) {
        let dir = tempfile::TempDir::new().unwrap();
        let (workspace, cx) = open(cx, dir.path());

        show(cx, ToggleWorktrees);
        let opened = name(&workspace, cx);
        show(cx, ToggleWorktrees);
        let closed = name(&workspace, cx);

        assert_eq!((opened, closed), ("worktrees", "none"));
    }

    #[gpui::test]
    fn clicking_the_repository_pill_again_closes_the_list(cx: &mut TestAppContext) {
        let dir = tempfile::TempDir::new().unwrap();
        let (workspace, cx) = open(cx, dir.path());
        let pill = gpui::point(
            px(crate::title_bar::REPO_PILL_LEFT + 20.),
            px(crate::theme::TITLE_BAR_HEIGHT / 2.),
        );

        cx.simulate_click(pill, gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(name(&workspace, cx), "repositories");

        // The press lands on the backdrop, which closes the list; it must not reach the
        // pill underneath and open it again.
        cx.simulate_click(pill, gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(name(&workspace, cx), "none");
    }

    #[gpui::test]
    fn the_repository_list_opens_without_a_repository(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_global(Theme::dark());
        });
        let repo_state = cx.new(|_| RepoState::default());
        let accounts = cx.new(|_| {
            AccountsState::new(
                Arc::new(MemoryStore::default()),
                Endpoints::default(),
                String::new(),
            )
        });
        // Never started, so tests don't reach GitHub.
        let update_check = cx.new(|_| UpdateCheck::new(Endpoints::default()));
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(repo_state, accounts, update_check, window, cx)
        });
        cx.run_until_parked();

        show(cx, ToggleRepositories);
        assert_eq!(name(&workspace, cx), "repositories");
        show(cx, ToggleRepositories);
        assert_eq!(name(&workspace, cx), "none");
    }

    #[gpui::test]
    fn new_branch_here_replaces_the_palette_with_the_branch_popover(cx: &mut TestAppContext) {
        let dir = tempfile::TempDir::new().unwrap();
        let (workspace, cx) = open(cx, dir.path());
        show(cx, TogglePalette);
        show(cx, NewBranchHere);
        assert_eq!(name(&workspace, cx), "branches");
    }
}
