//! The computer's window: the player is always in view, and the rest of the window is behind tabs (Sound, Queue, Favourites, Alarms, Sleep,
//! Automatic, Rooms, More). From [COLUMN_FROM] points wide the player is a column on the left and the tabs are on the right; under that the
//! player is a strip at the top and the tabs are under it. Only what is under the tab row scrolls, each tab with its own place.
//!
//! The numbers that decide the layout are plain functions, checked by the tests below without drawing. `panel.rs` fills the player's
//! [pp::Model] from the speaker and draws what each tab holds; this file draws the frame: the tab row and the strip.

use eframe::egui::{self, pos2, vec2, FocusDirection, Rect, Role, Sense, Stroke, WidgetInfo};

use super::phone::Screen;
use super::phone_playing as pp;
use super::phone_widgets::{self, galley};
use super::theme::{prose_sized, LINE, MUTED, PAPER};
use crate::i18n::msg;

/// From this width (in points) the player is a column on the left; under it, a strip at the top.
pub const COLUMN_FROM: f32 = 900.0;
/// The width of the column, with its divider.
pub const COLUMN: f32 = 304.0;
/// The room at the left and right of what the column and the strip hold.
pub const SIDE: f32 = 20.0;
/// The room at the left and right of the content under the tabs.
pub const CONTENT_SIDE: f32 = 24.0;
/// The height of the row of tabs.
pub const TAB_ROW: f32 = 48.0;
/// The least the page of a tab gets, the row of tabs counted in: when the player's strip is longer than the rest allows, the strip scrolls.
pub const MIN_PAGE: f32 = 170.0;
/// What the strip takes besides its own height: the room over it, and the divider and the room under it, before the row of tabs. The page's
/// least ([MIN_PAGE]) is what is left after these.
pub const STRIP_FRAME: f32 = 26.0;
/// More room for the page while a measurement, a blind test or an announcement runs: its text, its answers and its Stop come first.
pub const RUNNING_EXTRA: f32 = 100.0;
/// The least the strip gets: its cover, title, progress, the transport and the volume, in view at the top.
pub const STRIP_LEAST: f32 = 150.0;
/// Under this the strip takes the sideways phone's tight layout.
pub const STRIP_TALL: f32 = 330.0;
/// The room round a tab's name, at each side: 12 (24 between two names), and 7 (14 between them) when that is what lets all the tabs stand
/// in the row. The underline of the open tab is as wide as the name.
const TAB_PADS: [f32; 2] = [12.0, 7.0];
/// The button at the end of the row when the last tabs are in a menu.
const MENU_BUTTON: f32 = 48.0;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The player on the left, the tabs on the right.
    Column,
    /// The player on top, the tabs under it.
    Strip,
}

