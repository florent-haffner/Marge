//! Browsers card of the overview: per browser, what can be cleared (cache,
//! history, cookies and site data, restored tabs), ticked by the user, then
//! cleared after a confirmation. Only the cache is ticked by default.

use crate::i18n::{tr, trf};
use std::collections::HashSet;

use egui::{Align, Align2, CornerRadius, Layout, Rect, Sense, Stroke, StrokeKind, Ui, vec2};

use crate::cleanup::{Group, Target};
use crate::privacy::{Item, Kind};
use crate::tabs::Browser;
use crate::ui::app::ReliefApp;
use crate::ui::fonts::{Weight, font, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::palette;
use crate::ui::widgets::{
    self, Choice, Confirm, badge_heading, caption, card, primary_button, secondary_button,
};
use crate::util;

/// What the user ticked: caches are on unless unticked, the rest off
/// unless ticked.
#[derive(Debug, Default, Clone)]
pub struct BrowserPicks {
    pub cache_off: HashSet<String>,
    pub data_on: HashSet<(Browser, Kind)>,
}

/// Browser data waiting for the user's go.
pub struct PrivacyPlan {
    pub items: Vec<Item>,
    pub caches: Vec<Target>,
    /// Open browser that Relief will close first, announced in the dialog.
    pub quit: Option<Browser>,
}

impl PrivacyPlan {
    fn size(&self) -> u64 {
        self.items.iter().map(|i| i.size).sum::<u64>()
            + self.caches.iter().map(|t| t.size).sum::<u64>()
    }
}

/// One line of the card: a browser, its cache target and its other data.
pub(crate) struct Row<'a> {
    pub label: String,
    pub icon: &'static str,
    pub browser: Option<Browser>,
    pub cache: Option<&'a Target>,
    pub data: Vec<&'a Item>,
}

/// Does this cache target belong to `b`? Labels are shared, and on Linux one
/// target covers "Google Chrome / Chromium".
fn cache_of(t: &Target, b: Browser) -> bool {
    t.group == Group::Browser && t.label.starts_with(b.label())
}

/// Rows in a stable order: browsers known to Relief first, then caches of
/// browsers it does not otherwise handle.
pub(crate) fn rows<'a>(targets: &'a [Target], items: &'a [Item]) -> Vec<Row<'a>> {
    let mut out: Vec<Row<'a>> = Vec::new();
    for b in Browser::ALL {
        let cache = targets.iter().find(|t| cache_of(t, b));
        let data: Vec<&Item> = items.iter().filter(|i| i.browser == b).collect();
        if cache.is_none() && data.is_empty() {
            continue;
        }
        out.push(Row {
            label: b.label().to_owned(),
            icon: icons::cleanup(b.icon_id()),
            browser: Some(b),
            cache,
            data,
        });
    }
    for t in targets.iter().filter(|t| t.group == Group::Browser) {
        if !out
            .iter()
            .any(|r| r.cache.is_some_and(|c| std::ptr::eq(c, t)))
        {
            out.push(Row {
                label: t.label.clone(),
                icon: icons::cleanup(t.id),
                browser: None,
                cache: Some(t),
                data: Vec::new(),
            });
        }
    }
    out
}

