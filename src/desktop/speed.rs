//! Only change host deadlines. Keep one HID poll, one guest VBlank and
//! the original PCM generation for every tick, even between presentations.
use super::{Axis, Event, Key, STEP};
use crate::preferences::Preferences;
use sdl3::{
    pixels::Color,
    render::{FRect, WindowCanvas},
};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Speed {
    shift: bool,
    trigger: bool,
    blocked: bool,
    active: bool,
    phase: u8,
    owed: bool,
    last_picture: Option<Instant>,
    tenths: u8,
}

impl Speed {
    pub fn input(&mut self, event: &Event, prefs: &Preferences) {
        let pressed = match event {
            Event::KeyDown {
                scancode: Some(Key::LShift),
                repeat: false,
                ..
            } => !std::mem::replace(&mut self.shift, true),
            Event::KeyUp {
                scancode: Some(Key::LShift),
                ..
            } => {
                self.shift = false;
                false
            }
            Event::GamepadAxisMotion {
                axis: Axis::TriggerRight,
                value,
                ..
            } if prefs.speed_trigger => {
                // The two thresholds keep a half-pressed trigger from
                // repeatedly toggling when its reading fluctuates.
                if self.blocked {
                    self.blocked = *value >= 13107;
                    return;
                }
                if *value > 19660 {
                    !std::mem::replace(&mut self.trigger, true)
                } else {
                    if *value < 13107 {
                        self.trigger = false;
                    }
                    false
                }
            }
            _ => return,
        };
        if prefs.speed_toggle {
            self.active ^= pressed;
        } else {
            self.active = self.shift || self.trigger;
        }
    }

    // A held analog trigger can keep sending motion after L3 resumes.
    pub fn block_trigger(&mut self, down: bool) {
        self.blocked = down;
    }

    pub fn cancel(&mut self) {
        self.active = false;
        self.shift = false;
        self.trigger = false;
        self.blocked = false;
    }

    pub fn update(&mut self, prefs: &Preferences) -> bool {
        let next = if self.active { prefs.speed_tenths } else { 10 };
        if self.rate() == next {
            return false;
        }
        self.tenths = next;
        self.phase = 0;
        self.owed = false;
        self.last_picture = None;
        true
    }

    fn rate(&self) -> u8 {
        self.tenths.max(10)
    }
    pub fn boosted(&self) -> bool {
        self.rate() > 10
    }
    pub fn ratio(&self) -> f32 {
        self.rate() as f32 / 10.
    }
    pub fn step(&self) -> Duration {
        STEP * 10 / self.rate() as u32
    }

    // Cap display work at the normal refresh rate. A fractional ratio
    // alternates one and two ticks per picture without rounding the rate.
    pub fn draw(&mut self, deadline: Instant, required: bool) -> bool {
        self.draw_at(Instant::now(), deadline, required)
    }

    fn draw_at(&mut self, now: Instant, deadline: Instant, required: bool) -> bool {
        // A 30 Hz scene alternates heavy and light ticks. Carry a late picture
        // to the next tick, or 2x can stay locked to the heavy one.
        let due = self.advance() || self.owed;
        // When GPU work falls behind, prefer fresh input and audio over
        // already late pictures. Always request a picture after 50 ms.
        if !required
            && self
                .last_picture
                .is_some_and(|last| now.duration_since(last) < STEP * 3)
            && (!due || now.saturating_duration_since(deadline) > self.step())
        {
            self.owed = due;
            return false;
        }
        self.owed = false;
        self.last_picture = Some(now);
        true
    }

    fn advance(&mut self) -> bool {
        let show = self.phase < 10;
        self.phase = (self.phase + 10) % self.rate();
        show
    }

    pub fn indicator(&self, canvas: &mut WindowCanvas, height: u32) -> crate::Result<()> {
        let scale = (height as f32 / 420.).round().max(1.);
        let label = match self.rate() {
            15 => ">> 1.5x",
            20 => ">> 2x",
            30 => ">> 3x",
            _ => return Ok(()),
        };
        canvas.set_scale(scale, scale)?;
        canvas.set_draw_color(Color::RGB(6, 24, 31));
        canvas.fill_rect(FRect::new(4., 4., 8. * label.len() as f32 + 8., 14.))?;
        canvas.set_draw_color(Color::RGB(133, 235, 250));
        canvas.draw_debug_text(label, (8., 7.))?;
        canvas.set_scale(1., 1.)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        preferences::{Direction::*, Menu, Page},
        Result,
    };
    use std::{fs, path::PathBuf, time::Instant};