/// Where the player goes in a window `width` points wide. A width we can't read (NaN) gets the strip, which works at any width.
pub fn place_for(width: f32) -> Place {
    if width >= COLUMN_FROM {
        Place::Column
    } else {
        Place::Strip
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tab {
    #[default]
    Sound,
    Queue,
    Favourites,
    Alarms,
    Sleep,
    Automatic,
    Rooms,
    More,
}

impl Tab {
    /// In the order they are drawn.
    pub const ALL: [Tab; 8] = [Tab::Sound, Tab::Queue, Tab::Favourites, Tab::Alarms, Tab::Sleep, Tab::Automatic, Tab::Rooms, Tab::More];

    pub fn name(self) -> String {
        match self {
            Tab::Sound => msg!("window-tab-sound"),
            Tab::Queue => msg!("window-tab-queue"),
            Tab::Favourites => msg!("window-tab-favourites"),
            Tab::Alarms => msg!("window-tab-alarms"),
            Tab::Sleep => msg!("window-tab-sleep"),
            Tab::Automatic => msg!("window-tab-automatic"),
            Tab::Rooms => msg!("window-tab-rooms"),
            Tab::More => msg!("window-tab-more"),
        }
    }

    /// The first page of this tab, as the phone's navigation knows it: the pages under More (and the page that is open there) are what `nav`
    /// says while this tab is open, so the checks that ask which page is showing (the Backup page's question) are right on a tablet too.
    pub fn screen(self) -> Screen {
        match self {
            Tab::Sound => Screen::Sound,
            Tab::Queue => Screen::Queue,
            Tab::Favourites => Screen::Favourites,
            Tab::Alarms => Screen::Alarms,
            Tab::Sleep => Screen::Sleep,
            Tab::Automatic => Screen::Automatic,
            Tab::Rooms => Screen::Rooms,
            Tab::More => Screen::More,
        }
    }

    /// The tab a picture of a phone screen (`SONOSTUNE_SCREEN`) is a picture of here: what the phone has under More is on More.
    pub fn for_screen(screen: Screen) -> Tab {
        match screen {
            Screen::Playing | Screen::Sound => Tab::Sound,
            Screen::Queue => Tab::Queue,
            Screen::Favourites => Tab::Favourites,
            Screen::Alarms => Tab::Alarms,
            Screen::Sleep => Tab::Sleep,
            Screen::Automatic => Tab::Automatic,
            Screen::Rooms => Tab::Rooms,
            Screen::More | Screen::Measure | Screen::Language | Screen::Check | Screen::Backup | Screen::Say | Screen::Seats | Screen::Blind => Tab::More,
        }
    }
}

/// The room round each tab's name for names `names` wide in a row `width` wide: the first of [TAB_PADS] that lets every tab stand in the row (the
/// first tab's name starts [CONTENT_SIDE] in from the edge, as the content under it does), else the tightest.
pub fn tab_pad(names: &[f32], width: f32) -> f32 {
    TAB_PADS.into_iter().find(|pad| names.iter().map(|w| w + 2.0 * pad).sum::<f32>() <= width - 2.0 * (CONTENT_SIDE - pad)).unwrap_or(TAB_PADS[1])
}

/// How many of the tabs, from the first, fit in `room` points when they stand one after the other and the rest go into a menu whose button
/// is `menu` wide. All of them when they all fit (then there is no menu).
pub fn fitting(widths: &[f32], room: f32, menu: f32) -> usize {
    if widths.iter().sum::<f32>() <= room {
        return widths.len();
    }
    let mut used = menu;
    let mut n = 0;
    for w in widths {
        if used + w > room {
            break;
        }
        used += w;
        n += 1;
    }
    n
}

/// Does the Space key play or pause? Only when no control has the keyboard (a text box takes the space as a letter, a button as a press) and
/// nothing holds the speaker (a measurement, a restore, an announcement).
pub fn space_plays(something_focused: bool, held: bool, pressed: bool) -> bool {
    pressed && !something_focused && !held
}

/// Is there room for the transport and the volume side by side? The transport is `transport` wide, the volume needs `volume` at the least.
pub fn side_by_side(width: f32, transport: f32, volume: f32) -> bool {
    width >= transport + 16.0 + volume
}

/// The row of tabs, as wide as `ui` is. `open` is the one that is shown; a tab that was chosen (by a click, Enter or an arrow key) is
/// returned. When the names do not all fit, the last ones are in a menu at the end of the row: the row never scrolls sideways.
/// `enabled` is false while something takes the window over (a measurement): the tabs are shown and cannot be chosen.
pub fn tab_row(ui: &mut egui::Ui, open: Tab, enabled: bool) -> Option<Tab> {
    let width = ui.available_width();
    let mut chosen = None;
    ui.scope_builder(egui::UiBuilder::new().id_salt("desk-tabs").layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
        let (row, _) = ui.allocate_exact_size(vec2(width, TAB_ROW), Sense::hover());
        ui.ctx().accesskit_node_builder(ui.unique_id(), |b| {
            b.set_role(Role::TabList);
            b.set_bounds(egui::accesskit::Rect { x0: row.min.x.into(), y0: row.min.y.into(), x1: row.max.x.into(), y1: row.max.y.into() });
        });
        let names: Vec<String> = Tab::ALL.iter().map(|t| t.name()).collect();
        let galleys: Vec<_> = names.iter().map(|n| galley(ui, prose_sized(n, 14.0), None)).collect();
        let pad = tab_pad(&galleys.iter().map(|g| g.size().x).collect::<Vec<_>>(), width);
        let widths: Vec<f32> = galleys.iter().map(|g| g.size().x + 2.0 * pad).collect();
        let start = CONTENT_SIDE - pad;
        let shown = fitting(&widths, width - 2.0 * start, MENU_BUTTON);
        let mut x = row.left() + start;
        // a tab had the keyboard focus in the frame before: an arrow key moves it along the row (and opens the tab it lands on), where an arrow
        // key that brings it here from the player only moves it
        let had_focus_id = egui::Id::NULL.with("tab-had-focus");
        let had_focus = ui.ctx().data(|d| d.get_temp::<bool>(had_focus_id)).unwrap_or(false);
        let mut has_focus = false;
        for (i, tab) in Tab::ALL.iter().take(shown).enumerate() {
            let rect = Rect::from_min_size(pos2(x, row.top()), vec2(widths[i], TAB_ROW));
            x += widths[i];
            let r = ui.interact(rect, ui.scope_id().with(("tab", i)), if enabled { Sense::click() } else { Sense::hover() });
            let on = *tab == open;
            let ink = if on || (r.hovered() && enabled) { PAPER } else { MUTED };
            let g = galleys[i].clone();
            ui.painter().galley(pos2(rect.left() + pad, rect.center().y - g.size().y / 2.0), g, ink);
            phone_widgets::focus_ring(ui, &r, rect.shrink2(vec2(2.0, 8.0)));
            let name = &names[i];
            r.widget_info(|| WidgetInfo::labeled(Role::Tab, enabled, name));
            ui.ctx().accesskit_node_builder(r.id, |b| b.set_selected(on));
            // an arrow key moved the keyboard focus here from a tab next to it (see above): the tab opens with it
            has_focus |= r.has_focus();
            let by_arrow = had_focus && r.has_focus() && matches!(r.focused_via(), Some(FocusDirection::Left | FocusDirection::Right));
            if enabled && (r.clicked() || (by_arrow && !on)) {
                chosen = Some(*tab);
            }
        }
        ui.ctx().data_mut(|d| d.insert_temp(had_focus_id, has_focus));
        // the hairline under the row, and the open tab's line over it
        ui.painter().hline(row.x_range(), row.bottom() - 0.5, Stroke::new(1.0, LINE));
        if let Some(on) = Tab::ALL.iter().position(|t| *t == open).filter(|i| *i < shown) {
            let left = row.left() + start + widths[..on].iter().sum::<f32>();
            ui.painter().rect_filled(Rect::from_min_max(pos2(left + pad, row.bottom() - 2.0), pos2(left + widths[on] - pad, row.bottom())), 0, PAPER);
        }
        if shown < Tab::ALL.len() {
            let rect = Rect::from_min_size(pos2(x, row.top()), vec2(MENU_BUTTON, TAB_ROW));
            let r = ui.interact(rect, ui.scope_id().with("tabs-menu"), if enabled { Sense::click() } else { Sense::hover() });
            let inside = Tab::ALL.iter().position(|t| *t == open).is_some_and(|i| i >= shown);
            let ink = if inside || (r.hovered() && enabled) { PAPER } else { MUTED };
            for dx in [-8.0, 0.0, 8.0] {
                ui.painter().rect_filled(Rect::from_center_size(rect.center() + vec2(dx, 0.0), vec2(4.0, 4.0)), 0, ink);
            }
            if inside {
                ui.painter().rect_filled(Rect::from_min_max(pos2(rect.left() + 8.0, row.bottom() - 2.0), pos2(rect.right() - 8.0, row.bottom())), 0, PAPER);
            }
            phone_widgets::focus_ring(ui, &r, rect.shrink2(vec2(2.0, 8.0)));
            let name = msg!("window-tabs-more");
            r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &name));
            let r = r.on_hover_text(&name);
            egui::Popup::menu(&r).show(|ui| {
                for tab in Tab::ALL.iter().skip(shown) {
                    if ui.selectable_label(*tab == open, tab.name()).clicked() {
                        chosen = Some(*tab);
                    }
                }
            });
        }
    });
    chosen
}

