//! Presentation clock. Advancing it has no access to the machine or input queue.
//! Ticks are display vblanks (~59.83 Hz), including interpolated frames.
use crate::{
    battle::Unit,
    game::{Game, Page, View},
};
use std::collections::HashMap;
#[derive(Default)]
pub struct Motion {
    last: View,
    now: u64,
    born: u64,
    moved: u64,
    phase_started: u64,
    focus: [u8; 4],
    effects_until: u64,
    hint_start: u64,
    hint_requested: bool,
    pressed: Option<u64>,
    held: bool,
    before: u8,
    live: bool,
    switching: bool,
    leaving: Option<u64>,
    defeated: Option<u64>,
    scan_exit: Option<(u64, u8)>,
    summon_ready: Option<u64>,
    trapped: bool,
    sign_fade: u8,
    relic_fade: u8,
    pub(super) banner: bool,
    dots: [[u8; 3]; 4],
    hits: [crate::battle::Callouts; 4],
    bars: HashMap<u16, Bar>,
}
#[derive(Clone, Copy)]
struct Bar {
    start: u64,
    recovered: Option<u64>,
    smirking: Option<u64>,
    smirk_onset: bool,
    source: [f32; 2],
    target: [f32; 2],
}
fn eased(age: u64, duration: u64) -> f32 {
    let p = (age as f32 / duration as f32).min(1.);
    p * p * (3. - 2. * p)
}
impl Bar {
    fn at(&self, tick: u64, idx: usize) -> f32 {
        self.source[idx]
            + (self.target[idx] - self.source[idx]) * eased(tick.saturating_sub(self.start), 15)
    }
}
fn sign_fade(previous: u8, walking: bool, covered: bool) -> u8 {
    if !walking {
        0
    } else if covered {
        (previous + 4).min(12)
    } else {
        previous.saturating_sub(1)
    }
}

