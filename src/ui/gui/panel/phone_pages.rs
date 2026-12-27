//! The pages under More on the phone that have their own body: automatic profiles with the clock rules, the language, the check of the
//! system, a spoken message, and the rows inside measuring the room. They are drawn under the page's heading, which the window keeps at the top
//! (see `Screen::fixed_heading`). What they change is what the computer's window changes, through the same use cases.

use super::*;
use crate::domain::auto::Rule;
use crate::ui::gui::expert::Extra;

/// The line above More while the speaker is gone: a note like the others, muted.
fn more_lost_note(ui: &mut egui::Ui) {
    ui.add(egui::Label::new(prose_sized(msg!("window-phone-more-lost"), 12.0).color(MUTED)).wrap());
}

impl Session {
    /// What the rows of More say about the room (the word at the right of each row).
    pub(super) fn more_facts(&self) -> phone::Facts {
        let shown = crate::i18n::shipped();
        let kept = self.language_saved.clone().filter(|l| shown.contains(l));
        phone::Facts {
            room: clean_text(&self.sp.player().room),
            alarms: self.alarms.counts(),
            rules: self.auto_file.rules.len(),
            // the language by its own name, also while it follows the phone: "Auto" says nothing about which one it is
            language: crate::i18n::name_of(&kept.unwrap_or_else(crate::i18n::current)).to_string(),
        }
    }

    /// The rows of More.
    pub(super) fn phone_more(&mut self, ui: &mut egui::Ui) {
        // Favourites is left out only in the demo, which has none; Automatic profiles is always there, its page says what they are for
        // (a picture of a real phone, `phone`, shows them too)
        let demo = crate::adapters::demo::active() && !self.looks.iter().any(|l| l == "phone");
        let offer = phone::Offer { favourites: !demo, automatic: true, measure: cfg!(feature = "measure") && self.shows(Extra::Measure), language: !demo, backup: !demo && (crate::app::phone_backup::phone().is_some() || crate::adapters::demo::active()) };
        let facts = self.more_facts();
        // the speaker is gone: the line above the page says so (`window-lost`); this one says that the dimmed rows come back with it
        if self.lost.is_some() {
            more_lost_note(ui);
            ui.add_space(8.0);
        }
        let help = self.expert_help(true);
        let (opened, pressed) = super::super::phone_more::list_with_switch(ui, offer, &facts, self.lost.is_none(), &[], Some((self.expert, &help)));
        if let Some(screen) = opened {
            self.nav.open(screen);
        }
        if pressed {
            self.set_expert(ui.ctx(), !self.expert);
        }
    }