/// The player as a strip across the top of the window: the cover with the room's name, the song and the progress beside it, and under that
/// the transport and the volume side by side (stacked when there is no room), and the profiles.
pub(super) fn strip(ui: &mut egui::Ui, m: &pp::Model, env: pp::Env, geo: pp::Geo) -> pp::Reply {
    let mut r = pp::Reply::default();
    let ctx = ui.ctx().clone();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let compact = pp::compact(ctx.zoom_factor(), ctx.content_rect().width());
        let width = ui.available_width();
        if let Some(lost) = &m.lost {
            pp::sentence(ui, lost, true);
            if pp::wrapped_action(ui, &msg!("window-lost-choose")) {
                r.choose_room = true;
            }
        }
        let gone = m.look == pp::Look::Gone;
        let top = ui.cursor().top();
        let left = ui.cursor().left();
        // short and sideways: the transport stands at the right of the title, and the volume and the progress side by side under it
        let tight = geo.tight && m.transport.is_some();
        let (side_w, main_w, gap) = geo.transport[compact as usize];
        let transport_w = pp::transport_width((side_w, main_w, gap), m.transport.as_ref().is_some_and(|t| t.modes.is_some()));
        // the text goes first: the cover is as tall as it turns out to be
        let side = if compact { geo.strip_cover.1 } else { geo.strip_cover.0 };
        let text_left = left + side + 16.0;
        let text_width = (width - side - 16.0).max(40.0);
        let mut text = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(text_left, top), pos2(left + width, f32::MAX / 4.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        text.spacing_mut().item_spacing.y = 0.0;
        if gone || m.stale {
            text.set_opacity(0.45);
        }
        pp::header(&mut text, m, compact, env, geo.queue_icon, &mut r);
        // (under the room's name, as in the column)
        if let Some(g) = &m.group_line {
            pp::sentence(&mut text, g, true);
        }
        let notice_at = pos2(text_left, text.cursor().top());
        let mut band_bottom = 0.0f32;
        if tight {
            let info_w = (text_width - transport_w - 16.0).max(80.0);
            let mut info = text.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(text_left, notice_at.y), pos2(text_left + info_w, f32::MAX / 4.0))).layout(egui::Layout::top_down(egui::Align::Min)));
            info.spacing_mut().item_spacing.y = 0.0;
            pp::info(&mut info, m, info_w, compact, pp::plate_has_title(m, 0.0), geo.title, &mut r);
            text.advance_cursor_after_rect(info.min_rect());
            let t = m.transport.as_ref().expect("a transport");
            let mut transport = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(left + width - transport_w, notice_at.y + 4.0), vec2(transport_w, main_w))).layout(egui::Layout::top_down(egui::Align::Min)));
            if !m.enabled {
                transport.disable();
            }
            if gone || m.stale {
                transport.set_opacity(0.45);
            }
            pp::transport_sized(&mut transport, t, geo.transport[compact as usize], &mut r);
            band_bottom = transport.min_rect().bottom();
        } else {
            pp::info(&mut text, m, text_width, compact, pp::plate_has_title(m, 0.0), geo.title, &mut r);
        }
        if let Some(p) = m.progress.as_ref().filter(|_| !geo.progress_last && !tight) {
            text.add_enabled_ui(m.enabled, |ui| pp::progress_tall(ui, p, compact, geo.size.touch, geo.size.thumb, &mut r));
        }
        let bottom = text.min_rect().bottom().max(band_bottom);
        let cover_side = side;
        let (cover, _) = ui.allocate_exact_size(vec2(width, cover_side.max(bottom - top)), Sense::hover());
        ui.scope(|ui| {
            if gone || m.stale {
                ui.set_opacity(0.45);
            }
            pp::plate(ui, Rect::from_min_size(cover.min, vec2(cover_side, cover_side)), m);
        });
        ui.add_space(if tight { 0.0 } else if geo.progress_last { 4.0 } else { 16.0 });
        ui.add_enabled_ui(m.enabled, |ui| {
            let beside = !tight && m.transport.is_some() && side_by_side(width, transport_w, if geo.queue_icon { 200.0 } else { 260.0 });
            let before_volume = ui.cursor().top();
            if tight {
                // the volume and the progress, each in half of the width
                let half = ((width - 24.0) / 2.0).max(120.0);
                let x0 = ui.cursor().left();
                let mut volume = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(x0, before_volume), pos2(x0 + if m.progress.is_some() { half } else { width }, f32::MAX / 4.0))).layout(egui::Layout::top_down(egui::Align::Min)));
                volume.spacing_mut().item_spacing.y = 0.0;
                pp::volume_block(&mut volume, m, geo.size, &mut r);
                let mut h = volume.min_rect().height();
                if let Some(p) = &m.progress {
                    let mut progress = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(x0 + width - half, before_volume), pos2(x0 + width, f32::MAX / 4.0))).layout(egui::Layout::top_down(egui::Align::Min)));
                    progress.spacing_mut().item_spacing.y = 0.0;
                    // the progress is as low as the volume's slider: under its label
                    progress.add_space((h - geo.size.touch).max(0.0));
                    pp::progress_tall(&mut progress, p, compact, geo.size.touch, geo.size.thumb, &mut r);
                    h = h.max(progress.min_rect().height());
                }
                ui.advance_cursor_after_rect(Rect::from_min_size(pos2(x0, before_volume), vec2(width, h)));
            } else if beside {
                let t = m.transport.as_ref().expect("a transport");
                let vh_key = egui::Id::NULL.with("strip-volume-height");
                let vh: f32 = ui.data(|d| d.get_temp(vh_key)).unwrap_or(78.0);
                let x0 = ui.cursor().left();
                let mut volume = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(x0 + transport_w + 16.0, before_volume), pos2(x0 + width, f32::MAX / 4.0))).layout(egui::Layout::top_down(egui::Align::Min)));
                let mut transport = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(x0, before_volume + ((vh - main_w) / 2.0).max(0.0)), vec2(transport_w, main_w))).layout(egui::Layout::top_down(egui::Align::Min)));
                pp::transport_sized(&mut transport, t, geo.transport[compact as usize], &mut r);
                volume.spacing_mut().item_spacing.y = 0.0;
                pp::volume_block(&mut volume, m, geo.size, &mut r);
                let h = volume.min_rect().height().max(main_w);
                ui.advance_cursor_after_rect(Rect::from_min_size(pos2(x0, before_volume), vec2(width, h)));
                if (h - vh).abs() > 0.5 {
                    ui.data_mut(|d| d.insert_temp(vh_key, h));
                    ctx.request_repaint();
                }
            } else {
                if let Some(t) = &m.transport {
                    pp::transport_sized(ui, t, geo.transport[compact as usize], &mut r);
                    ui.add_space(8.0);
                }
                pp::volume_block(ui, m, geo.size, &mut r);
                if let Some(t) = &m.transport {
                    pp::modes_below(ui, t, geo.transport[compact as usize], &mut r);
                }
            }
            if let Some(p) = m.progress.as_ref().filter(|_| geo.progress_last && !tight) {
                ui.add_space(8.0);
                pp::progress_tall(ui, p, compact, geo.size.touch, geo.size.thumb, &mut r);
            }
            ui.add_space(12.0);
            let per = geo.per_row(ui, &m.profiles, compact, width);
            if geo.profile_label && !m.profiles.is_empty() {
                pp::profile_label(ui);
            }
            if let Some(i) = phone_widgets::profile_buttons_sized(ui, &m.profiles, per, geo.profile.0, geo.profile.1) {
                r.profile = Some(m.profiles[i].clone());
            }
        });
        ui.add_space(12.0);
        pp::keep_moving(&ctx, m, env);
        if let Some(n) = &m.notice {
            let view = ui.clip_rect();
            let key = egui::Id::NULL.with("strip-notice-height");
            let height: f32 = ui.data(|d| d.get_temp(key)).unwrap_or(48.0);
            let at = pos2(notice_at.x, notice_at.y.max(view.top()));
            let h = pp::notice_over(&ctx, pp::NoticePlace { at, width: text_width, view, at_least: 0.0 }, n, (m.undo_offered, m.undo_enabled), &mut r);
            if (h - height).abs() > 0.5 {
                ui.data_mut(|d| d.insert_temp(key, h));
                ctx.request_repaint();
            }
        }
    });
    r
}