/// What the picks select, as a plan.
pub(crate) fn plan(rows: &[Row<'_>], picks: &BrowserPicks) -> PrivacyPlan {
    let mut plan = PrivacyPlan {
        items: Vec::new(),
        caches: Vec::new(),
        quit: None,
    };
    for r in rows {
        if let Some(c) = r.cache
            && !c.blocked
            && c.size > 0
            && !picks.cache_off.contains(&c.label)
        {
            plan.caches.push(c.clone());
        }
        for i in &r.data {
            if picks.data_on.contains(&(i.browser, i.kind)) {
                plan.items.push((*i).clone());
            }
        }
    }
    plan
}

/// Browsers of the plan that are open.
fn selected_open(plan: &PrivacyPlan, running: &[Browser]) -> Vec<Browser> {
    running
        .iter()
        .copied()
        .filter(|b| {
            plan.items.iter().any(|i| i.browser == *b)
                || plan.caches.iter().any(|c| cache_of(c, *b))
        })
        .collect()
}

/// A tickable pill: label and size. Returns `true` when clicked.
fn toggle_pill(ui: &mut Ui, label: &str, size: u64, on: bool, risky: bool) -> bool {
    let p = palette(ui.ctx());
    // Firefox's history frees nothing: its database also holds the bookmarks.
    let caption = match size {
        0 => label.to_owned(),
        _ => format!("{label} · {}", util::size(size)),
    };
    let galley = ui
        .painter()
        .layout_no_wrap(caption.clone(), font(12.0, Weight::Medium), p.text);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + vec2(36.0, 12.0), Sense::click());
    let t = ui.ctx().animate_bool_responsive(resp.id, on);
    let tint = if risky { p.warn } else { p.accent };
    let fill = p.glass.lerp_to_gamma(tint.gamma_multiply(0.16), t);
    let stroke = p.border.lerp_to_gamma(tint.gamma_multiply(0.7), t);
    ui.painter().rect(
        rect,
        CornerRadius::same(255),
        fill,
        Stroke::new(1.0, stroke),
        StrokeKind::Inside,
    );
    let check = Rect::from_center_size(rect.left_center() + vec2(14.0, 0.0), vec2(12.0, 12.0));
    ui.painter().text(
        check.center(),
        Align2::CENTER_CENTER,
        if on { ph::CHECK_CIRCLE } else { ph::CIRCLE },
        font(13.0, Weight::Regular),
        if on { tint } else { p.faint },
    );
    let color = if on { p.text } else { p.muted };
    ui.painter().text(
        rect.left_center() + vec2(26.0, 0.0),
        Align2::LEFT_CENTER,
        caption,
        font(12.0, Weight::Medium),
        color,
    );
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, label));
    resp.clicked()
}