    /// The switch for automatic profiles, what it says, and the rules there are. A rule made for the clock has Remove, which asks first.
    pub(super) fn phone_automatic(&mut self, ui: &mut egui::Ui) {
        let on = self.auto_file.on && !self.auto_refused;
        let tip = msg!("window-auto-switch-tip");
        let locked = self.restore_open();
        let switch = ui.add_enabled_ui(!locked, |ui| phone_widgets::switch(ui, &msg!("window-section-auto"), on)).inner.on_hover_text(tip);
        // the switch already says OFF: the computer says "not switching" once, not again under it (the phone keeps its line)
        if on || !phone_widgets::Size::on_desk(ui) {
            ui.label(mono_sized(if on { msg!("window-auto-following") } else { msg!("window-auto-not-switching") }, 12.0).color(MUTED));
        }
        if switch.clicked() {
            // pressing it is a new try, here
            self.auto_refused = false;
            let result = auto::set_switch(&*self.auto_store, !on);
            self.status = Some(Status::action(result.map_err(|e| e.to_string())));
            self.sync_auto(ui.ctx(), true);
        }
        phone_widgets::group_label(ui, &msg!("window-phone-auto-rules"));
        if self.auto_file.rules.is_empty() {
            // (the computer's window makes its rules under this list, on the same tab)
            ui.label(prose(if phone::shell_in(ui.ctx()) != Shell::Phone { msg!("window-auto-no-rules-yet") } else if clock::may_be_late().is_some() { msg!("window-clock-none") } else { msg!("window-phone-auto-none", device = phone_widgets::Size::device_key(ui)) }));
        }
        let caps = self.mirror.caps;
        let rules: Vec<(Rule, String, Option<String>)> = self.auto_file.rules.iter().map(|r| (r.clone(), r.says(), r.not_applicable(&caps))).collect();
        for (rule, says, never) in rules {
            let line = if never.is_some() { msg!("window-phone-auto-rule-never", rule = says.as_str()) } else { says.clone() };
            if phone_widgets::Size::on_desk(ui) {
                // the computer's list: the rule's words with Remove at the right, on one line
                let about = msg!("window-phone-auto-remove-about", rule = says.as_str());
                let (_, remove) = phone_widgets::desk_row(ui, &phone_widgets::DeskRow { lead: "", main: &line, detail: "", extra: "", switch: None, action: &msg!("window-auto-remove"), about: &about, dim: never.is_some(), line: true });
                let remove_id = remove.id;
                let remove = match &never {
                    Some(why) => remove.on_hover_text(why),
                    None => remove,
                };
                if remove.clicked() {
                    let whole = says.clone();
                    self.rule_asking.ask_about(&rule.to_line(), msg!("window-phone-auto-remove-title"), "", move |_| msg!("window-phone-auto-remove-question", rule = whole.as_str()), remove_id);
                }
                continue;
            }
            // one rule is one block: its words across the whole width, Remove under them (a clock rule), more air before the next
            let g = ui.add(egui::Label::new(prose(&line).color(if never.is_some() { MUTED } else { PAPER })).wrap());
            if let Some(why) = never {
                g.on_hover_text(why);
            }
            {
                ui.add_space(4.0);
                let about = msg!("window-phone-auto-remove-about", rule = says.as_str());
                let remove = phone_widgets::text_action_about(ui, &msg!("window-auto-remove"), &about);
                if remove.clicked() {
                    // the question is keyed by the rule's own line, not its place in the list: the list may change while the question is up
                    // the rule is the whole point of the question, so it is never cut short: the question carries it and cuts no name
                    let whole = says.clone();
                    self.rule_asking.ask_about(&rule.to_line(), msg!("window-phone-auto-remove-title"), "", move |_| msg!("window-phone-auto-remove-question", rule = whole.as_str()), remove.id);
                }
            }
            phone_widgets::block_end(ui);
        }
        if let Some(line) = self.rule_asking.dialog(ui.ctx()) {
            let r = auto::remove_rule(&*self.auto_store, &line);
            let changed = r.is_ok();
            if changed {
                // a profile this rule holds goes back at once, not at the next alarm
                let (sp, say, ctx) = (self.sp.clone(), self.auto_say.clone(), ui.ctx().clone());
                let (minute, now) = (local_minute(), crate::app::recover::unix_now());
                thread::spawn(move || {
                    match clock::put_back_if_over(&*sp, &*store(), minute, now) {
                        clock::Outcome::PutBack(m) => drop(say.send(Ok(m))),
                        clock::Outcome::Problem(m) | clock::Outcome::Away(m) | clock::Outcome::Busy(m) => drop(say.send(Err(m))),
                        _ => {}
                    }
                    ctx.request_repaint();
                });
            }
            self.status = Some(Status::action(r.map_err(|e| e.to_string())));
            self.sync_auto(ui.ctx(), true);
            if changed {
                // the next alarm moves
                clock::rules_changed();
            }
        }
    }