/// The column's divider and the strip's: one hairline.
pub fn divider(ui: &egui::Ui, rect: Rect, vertical: bool) {
    let p = ui.painter();
    if vertical {
        p.vline(rect.right() - 0.5, rect.y_range(), Stroke::new(1.0, LINE));
    } else {
        p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tabs_are_24_apart_and_14_when_that_is_what_lets_them_all_stand() {
        let names = [40.0; 8];
        // 24 apart: 8 x (40 + 24) = 512, and the first name stands 24 in from each edge, so the pads at the ends count 12 less each: 536
        assert_eq!(tab_pad(&names, 640.0), 12.0);
        assert_eq!(tab_pad(&names, 536.0), 12.0);
        // 14 apart: 8 x (40 + 14) = 432, and 17 at each end: 466
        assert_eq!(tab_pad(&names, 535.9), 7.0);
        assert_eq!(tab_pad(&names, 466.0), 7.0);
        // not even 14 apart: the tightest, and the last tabs go into the menu
        assert_eq!(tab_pad(&names, 465.9), 7.0);
        assert_eq!(fitting(&[54.0; 8], 466.0 - 2.0 * 17.0, 48.0), 8);
        assert!(fitting(&[54.0; 8], 465.9 - 2.0 * 17.0, 48.0) < 8);
    }

    #[test]
    fn the_players_sizes_are_the_designs_for_a_pointer_and_48_for_a_finger() {
        let d = pp::Geo::desk_for(false);
        assert_eq!((d.size.touch, d.size.thumb, d.profile.0), (36.0, vec2(10.0, 20.0), 36.0));
        assert_eq!(d.transport[0], (40.0, 48.0, 12.0));
        assert_eq!(d.cover.1, 264.0);
        assert!(d.profile_label && d.title == Some(20.0));
        let t = pp::Geo::desk_for(true);
        assert_eq!((t.size.touch, t.profile.0), (48.0, 48.0));
        assert!(t.profile_label && t.title == Some(20.0) && !t.queue_icon, "the same layout, bigger controls");
        let p = pp::Geo::PHONE;
        assert_eq!((p.size.touch, p.size.thumb, p.profile.0), (48.0, vec2(12.0, 28.0), 48.0), "the phone is as it was");
    }

    #[test]
    fn the_player_is_a_column_from_900_points_and_a_strip_under_that() {
        assert_eq!(place_for(900.0), Place::Column);
        assert_eq!(place_for(1000.0), Place::Column);
        assert_eq!(place_for(899.9), Place::Strip);
        assert_eq!(place_for(600.0), Place::Strip);
        assert_eq!(place_for(f32::NAN), Place::Strip);
    }

    #[test]
    fn the_tabs_are_these_eight_in_this_order_and_each_has_its_own_name() {
        assert_eq!(Tab::ALL.len(), 8);
        let names: Vec<String> = Tab::ALL.iter().map(|t| t.name()).collect();
        assert_eq!(names, ["Sound", "Queue", "Favourites", "Alarms", "Sleep", "Automatic", "Rooms", "More"]);
        let mut sorted = names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 8, "no two tabs share a name");
    }

    #[test]
    fn every_tab_fits_or_the_last_ones_go_into_the_menu() {
        let widths = [80.0, 70.0, 100.0, 70.0, 70.0, 90.0, 70.0, 70.0];
        let total: f32 = widths.iter().sum();
        assert_eq!(fitting(&widths, total, 48.0), 8, "all of them fit: no menu");
        assert_eq!(fitting(&widths, total + 100.0, 48.0), 8);
        // one point short: the menu takes room, and tabs go into it from the end
        let n = fitting(&widths, total - 1.0, 48.0);
        assert!(n < 8, "{n}");
        let used: f32 = widths[..n].iter().sum::<f32>() + 48.0;
        assert!(used <= total - 1.0, "what is shown and the button fit");
        assert!(used + widths[n] > total - 1.0, "and one more would not");
        // no room at all: everything is in the menu
        assert_eq!(fitting(&widths, 40.0, 48.0), 0);
        assert_eq!(fitting(&[], 10.0, 48.0), 0);
    }

    #[test]
    fn the_phone_screens_of_a_picture_have_a_tab_each() {
        assert_eq!(Tab::for_screen(Screen::Playing), Tab::Sound);
        assert_eq!(Tab::for_screen(Screen::Sleep), Tab::Sleep);
        assert_eq!(Tab::for_screen(Screen::Measure), Tab::More);
        assert_eq!(Tab::for_screen(Screen::Blind), Tab::More);
        assert_eq!(Tab::for_screen(Screen::Backup), Tab::More);
        assert_eq!(Tab::for_screen(Screen::Rooms), Tab::Rooms);
        assert_eq!(Tab::for_screen(Screen::Queue), Tab::Queue);
    }

    #[test]
    fn space_plays_only_when_nothing_has_the_keyboard_and_nothing_holds_the_speaker() {
        assert!(space_plays(false, false, true));
        assert!(!space_plays(true, false, true), "a text box or a button has it");
        assert!(!space_plays(false, true, true), "a measurement or an announcement holds the speaker");
        assert!(!space_plays(false, false, false), "no key");
    }

    #[test]
    fn the_transport_and_the_volume_stand_side_by_side_only_when_both_have_room() {
        assert!(side_by_side(600.0, 152.0, 260.0));
        assert!(!side_by_side(400.0, 152.0, 260.0));
        assert!(side_by_side(428.0, 152.0, 260.0));
        assert!(!side_by_side(427.9, 152.0, 260.0));
    }
}