impl Motion {
    const EXIT_TICKS: u64 = 6;
    pub fn exit_window(&self) -> std::ops::RangeInclusive<u64> {
        self.now..=self.now.saturating_add(Self::EXIT_TICKS)
    }
    fn update_unit(&mut self, u: &Unit) {
        let now = self.now;
        let target = [u.hp as f32, u.mp as f32];
        let observed = self.bars.contains_key(&u.id);
        let b = self.bars.entry(u.id).or_insert(Bar {
            start: now,
            recovered: None,
            smirking: None,
            smirk_onset: false,
            source: target,
            target,
        });
        if u.ailments & 0x10 != 0 {
            // Loading a battle with an existing status must not replay its award.
            if b.smirking.is_none() {
                b.smirk_onset = observed;
                b.smirking = Some(now);
            }
        } else {
            b.smirking = None;
        }
        if target != b.target {
            *b = Bar {
                start: now,
                smirking: b.smirking,
                smirk_onset: b.smirk_onset,
                recovered: if target[0] > b.target[0] {
                    Some(now)
                } else {
                    b.recovered
                },
                source: [b.at(now, 0), b.at(now, 1)],
                target,
            };
        }
    }
    pub fn recent_change(&self, id: u16) -> bool {
        self.bars
            .get(&id)
            .is_some_and(|bar| bar.source != bar.target && self.now.saturating_sub(bar.start) < 90)
    }
    pub fn hits(&self, slot: usize) -> [Option<crate::battle::Callout>; 2] {
        self.hits[0][slot]
    }
    pub fn speech_dots(&self) -> [u8; 3] {
        self.dots[0]
    }
    // Hint time belongs to a command set. Moving the cursor or the
    // dismissal of a battle caption must not restart the timer.
    pub fn request_hints(&mut self, held: bool) {
        self.hint_requested = held;
    }
    pub fn closing_effects(&self) -> bool {
        self.now < self.effects_until
    }
    pub fn inspecting(&self) -> bool {
        self.hint_requested
    }
    pub fn hint_alpha(&self) -> u8 {
        let age = self.now.saturating_sub(self.hint_start);
        (255. * (1. - eased(age.saturating_sub(72), 16))).round() as u8
    }
    pub fn focus_amount(&self, index: usize) -> f32 {
        eased(
            u64::from(self.focus.get(index).copied().unwrap_or_default()),
            10,
        )
    }
    pub fn tick(&mut self, game: &Game, now: u64, down: bool) {
        self.now = now;
        let actor = game
            .battle
            .as_ref()
            .filter(|_| game.view.page == Page::Battle)
            .map(|b| usize::from(b.actor));
        for (i, t) in self.focus.iter_mut().enumerate() {
            *t = if actor == Some(i) {
                (*t + 1).min(10)
            } else {
                t.saturating_sub(1)
            };
        }
        let v = game.view;
        if v.page == Page::Units
            && v.swap_sheet
            && game.unit_source.is_some_and(|i| i >= 4)
            && game.roster.get(v.row as usize).is_some_and(Option::is_none)
        {
            // A stock selection spends two ticks on the leader before
            // snapping to the first destination. In that case the outgoing
            // sheet is already two ticks into its six-tick retirement.
            let from_leader = self.last.page == Page::Units
                && self.last.row == 0
                && self.last.stock_source.is_some()
                && self.last.stock_source == v.stock_source;
            self.summon_ready
                .get_or_insert(now + if from_leader { 4 } else { 6 });
        } else {
            self.summon_ready = None;
        }
        // Blend the chart in place. Keep the full map, traps and modal
        // controls at normal contrast even while a field sign is fading.
        let walking = v.page == Page::Field
            && v.choice.is_none()
            && game.map.as_ref().is_some_and(|m| m.free_look());
        self.sign_fade = sign_fade(self.sign_fade, walking, game.sign_until > now);
        self.relic_fade = if walking && game.relic_until > now {
            12
        } else if walking {
            self.relic_fade.saturating_sub(1)
        } else {
            0
        };
        self.banner = walking && game.banner_until > now;

        if self.hint_requested
            || v.page != self.last.page
            || v.mode != self.last.mode
            || v.choice.is_some() != self.last.choice.is_some()
            || v.shortcuts != self.last.shortcuts
            || v.ready && !self.last.ready
        {
            self.hint_start = now;
        }
        if v.page != self.last.page || v.mode != self.last.mode {
            // The original Effects table slides out for twelve display
            // ticks after command input has already resumed.
            self.effects_until = if self.last.page == Page::Battle
                && self.last.mode == 2
                && v.page == Page::Battle
                && v.mode == 1
            {
                now.saturating_add(12)
            } else {
                0
            };
            self.phase_started = now;
        }
        // Like the room actors, the hit sprites are submitted before
        // their frame is presented. Drop the queue on leaving battle.
        if v.page == Page::Battle {
            self.hits.rotate_left(1);
            self.hits[3] = game.battle.as_ref().map(|b| b.callouts).unwrap_or_default();
        } else if self.last.page == Page::Battle {
            self.hits = Default::default();
        }
        // Both guest screens present the room clock three vblanks after
        // it advances. Delay only the dots, never the selected actor or input.
        if let Some(s) = game.choices.as_ref().and_then(|c| c.speech.as_ref()) {
            if !self.last.speakers || self.last.epoch != v.epoch {
                self.dots.fill(s.dots);
            } else {
                self.dots.rotate_left(1);
                self.dots[3] = s.dots;
            }
        }
        // The input lock clears before the last part of the scan strip leaves.
        // Keep just that strip alive. The walking controls are live again.
        if let Some(m) = game
            .map
            .as_ref()
            .filter(|m| v.page == Page::Field && !m.open && !v.field_prompt)
        {
            self.track_scan(m.scanning);
        } else {
            self.scan_exit = None;
        }
        self.trapped = v.page == Page::Field
            && game
                .map
                .as_ref()
                .is_some_and(|m| !m.open && m.keys.trapped());
        let was_defeated = self.defeated.is_some();
        let defeated = v.page == Page::Battle
            && v.choice.is_none()
            && game.battle.as_ref().is_some_and(|b| {
                b.party[0].is_some() && b.party.iter().flatten().all(|u| u.hp == 0)
            });
        if defeated {
            self.defeated.get_or_insert(now);
        } else {
            self.defeated = None;
        }
        let visible = v.choice.is_some()
            || match v.page {
                Page::Hidden => false,
                Page::List if v.compendium() => v.ready || v.confirming,
                Page::Field => game.map.is_some(),
                Page::Battle => game.battle.as_ref().is_some_and(|b| b.visible()),
                Page::Load | Page::Save => !matches!(v.mode, 10 | 11 | 21),
                Page::Camp => game
                    .camp
                    .as_ref()
                    .is_some_and(|c| (1..=6).contains(&c.state)),
                _ => true,
            };
        if visible != self.live {
            self.leaving = (!visible).then_some(now);
        }
        let row = v.choice.unwrap_or(v.row);
        let old = self.last.choice.unwrap_or(self.last.row);
        let entering = (!self.live && visible)
            || v.page != self.last.page
            || v.choice.is_some() != self.last.choice.is_some()
            || v.reading_question() != self.last.reading_question()
            || (v.mode != self.last.mode
                && matches!(v.page, Page::Camp | Page::Field | Page::List));
        if entering {
            // The stock column stays on screen while the sort list
            // opens and closes. Re-entering would fade both columns.
            let sort = v.page == Page::List
                && self.last.page == Page::List
                && ((v.sorting_stock && crate::shop::stock(self.last.mode))
                    || (self.last.sorting_stock && crate::shop::stock(v.mode)));
            // The two columns of the inheritance editor never close when
            // the active cursor moves from parent to destination or back.
            let editor = |v: crate::game::View| {
                v.page == Page::List
                    && matches!(v.mode, crate::fusion::INHERIT | crate::fusion::PARENTS)
            };
            // The bio stays on screen while the partner question opens.
            let partner_tab = |v: crate::game::View| {
                v.page == Page::List
                    && matches!(
                        v.mode,
                        crate::camp::PARTNER | crate::database::PARTNER_SKILLS
                    )
            };
            self.switching = self.live
                && ((partner_tab(v) && partner_tab(self.last))
                    || sort
                    || (editor(v) && editor(self.last))
                    || (v.page == Page::Camp && self.last.page == Page::Camp));
            self.born = now;
            self.moved = now;
            self.before = row;
        } else if old != row {
            self.before = old;
            self.moved = now;
        }
        if down && !self.held && self.live {
            self.pressed = Some(now);
        }
        self.held = down;
        if !matches!(v.page, Page::Battle | Page::Camp | Page::Units | Page::List) {
            self.bars.clear();
        } else if v.revision != self.last.revision {
            if v.page == Page::Battle {
                if let Some(b) = &game.battle {
                    for u in b.party.iter().chain(std::iter::once(&b.partner)).flatten() {
                        self.update_unit(u);
                    }
                }
            } else {
                for u in game.roster.iter().flatten() {
                    self.update_unit(u);
                }
            }
        }
        if self.defeated.is_none()
            && self.last.page == Page::Battle
            && self.leaving == Some(now)
            && was_defeated
        {
            self.leaving = None;
        }
        self.last = v;
        self.live = visible;
    }
    /// Only a gain in HP produces the cyan flash. A later MP debit
    /// by the caster must not restart it.
    pub fn recovery(&self, id: u16) -> u8 {
        let Some(start) = self.bars.get(&id).and_then(|b| b.recovered) else {
            return 0;
        };
        let age = self.now.saturating_sub(start);
        (146. * eased(age.saturating_sub(4), 4) * (1. - eased(age.saturating_sub(26), 12))) as u8
    }
    pub fn smirk_intro(&self, id: u16) -> Option<u64> {
        let bar = self.bars.get(&id)?;
        let age = self.now.saturating_sub(bar.smirking?);
        (bar.smirk_onset && age < 78).then_some(age)
    }
    // The gold light on a Smirking ally cycles every 60 vblanks.
    // Damage, command changes and boss questions do not restart it.
    pub fn smirk(&self, id: u16) -> u8 {
        let Some(start) = self.bars.get(&id).and_then(|b| b.smirking) else {
            return 0;
        };
        let age = self.now.saturating_sub(start).saturating_sub(4) % 60;
        99 - (age.abs_diff(30) * 58 / 30) as u8
    }
    // The portrait dims after MP is taken, then the light builds over ten
    // vblanks. It cuts out before the effect slot is released.
    pub fn cast_light(&self, id: u16) -> (u32, u8) {
        let Some(bar) = self.bars.get(&id) else {
            return (0, 0);
        };
        match self.now.saturating_sub(bar.start) {
            2..=8 => (0, 36),
            age @ 9..=27 => (0xfff3ca, (156. * eased(age - 8, 10)) as u8),
            _ => (0, 0),
        }
    }
    pub fn hit_progress(&self, id: u16) -> f32 {
        self.bars
            .get(&id)
            .map_or(1., |b| eased(self.now.saturating_sub(b.start), 14))
    }
    pub fn value(&self, id: u16, i: usize, actual: u16) -> f32 {
        self.bars
            .get(&id)
            .map_or(actual as f32, |b| b.at(self.now, i))
    }
    pub fn reveal(&self) -> f32 {
        let duration = match self.last.page {
            Page::List | Page::Audio | Page::Difficulty => 10,
            Page::Camp => 8,
            _ => 6,
        };
        eased(self.now - self.born + 1, duration)
    }
    // The outgoing team holds for four display ticks. The incoming
    // portraits begin four ticks into phase 47 and finish in phase 48.
    // The command strip has its own lifetime throughout the handoff.
    pub fn party_opacity(&self) -> u8 {
        let age = self.now.saturating_sub(self.phase_started);
        match self.last.mode {
            46 => 255 - (age.saturating_sub(4).min(5) * 255 / 5) as u8,
            47 => (age.saturating_sub(4).min(6) * 255 / 10) as u8,
            48 => ((age.min(4) + 6) * 255 / 10) as u8,
            _ => 255,
        }
    }
    pub fn slide(&self) -> f32 {
        eased(self.now - self.moved + 1, 6)
    }
    pub fn lift(&self, row: u8, selected: bool) -> f32 {
        if selected && self.before == row {
            1.
        } else if selected {
            self.slide()
        } else if self.before == row {
            1. - self.slide()
        } else {
            0.
        }
    }
    pub fn steady(&self) -> bool {
        self.slide() == 1.
            && self.flash() == 0.
            && self
                .hits
                .iter()
                .all(|a| a.iter().flatten().all(Option::is_none))
            && self
                .bars
                .values()
                .all(|bar| bar.source == bar.target || self.now.saturating_sub(bar.start) >= 15)
    }
    pub fn pulse(&self) -> f32 {
        let v = ((self.now - self.moved) % 48) as f32 * std::f32::consts::TAU / 48.;
        0.5 + 0.5 * v.cos()
    }
    pub(super) fn show_incoming(&self) -> bool {
        self.summon_ready.is_some_and(|t| self.now >= t)
    }
    pub fn status_phase(&self) -> u64 {
        self.now.saturating_sub(self.born)
    }
    pub fn flash(&self) -> f32 {
        self.pressed.map_or(0., |t| 1. - eased(self.now - t, 7))
    }
    fn track_scan(&mut self, scan: Option<(u8, bool)>) {
        self.scan_exit = match scan {
            Some((_, false)) => None,
            Some((phase, true)) => Some((self.scan_exit.map_or(self.now, |(t, _)| t), phase)),
            None => self
                .scan_exit
                .filter(|&(t, _)| self.now.saturating_sub(t) < 20),
        };
    }
    pub fn scan_band(&self, scan: Option<(u8, bool)>, width: i32) -> Option<(u8, i32)> {
        // The final guest band holds for four vblanks, then moves 20 of
        // the lower display's 320 pixels left per vblank.
        if let Some((start, phase)) = self.scan_exit {
            let elapsed = self.now.saturating_sub(start).saturating_sub(4).min(16);
            Some((phase, width * elapsed as i32 / 16))
        } else {
            scan.map(|(phase, _)| (phase, 0))
        }
    }
    pub fn redraw(&self) -> u64 {
        // The title strip only animates its brush width and confirmation colour.
        // Entry and exit transforms are applied by the compositor.
        if self.last.page == Page::Title && self.last.choice.is_none() {
            let margin = (6. + 10. * self.lift(self.last.row, true)) as u64;
            return margin * 2 + u64::from(self.flash() > 0.5);
        }
        if self.live
            && (self.scan_exit.is_some()
                || self.trapped
                || self.last.choice.is_some()
                || !matches!(self.last.page, Page::Field | Page::Hidden))
        {
            self.now
        } else {
            u64::from(self.banner)
        }
    }
    pub fn exiting(&self) -> bool {
        self.leaving
            .is_some_and(|t| self.now - t < Self::EXIT_TICKS)
    }
    pub fn transform(&self) -> (f32, f32) {
        if let Some(t) = self.defeated {
            return (1. - eased((self.now - t).saturating_sub(190), 72), 0.);
        }
        if let Some(t) = self.leaving {
            let p = eased(self.now - t + 1, Self::EXIT_TICKS);
            return (1. - p, p * 15.);
        }
        if self.relic_fade > 0 {
            return (1. - eased(self.relic_fade.into(), 12), 0.);
        }
        if self.last.page == Page::Field && self.last.choice.is_none() && self.sign_fade > 0 {
            return (1. - 0.78 * eased(self.sign_fade.into(), 12), 0.);
        }
        if self.switching
            || (self.last.page == Page::Field && self.last.mode == 0 && self.last.choice.is_none())
        {
            return (1., 0.);
        }
        let p = self.reveal();
        (
            0.15 + 0.85 * p,
            (1. - p)
                * if self.last.page == Page::Camp {
                    28.
                } else {
                    16.
                },
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compendium_retires_before_mido_and_rejects_stale_clicks() {
        let mut motion = Motion::default();
        let mut game = Game::default();
        game.view = View {
            page: Page::List,
            mode: crate::fusion::BOOK,
            ready: true,
            count: 10,
            ..Default::default()
        };
        motion.tick(&game, 1, false);
        let point = (110., 180.);
        assert!(matches!(
            crate::controls::hit_test(game.view, point),
            Some(crate::controls::Intent::Row(0))
        ));
        game.view.ready = false;
        motion.tick(&game, 21, false);
        assert!(motion.exiting());
        assert!(crate::controls::hit_test(game.view, point).is_none());
        motion.tick(&game, 27, false);
        assert!(!motion.exiting() && !motion.live);
        assert_eq!(motion.transform().0, 0.);
        game.view.confirming = true;
        motion.tick(&game, 28, false);
        assert!(motion.live && !motion.exiting());
    }

    #[test]
    fn inheritance_focus_does_not_replay_entry_animation() {
        let mut m = Motion::default();
        let mut game = Game::default();
        game.view.page = Page::List;
        game.view.mode = crate::fusion::INHERIT;
        m.tick(&game, 10, false);
        for (now, mode) in [(48, crate::fusion::PARENTS), (86, crate::fusion::INHERIT)] {
            game.view.mode = mode;
            m.tick(&game, now, false);
            assert_eq!(m.transform(), (1., 0.));
        }
    }
    #[test]
    fn first_summon_continues_the_departing_stock_pose() {
        let mut m = Motion::default();
        let mut game = Game::default();
        game.view.page = Page::Units;
        game.view.swap_sheet = true;
        game.view.stock_source = Some(4);
        game.unit_source = Some(4);
        m.tick(&game, 22, false);
        m.tick(&game, 23, false);
        game.roster.resize_with(4, || None);
        game.view.row = 1;
        for tick in 24..28 {
            m.tick(&game, tick, false);
            assert!(!m.show_incoming());
        }
        m.tick(&game, 28, false);
        assert!(m.show_incoming());
    }
    #[test]
    fn summon_preview_waits_for_the_outgoing_portrait_only_once() {
        let mut m = Motion::default();
        let mut game = Game::default();
        game.view.page = Page::Units;
        game.view.swap_sheet = true;
        game.view.row = 1;
        game.roster.resize_with(4, || None);
        game.unit_source = Some(7);
        for t in 50..56 {
            m.tick(&game, t, false);
            assert!(!m.show_incoming());
        }
        m.tick(&game, 56, false);
        assert!(m.show_incoming());
        game.view.row = 2;
        m.tick(&game, 60, false);
        assert!(m.show_incoming());
        game.unit_source = None;
        m.tick(&game, 61, false);
        assert!(!m.show_incoming());
        game.unit_source = Some(4);
        m.tick(&game, 62, false);
        assert!(!m.show_incoming());
    }
    #[test]
    fn a_sign_only_changes_opacity_and_never_dims_mapper() {
        let mut m = Motion::default();
        m.last.page = Page::Field;
        for tick in 1..=40 {
            m.sign_fade = sign_fade(m.sign_fade, true, tick <= 24);
            let (alpha, dy) = m.transform();
            assert_eq!(dy, 0.);
            if tick >= 3 && tick <= 24 {
                assert!(alpha < 0.25 && alpha > 0.2);
            }
            if tick >= 36 {
                assert_eq!(alpha, 1.);
            }
        }
        assert_eq!(sign_fade(12, false, true), 0);
    }
    #[test]
    fn leaving_effects_waits_for_the_last_visible_row_only() {
        let mut m = Motion::default();
        let mut game = Game::default();
        game.view.page = Page::Battle;
        game.view.mode = 2;
        m.tick(&game, 10, false);
        game.view.mode = 1;
        for t in 11..23 {
            m.tick(&game, t, false);
            assert!(m.closing_effects());
        }
        m.tick(&game, 23, false);
        assert!(!m.closing_effects());
        game.view.mode = 2;
        m.tick(&game, 31, false);
        game.view.mode = 1;
        m.tick(&game, 32, false);
        game.view.mode = 8;
        m.tick(&game, 33, false);
        assert!(!m.closing_effects());
    }
    #[test]
    fn both_team_changes_fade_the_party_without_dismissing_the_controls() {
        let mut game = Game::default();
        game.view.page = Page::Battle;
        let mut m = Motion::default();
        for start in [14021, 16107] {
            for (t, mode, alpha) in [
                (0, 46, 255),
                (4, 46, 255),
                (8, 46, 51),
                (10, 47, 0),
                (14, 47, 0),
                (16, 47, 51),
                (20, 48, 153),
                (23, 48, 229),
                (24, 14, 255),
            ] {
                game.view.mode = mode;
                game.battle = Some(crate::battle::Battle {
                    mode,
                    party: [Some(Unit::default()), None, None, None],
                    ..Default::default()
                });
                m.tick(&game, start + t, false);
                assert_eq!(m.party_opacity(), alpha);
                assert!(m.live && !m.exiting());
            }
        }
    }
    #[test]
    fn scan_strip_finishes_after_the_controller_unlocks() {
        let mut m = Motion::default();
        for (age, offset) in [(0, 0), (4, 0), (6, 40), (10, 120), (16, 240), (18, 280)] {
            m.now = 100 + age;
            let state = (age < 16).then_some((3, true));
            m.track_scan(state);
            assert_eq!(m.scan_band(state, 320), Some((3, offset)));
        }
        m.now = 120;
        m.track_scan(None);
        assert_eq!(m.scan_band(None, 320), None);
        m.track_scan(Some((1, true)));
        m.track_scan(Some((2, false)));
        assert_eq!(m.scan_band(Some((2, false)), 320), Some((2, 0)));
    }

    #[test]
    fn second_heal_flashes_only_the_injured_member() {
        let mut m = Motion::default();
        let mut caster = Unit {
            id: 4,
            hp: 232,
            mp: 73,
            ..Unit::default()
        };
        let mut hero = Unit {
            hp: 291,
            ..Unit::default()
        };
        m.update_unit(&caster);
        m.update_unit(&hero);
        m.now = 10;
        caster.hp = 268;
        hero.hp = 419;
        m.update_unit(&caster);
        m.update_unit(&hero);
        m.now = 29;
        caster.mp = 49;
        m.update_unit(&caster);
        assert_eq!(m.recovery(4), m.recovery(0));
        assert!(m.recovery(4) > 0);
        m.now = 180;
        caster.mp = 25;
        hero.hp = 420;
        m.update_unit(&caster);
        m.update_unit(&hero);
        m.now = 200;
        assert_eq!(m.recovery(4), 0);
        assert!(m.recovery(0) > 0);
    }
    #[test]
    fn smirk_pulse_follows_the_member_until_the_status_clears() {
        let mut m = Motion::default();
        let mut u = Unit {
            id: 2,
            hp: 255,
            ailments: 0x10,
            ..Unit::default()
        };
        m.now = 52472;
        m.update_unit(&u);
        m.now = 55356;
        assert_eq!(m.smirk(2), 41);
        m.now += 15;
        u.hp -= 30;
        m.update_unit(&u);
        assert_eq!(m.smirk(2), 70);
        m.now += 15;
        assert_eq!(m.smirk(2), 99);
        assert_eq!(m.smirk(1), 0);
        m.now += 60;
        assert_eq!(m.smirk(2), 99);
        u.ailments = 0x20;
        m.update_unit(&u);
        assert_eq!(m.smirk(2), 0);
    }
    #[test]
    fn smirk_intro_requires_a_new_status_and_tracks_each_ally() {
        let mut m = Motion::default();
        let mut a = Unit {
            id: 1,
            hp: 360,
            ailments: 0x10,
            ..Unit::default()
        };
        m.update_unit(&a);
        assert_eq!(m.smirk_intro(1), None);
        a.ailments = 0;
        for id in [1, 3] {
            a.id = id;
            m.update_unit(&a);
            a.ailments = 0x10;
            m.update_unit(&a);
            a.ailments = 0;
        }
        m.now = 41;
        assert_eq!(m.smirk_intro(1), Some(41));
        a.hp -= 5;
        a.ailments = 0x10;
        m.update_unit(&a);
        assert_eq!(m.smirk_intro(3), Some(41));
        a.ailments = 0;
        m.update_unit(&a);
        assert_eq!(m.smirk_intro(3), None);
        m.now = 78;
        assert_eq!(m.smirk_intro(1), None);
        assert_ne!(m.smirk(1), 0);
    }
    #[test]
    fn damage_is_smooth_and_converges() {
        let b = Bar {
            source: [121., 29.],
            target: [125., 24.],
            start: 9,
            recovered: None,
            smirking: None,
            smirk_onset: false,
        };
        assert_eq!(b.at(9, 0), 121.);
        assert!((24.0..29.0).contains(&b.at(17, 1)));
        assert_eq!((b.at(24, 0), b.at(24, 1)), (125., 24.));
    }
    #[test]
    fn title_cache_tracks_brush_and_flash_independently_of_transform() {
        let mut a = Motion::default();
        let mut g = Game::default();
        g.view.page = Page::Title;
        a.tick(&g, 10, false);
        let stable = a.redraw();
        a.tick(&g, 12, false);
        assert_eq!(a.redraw(), stable);
        a.tick(&g, 13, true);
        assert_ne!(a.redraw(), stable);
        a.tick(&g, 21, false);
        assert_eq!(a.redraw(), stable);
        g.view.row = 1;
        a.tick(&g, 22, false);
        assert_ne!(a.redraw(), stable);
        a.tick(&g, 42, false);
        assert_eq!(a.redraw(), stable);
    }

    #[test]
    fn auxiliary_hints_ignore_motion_and_return_on_request() {
        let mut game = Game::default();
        game.view.page = Page::Battle;
        game.view.mode = 8;
        let mut m = Motion::default();
        m.tick(&game, 100, false);
        assert_eq!(m.hint_alpha(), 255);
        game.view.row = 1;
        game.view.partner_line = true;
        m.tick(&game, 180, false);
        assert!((120..=135).contains(&m.hint_alpha()));
        m.tick(&game, 195, false);
        assert_eq!(m.hint_alpha(), 0);
        m.request_hints(true);
        m.tick(&game, 196, false);
        assert_eq!(m.hint_alpha(), 255);
        m.request_hints(false);
        m.tick(&game, 276, false);
        assert!(!m.inspecting());
        assert!((120..=135).contains(&m.hint_alpha()));
        m.tick(&game, 300, false);
        assert_eq!(m.hint_alpha(), 0);
        game.view.shortcuts = 5;
        m.tick(&game, 301, false);
        assert_eq!(m.hint_alpha(), 255);
    }
    #[test]
    fn static_field_has_no_repaint_clock() {
        let mut a = Motion::default();
        let mut g = Game::default();
        g.view.page = Page::Title;
        a.tick(&g, 60, false);
        let start = a.transform().0;
        a.tick(&g, 65, true);
        assert!(start < a.transform().0 && a.flash() > 0.);
        g.view.page = Page::Hidden;
        a.tick(&g, 70, false);
        assert!(a.exiting());
        a.tick(&g, 77, false);
        assert!(!a.exiting());
        assert_eq!(a.redraw(), 0);
    }
}