    /// Clock rules on the phone (#88): they run with the app closed, while the phone is at home. Only where the phone can schedule alarms:
    /// what they are, the ones that did not run while the phone was away, and a form for a new one.
    pub(super) fn phone_clock(&mut self, ui: &mut egui::Ui) {
        let Some(late) = clock::may_be_late() else { return };
        phone_widgets::group_label(ui, &msg!("window-clock-title"));
        for line in [msg!("window-clock-where"), msg!("window-clock-only"), if late { msg!("window-clock-late") } else { msg!("window-clock-exact") }] {
            ui.label(prose_sized(line, 12.0).color(MUTED));
            ui.add_space(4.0);
        }
        let mut result: Option<crate::R<String>> = None;
        let mut changed = false;
        // what did not run while the phone was away: never applied by itself
        if !self.clock_missed.is_empty() {
            phone_widgets::group_label(ui, &msg!("window-clock-missed"));
            for w in self.clock_missed.clone() {
                let mut done = false;
                if w.due_now {
                    let apply = phone_widgets::name_with_action(ui, &w.text, &msg!("window-clock-apply-now"), &msg!("window-phone-clock-apply-about", rule = w.text.as_str()));
                    if apply.clicked() {
                        let (sp, say, ctx) = (self.sp.clone(), self.auto_say.clone(), ui.ctx().clone());
                        let (minute, now) = (local_minute(), crate::app::recover::unix_now());
                        thread::spawn(move || {
                            let out = clock::apply_missed(&*sp, &*store(), minute, now, w.at, w.minute);
                            let _ = say.send(match out {
                                clock::Outcome::Problem(m) | clock::Outcome::Away(m) | clock::Outcome::Busy(m) => Err(m),
                                other => Ok(other.message()),
                            });
                            ctx.request_repaint();
                        });
                        done = true;
                    }
                    if phone_widgets::text_action(ui, &msg!("window-clock-skip")).clicked() {
                        result = Some(clock::skip(&*self.auto_store, w.at, w.minute));
                        done = true;
                    }
                } else {
                    let got_it = phone_widgets::name_with_action(ui, &w.text, &msg!("window-clock-dismiss"), &msg!("window-phone-clock-dismiss-about", rule = w.text.as_str()));
                    ui.label(prose_sized(msg!("window-clock-over"), 12.0).color(MUTED));
                    if got_it.clicked() {
                        let _ = clock::skip(&*self.auto_store, w.at, w.minute);
                        done = true;
                    }
                }
                if done {
                    self.clock_missed.retain(|m| (m.at, m.minute) != (w.at, w.minute));
                }
            }
        }
        // a new one: two times and a profile
        let mut names: Vec<String> = profile::BUILT_IN.iter().map(|n| n.to_string()).collect();
        names.extend(self.saved.iter().cloned());
        if self.auto_profile.is_empty() || !names.contains(&self.auto_profile) {
            self.auto_profile = names[0].clone();
        }
        phone_widgets::group_label(ui, &msg!("window-phone-clock-new"));
        let wide = ui.available_width();
        for (label, hint, text) in [(msg!("window-phone-clock-from"), "21:00", &mut self.auto_from), (msg!("window-phone-clock-to"), "23:00", &mut self.auto_to)] {
            phone_widgets::field_label(ui, &label);
            ui.add(super::super::theme::line_edit(text).kind(super::super::field::Kind::Time).hint_text(hint).desired_width(wide).min_size(egui::vec2(wide, phone::TOUCH)));
            ui.add_space(8.0);
        }
        let at = names.iter().position(|n| *n == self.auto_profile).unwrap_or(0);
        if let Some(i) = phone_widgets::choices(ui, &msg!("window-auto-use"), &names, at) {
            self.auto_profile = names[i].clone();
        }
        ui.add_space(8.0);
        if phone_widgets::button(ui, &msg!("window-clock-add")).on_hover_text(msg!("window-clock-add-tip")).clicked() {
            // a rule with no times would always fit: that is not a clock rule
            let r = if self.auto_from.trim().is_empty() || self.auto_to.trim().is_empty() {
                Err(msg!("window-clock-need-times").into())
            } else {
                auto::add_from_form(&*self.auto_store, Trigger::Any, &self.auto_from, &self.auto_to, &self.auto_profile)
            };
            if r.is_ok() {
                self.auto_from.clear();
                self.auto_to.clear();
                changed = true;
            }
            result = Some(r);
        }
        if let Some(r) = result {
            self.status = Some(Status::action(r.map_err(|e| e.to_string())));
            self.sync_auto(ui.ctx(), true);
        }
        if changed {
            // the next alarm moves, and the first clock rule asks for the "Alarms & reminders" access
            clock::rules_changed();
        }
    }