impl ReliefApp {
    pub(crate) fn browsers_card(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        let targets = self.cleanup.clone().unwrap_or_default();
        let items = self.privacy.clone().unwrap_or_default();
        let rows = rows(&targets, &items);
        let running = self.browsers.clone();
        let blocked = self.privacy_blocked.clone();
        let mut picks = self.browser_picks.clone();
        let mut close_tabs = None;
        let mut go = false;
        card(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                badge_heading(
                    ui,
                    ph::GLOBE,
                    p.accent,
                    40.0,
                    text(tr("Navigateurs"), 17.0, Weight::Semibold),
                    tr("Cache, historique, cookies et onglets restaurés. Les mots de passe, favoris et extensions ne sont jamais touchés."),
                );
            });
            ui.add_space(12.0);
            if self.privacy.is_none() || self.cleanup.is_none() {
                widgets::indeterminate_bar(ui, ui.available_width().min(320.0));
                return;
            }
            if rows.is_empty() {
                caption(ui, tr("Aucun navigateur trouvé."));
                return;
            }
            for (n, r) in rows.iter().enumerate() {
                if n > 0 {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                }
                let open = r.browser.is_some_and(|b| running.contains(&b));
                ui.horizontal(|ui| {
                    ui.label(text(r.icon, 18.0, Weight::Regular).color(p.accent));
                    let name_w = 150.0;
                    ui.allocate_ui_with_layout(
                        vec2(name_w, 24.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_min_width(name_w);
                            ui.add(egui::Label::new(text(&r.label, 13.5, Weight::Semibold)).truncate());
                        },
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.set_max_width(ui.available_width() - 190.0);
                        let mut shown = false;
                        if let Some(c) = r.cache
                            && !c.blocked
                            && c.size > 0
                        {
                            shown = true;
                            let on = !picks.cache_off.contains(&c.label);
                            if toggle_pill(ui, tr("Cache"), c.size, on, false) {
                                if on {
                                    picks.cache_off.insert(c.label.clone());
                                } else {
                                    picks.cache_off.remove(&c.label);
                                }
                            }
                        }
                        for kind in Kind::ALL {
                            let Some(item) = r.data.iter().find(|i| i.kind == kind) else {
                                continue;
                            };
                            let key = (item.browser, kind);
                            let on = picks.data_on.contains(&key);
                            shown = true;
                            let risky = kind == Kind::Cookies;
                            let clicked = toggle_pill(ui, kind.label(), item.size, on, risky);
                            if clicked {
                                if on {
                                    picks.data_on.remove(&key);
                                } else {
                                    picks.data_on.insert(key);
                                }
                            }
                        }
                        let locked = r.browser.is_some_and(|b| blocked.contains(&b))
                            || r.cache.is_some_and(|c| c.blocked);
                        if r.browser == Some(Browser::Safari) {
                            caption(ui, tr("Protégé par macOS : effacez l'historique depuis Safari."));
                        } else if locked {
                            caption(ui, tr("Historique et cookies : accès refusé par le système."));
                            if cfg!(target_os = "macos") && ui.link(text(tr("Autoriser…"), 12.0, Weight::Medium)).clicked() {
                                crate::fs::open(std::path::Path::new(super::cleanup::FULL_DISK_ACCESS));
                            }
                        } else if !shown {
                            caption(ui, tr("Rien à nettoyer."));
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(b) = r.browser.filter(|_| open) {
                            if self.tabs_busy == Some(b) {
                                ui.spinner();
                            } else if secondary_button(ui, ph::BROWSERS, tr("Ranger les onglets…"))
                                .on_hover_text(tr("Enregistre la liste des onglets, puis ferme les fenêtres."))
                                .clicked()
                            {
                                close_tabs = Some(b);
                            }
                            widgets::chip(ui, tr("ouvert"), p.warn);
                        }
                    });
                });
            }
            ui.add_space(14.0);
            let mut plan = plan(&rows, &picks);
            let mut open = selected_open(&plan, &running);
            // Firefox is closed by Relief, the others by the user.
            plan.quit = open.contains(&Browser::Firefox).then_some(Browser::Firefox);
            open.retain(|b| *b != Browser::Firefox);
            let selected_open: Vec<&str> = open.iter().map(|b| b.label()).collect();
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if picks.data_on.iter().any(|(_, k)| *k == Kind::Cookies) {
                        ui.label(
                            text(
                                format!("{}  {}", ph::WARNING, Kind::Cookies.consequence()),
                                12.5,
                                Weight::Medium,
                            )
                            .color(p.warn),
                        );
                    }
                    if !selected_open.is_empty() {
                        caption(
                            ui,
                            trf("Fermez d'abord : {}.", &[&selected_open.join(", ")]),
                        );
                    }
                    if let Some(b) = plan.quit {
                        caption(ui, trf("{} sera fermé avant le nettoyage.", &[&b.label()]));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let size = plan.size();
                    let can = !self.privacy_busy
                        && (!plan.items.is_empty() || !plan.caches.is_empty())
                        && selected_open.is_empty();
                    let label = trf("{}  Nettoyer · {}", &[&ph::BROOM, &util::size(size)]);
                    let button = ui.add_enabled_ui(can, |ui| primary_button(ui, &label));
                    if button.inner.clicked() {
                        go = true;
                    }
                    if icon_button_refresh(ui) {
                        self.refresh_browsers();
                        self.refresh_privacy();
                    }
                });
            });
            if go {
                self.pending_privacy = Some(plan);
            }
        });
        self.browser_picks = picks;
        if let Some(b) = close_tabs {
            self.ask_close_tabs(b);
        }
    }

    /// Confirmation before clearing browser data: each item, what it costs.
    pub(crate) fn privacy_modal(&mut self, ctx: &egui::Context) {
        let Some(plan) = &self.pending_privacy else {
            return;
        };
        let p = palette(ctx);
        let spec = Confirm {
            id: "privacy-modal",
            width: 520.0,
            glyph: ph::GLOBE,
            color: p.accent,
            title: trf(
                "Nettoyer les navigateurs · {} ?",
                &[&util::size(plan.size())],
            ),
            subtitle: tr("Suppression définitive. Les navigateurs doivent rester fermés.").into(),
            action: tr("Nettoyer"),
            enabled: true,
        };
        let choice = widgets::confirm(ctx, &spec, |ui| {
            if let Some(b) = plan.quit {
                ui.label(
                    text(
                        trf("{}  {} va être fermé : terminez vos saisies et téléchargements, les fenêtres privées seront perdues.", &[&ph::WARNING, &b.label()]),
                        12.5,
                        Weight::Medium,
                    )
                    .color(p.warn),
                );
                ui.add_space(4.0);
            }
            for c in &plan.caches {
                ui.horizontal(|ui| {
                    ui.label(text(icons::cleanup(c.id), 15.0, Weight::Regular).color(p.accent));
                    ui.label(text(trf("{} — cache", &[&c.label]), 13.0, Weight::Medium));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(text(util::size(c.size), 13.0, Weight::Semibold));
                    });
                });
            }
            for i in &plan.items {
                ui.horizontal(|ui| {
                    let color = if i.kind == Kind::Cookies {
                        p.warn
                    } else {
                        p.accent
                    };
                    ui.label(
                        text(icons::cleanup(i.browser.icon_id()), 15.0, Weight::Regular)
                            .color(color),
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(text(
                            format!("{} — {}", i.browser.label(), i.kind.label().to_lowercase()),
                            13.0,
                            Weight::Medium,
                        ));
                        caption(ui, i.kind.consequence());
                        if crate::privacy::edited(i.browser, i.kind) {
                            caption(ui, trf("Les icônes de ces sites partent aussi, vos favoris restent. Une copie de l'historique et des favoris est gardée {} jours dans le dossier de Relief, puis supprimée.", &[&crate::firefox::KEEP_DAYS]));
                        }
                    });
                    if i.size > 0 {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(text(util::size(i.size), 13.0, Weight::Semibold));
                        });
                    }
                });
            }
            ui.add_space(6.0);
            ui.label(
                text(
                    trf("{}  Jamais touchés : mots de passe, favoris, extensions, réglages et remplissage automatique.", &[&ph::SHIELD_CHECK]),
                    12.5,
                    Weight::Regular,
                )
                .color(p.muted),
            );
        });
        match choice {
            Choice::Confirm => {
                if let Some(plan) = self.pending_privacy.take() {
                    self.browser_picks.data_on.clear();
                    self.run_privacy_clean(plan.items, plan.caches, plan.quit);
                }
            }
            Choice::Cancel => self.pending_privacy = None,
            Choice::Pending => {}
        }
    }
}