    fn key(k: Key, down: bool) -> Event {
        use sdl3::keyboard::{Keycode, Mod};
        let keycode = Keycode::from_scancode(k, Mod::empty(), true);
        if down {
            Event::KeyDown {
                timestamp: 0,
                window_id: 0,
                keycode,
                scancode: Some(k),
                keymod: Mod::empty(),
                repeat: false,
                which: 0,
                raw: 0,
            }
        } else {
            Event::KeyUp {
                timestamp: 0,
                window_id: 0,
                keycode,
                scancode: Some(k),
                keymod: Mod::empty(),
                repeat: false,
                which: 0,
                raw: 0,
            }
        }
    }

    #[test]
    fn controller_explains_the_live_binding_and_activation() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut menu = Menu::new(Default::default(), dir.path().into());
        menu.toggle();
        menu.action(Up);
        menu.action(Accept);
        assert_eq!(menu.rows()[1].0, crate::i18n::SPEED_MODE);
        assert_eq!(menu.speed_hint(), crate::i18n::SPEED_HINT);
        menu.pad_prompts = true;
        assert_eq!(menu.speed_hint(), crate::i18n::TRIGGER_OFF);
        menu.action(Up);
        menu.action(Right);
        assert_eq!(menu.speed_hint(), crate::i18n::TRIGGER_HOLD);
        menu.action(Up);
        menu.action(Accept);
        assert_eq!(menu.speed_hint(), crate::i18n::TRIGGER_TOGGLE);
        Ok(())
    }

    #[test]
    fn late_heavy_ticks_hand_their_picture_to_the_light_ones() {
        for heavy in [0, 1] {
            let mut speed = Speed {
                tenths: 20,
                ..Speed::default()
            };
            let start = Instant::now();
            assert!(speed.draw_at(start, start, false));
            let step = speed.step();
            let shown: Vec<_> = (1..=21)
                .filter(|&tick| {
                    let now = start + step * tick;
                    let deadline = if tick % 2 == heavy { now - STEP } else { now };
                    speed.draw_at(now, deadline, false)
                })
                .collect();
            assert_eq!(shown, (2 + (1 - heavy)..=21).step_by(2).collect::<Vec<_>>());
        }
    }

    #[test]
    fn a_required_frame_pays_the_debt_and_changing_speed_clears_it() {
        let mut speed = Speed {
            tenths: 30,
            ..Speed::default()
        };
        let t = Instant::now();
        assert!(speed.draw_at(t, t, false));
        for tick in 1..=3 {
            assert!(!speed.draw_at(t + speed.step() * tick, t, false));
        }
        assert!(speed.owed);
        assert!(speed.draw_at(t + speed.step() * 4, t, true));
        assert!(!speed.draw_at(t + speed.step() * 5, t + STEP * 2, false));
        assert!(!speed.draw_at(t + STEP * 2, t, false));
        assert!(speed.owed);
        assert!(speed.update(&Preferences::default()));
        assert!(!speed.owed);
        assert!(speed.draw_at(t + STEP * 3, t, false));
    }

    #[test]
    fn menu_persists_controls_but_never_an_active_boost() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut m = Menu::new(Default::default(), dir.path().into());
        m.toggle();
        m.action(Up);
        m.action(Accept);
        assert_eq!(m.page, Page::Speed);
        let mut speed = Speed::default();
        for n in [30, 15, 20] {
            m.action(Right);
            assert_eq!(m.prefs.speed_tenths, n);
            speed.input(&key(Key::LShift, true), &m.prefs);
            assert!(speed.update(&m.prefs));
            assert_eq!((0..n).filter(|_| speed.advance()).count(), 10);
            assert!((STEP * 10).abs_diff(speed.step() * u32::from(n)) < Duration::from_nanos(30));
            speed.input(&key(Key::LShift, false), &m.prefs);
            assert!(speed.update(&m.prefs));
            assert_eq!(speed.step(), STEP);
        }
        m.action(Left);
        m.action(Down);
        m.action(Accept);
        m.action(Down);
        m.action(Accept);
        m.toggle();
        let p = Preferences::load(dir.path())?;
        assert_eq!(p.speed_tenths, 15);
        assert!(p.speed_toggle && p.speed_trigger && p.interpolation);
        for (down, boost) in [(true, true), (true, true), (false, true), (true, false)] {
            speed.input(&key(Key::LShift, down), &p);
            speed.update(&p);
            assert_eq!(speed.boosted(), boost);
        }
        speed.cancel();
        assert_eq!(Speed::default().step(), STEP);
        Ok(())
    }

    /// Compare the same live SDL inputs from boot through a write to SD
    /// slot 2. Measure guest ticks per second independently of presents.
    #[test]
    #[ignore = "requires DAGDA_TEST_GAME, DAGDA_TEST_DONOR, DAGDA_TEST_G2_USER, SDL video and audio"]
    fn timed_save_cycle() -> Result<()> {
        let seed = PathBuf::from(crate::developer_env("TEST_G2_USER").ok_or("Missing seed")?);
        let run = |accelerate: bool| -> Result<_> {
            let dir = tempfile::tempdir()?;
            let mut options = super::super::guest_test_options(&dir, &seed)?;
            options.prefs.jp_donor = None;
            options.interpolate = true;
            options.prefs.interpolation = true;
            options.clock = Some(4000000000000);
            options.frames = Some(3400);
            let mut mark = Instant::now();
            let mut last = 0;
            let mut target = 10;
            let mut samples = 0;
            let mut available = 0;
            let mut presented = 0;
            let mut met = true;
            crate::run_with(options, |frame, host, _, _| {
                let queue = host._sdl.event()?;
                if (101..=1214).contains(&frame) && (frame - 101) % 53 == 0
                    || matches!(frame, 1651 | 1801)
                    || (2291..3331).contains(&frame) && (frame - 2291) % 200 == 0
                {
                    queue.push_event(key(Key::Return, true))?;
                }
                for (tick, k) in [(1401, Key::Tab), (1551, Key::Left), (1951, Key::Down)] {
                    if frame == tick {
                        queue.push_event(key(k, true))?;
                    }
                }
                if frame > last + 40 && last != 0 {
                    let stream = host.sound.as_ref().ok_or("Missing audio device")?;
                    let ratio =
                        unsafe { sdl3::sys::audio::SDL_GetAudioStreamFrequencyRatio(stream.raw()) };
                    assert!((ratio - target as f32 / 10.).abs() < 0.04);
                    available += u64::from(stream.available_bytes()? > 0);
                }
                if let Some((_, rate)) = [(201, 15), (801, 20), (1401, 30), (2801, 10), (3400, 10)]
                    .into_iter()
                    .find(|(t, _)| *t == frame)
                {
                    if last > 0 {
                        let ticks = frame - last;
                        let seconds = mark.elapsed().as_secs_f64();
                        let measured = ticks as f64 * STEP.as_secs_f64() / seconds;
                        println!("ticks={ticks} seconds={seconds:.3} target={:.1} measured={measured:.3} pcm={} playable_ticks={available} refills={} dropped={}",target as f32/10.,host.audio_frames-samples,host.playback.starved,host.playback.discarded);
                        println!("pictures={}", host.presented - presented);
                        met &= (measured / (target as f64 / 10.) - 1.).abs() < 0.08;
                        assert!(available > ticks * 8 / 10);
                        assert!(host.audio_frames - samples > ticks * 510);
                    }
                    last = frame;
                    samples = host.audio_frames;
                    presented = host.presented;
                    available = 0;
                    mark = Instant::now();
                    if accelerate {
                        if frame == 201 {
                            queue.push_event(key(Key::LShift, true))?;
                        }
                        if frame == 2801 {
                            queue.push_event(key(Key::LShift, false))?;
                        }
                        if rate > 10 {
                            host.menu.prefs.speed_tenths = rate;
                        }
                        target = rate;
                    }
                }
                Ok(())
            })?;
            assert!(dir
                .path()
                .join("user")
                .join(crate::saves::slot_file(1))
                .is_file());
            Ok((dir, met))
        };
        let (fast, fast_met) = run(true)?;
        let (normal, normal_met) = run(false)?;
        let trace = |dir: &tempfile::TempDir| -> Result<_> {
            let mut rows = Vec::new();
            for line in fs::read_to_string(dir.path().join("state.jsonl"))?.lines() {
                let mut row: serde_json::Value = serde_json::from_str(line)?;
                row.as_object_mut().unwrap().remove("between");
                rows.push(row);
            }
            Ok(rows)
        };
        assert!(trace(&fast)? == trace(&normal)?, "guest state diverged");
        assert!(
            fs::read(fast.path().join("audio.tsv"))? == fs::read(normal.path().join("audio.tsv"))?,
            "PCM diverged"
        );
        let a = crate::saves::backup(fast.path())?.unwrap();
        let b = crate::saves::backup(normal.path())?.unwrap();
        assert_eq!(a.split_once('-').unwrap().1, b.split_once('-').unwrap().1);
        println!("identical_user={a}");
        assert!(fast_met && normal_met, "Missed the requested pace");
        Ok(())
    }
}