    /// The language: the phone's own, or one of ours by its own name. It takes effect the next time sonostune starts.
    pub(super) fn phone_language(&mut self, ui: &mut egui::Ui) {
        let shown = crate::i18n::shipped();
        // a saved choice we don't have a file for counts as none: that is what the start does with it
        let kept = self.language_saved.clone().filter(|l| shown.contains(l));
        // the words follow the device (computer, tablet or phone), not the width of the window; the layout follows the width
        let device = phone_widgets::Size::device_key(ui);
        let mut options = vec![msg!("window-language-auto", device = device)];
        options.extend(shown.iter().map(|code| crate::i18n::name_of(code).to_string()));
        let at = kept.as_ref().and_then(|k| shown.iter().position(|c| c == k)).map_or(0, |i| i + 1);
        ui.label(prose_sized(if device == "computer" { msg!("window-language-hint") } else { msg!("window-phone-language-hint") }, 12.0).color(MUTED));
        ui.add_space(8.0);
        // the page always has its title above it (the phone's header, the computer's tab page), so the choices do not name themselves a second time (a screen reader still hears the name)
        let picked = phone_widgets::choices_inline(ui, &msg!("window-phone-language"), &options, at);
        if let Some(i) = picked {
            let choice = i.checked_sub(1).map(|k| shown[k].clone());
            if i != at {
                // on the phone, following the language means the phone's own
                let said = change_language(&self.settings, choice.as_deref(), device);
                if said.is_ok() {
                    self.language_saved = choice;
                }
                self.status = Some(Status::action(said));
            }
        }
    }

    /// Check my system: the report is made when the page opens (it only reads the network and the speakers), shown before anything is copied.
    pub(super) fn phone_check(&mut self, ui: &mut egui::Ui) {
        // the page has just opened: what was last done on another page ("Height +5") says nothing here. A problem stays.
        if self.check_page.is_none() && self.status.as_ref().is_some_and(|s| s.result.is_ok()) {
            self.status = None;
        }
        let page = self.check_page.get_or_insert_with(|| super::super::check::Page::start(ui.ctx(), self.looks.iter().any(|l| l == "phone").then_some(crate::domain::check::Device::Phone), Some(self.sp.player().clone())));
        page.phone_ui(ui);
    }

    /// Say something: the words and where, then one button. It plays out loud, so nothing starts until the button is pressed.
    pub(super) fn phone_say(&mut self, ui: &mut egui::Ui, held_back: bool) {
        let wait = Wait::of(self.closing, self.restore_open(), self.held.is_some(), self.strip.fading());
        let room = clean_text(&self.sp.player().room);
        self.announcer.phone_ui(ui, wait, held_back, &room, self.mirror.volume, self.ceiling);
    }

    /// Measuring the room, on its page: what changed, the suggestion and the button that starts a measurement. The seats and the blind test are
    /// the rows under it, each a page of its own.
    #[cfg(feature = "measure")]
    pub(super) fn phone_measure(&mut self, ui: &mut egui::Ui) {
        if let Some(st) = &self.state {
            self.room.ui(ui, &self.sp, st, self.blind.running(), false);
        }
        if let Some(s) = self.room.take_try() {
            self.send(Cmd::TrySuggestion(s));
        }
    }

    /// Inside measuring the room: the rows that open the seats and the blind test.
    #[cfg(feature = "measure")]
    pub(super) fn phone_measure_rows(&mut self, ui: &mut egui::Ui) {
        let mut open = None;
        ui.add_space(18.0);
        for screen in [phone::Screen::Seats, phone::Screen::Blind] {
            if phone_widgets::list_row_with(ui, &screen.title(), "").clicked() {
                open = Some(screen);
            }
        }
        if let Some(screen) = open {
            self.nav.open(screen);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_about_dimmed_rows_is_muted_like_the_other_notes() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 300.0))), ..Default::default() }, more_lost_note);
        out.textures_delta.clear();
        let words = msg!("window-phone-more-lost");
        fn colour_of(s: &egui::epaint::Shape, words: &str) -> Option<egui::Color32> {
            match s {
                egui::epaint::Shape::Text(t) if t.galley.text() == words => t.galley.job.sections.first().map(|sec| sec.format.color),
                egui::epaint::Shape::Vec(v) => v.iter().find_map(|s| colour_of(s, words)),
                _ => None,
            }
        }
        let colour = out.shapes.iter().find_map(|c| colour_of(&c.shape, &words)).expect("the line is drawn");
        assert_eq!(colour, MUTED);
    }
}