fn icon_button_refresh(ui: &mut Ui) -> bool {
    widgets::icon_button(ui, ph::ARROWS_CLOCKWISE, tr("Actualiser")).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn cache(label: &str) -> Target {
        Target {
            group: Group::Browser,
            label: label.into(),
            id: "browser",
            paths: vec![PathBuf::from("/x")],
            size: 10,
            files: 1,
            blocked: false,
            note: "",
        }
    }

    fn item(b: Browser, kind: Kind) -> Item {
        Item {
            browser: b,
            kind,
            paths: Vec::new(),
            size: 5,
        }
    }

    #[test]
    fn rows_merge_cache_and_data_and_keep_unknown_caches() {
        let targets = [cache("Google Chrome / Chromium"), cache("Navigateur X")];
        let items = [
            item(Browser::Chrome, Kind::History),
            item(Browser::Firefox, Kind::Cookies),
        ];
        let r = rows(&targets, &items);
        let labels: Vec<_> = r.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["Google Chrome", "Firefox", "Navigateur X"]);
        assert!(r[0].cache.is_some() && r[0].data.len() == 1);
    }

    #[test]
    fn only_open_browsers_of_the_plan_count() {
        let targets = [cache("Firefox")];
        let items = [item(Browser::Chrome, Kind::History)];
        let r = rows(&targets, &items);
        let p = plan(&r, &BrowserPicks::default());
        let running = [Browser::Chrome, Browser::Firefox, Browser::Edge];
        assert_eq!(selected_open(&p, &running), [Browser::Firefox]);
        assert!(selected_open(&p, &[]).is_empty());
    }

    #[test]
    fn only_caches_are_picked_by_default() {
        let targets = [cache("Google Chrome")];
        let items = [item(Browser::Chrome, Kind::Cookies)];
        let r = rows(&targets, &items);
        let mut picks = BrowserPicks::default();
        let p = plan(&r, &picks);
        assert_eq!((p.caches.len(), p.items.len()), (1, 0));
        picks.cache_off.insert("Google Chrome".into());
        picks.data_on.insert((Browser::Chrome, Kind::Cookies));
        let p = plan(&r, &picks);
        assert_eq!((p.caches.len(), p.items.len()), (0, 1));
    }
}
