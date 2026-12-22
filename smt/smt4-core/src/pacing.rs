//! Timing on the guest, SDL audio and display clocks.
//! The frontend chooses the reserve floor and interpolation policy.
use crate::Result;
use sdl3::{audio::AudioStreamOwner, render::WindowCanvas};
use std::time::{Duration, Instant};
use zakuro_core::{kernel::thread::CPU_CLOCK_HZ, AUDIO_SAMPLE_RATE, CYCLES_PER_FRAME};

// Keep the guest tick rate independent of display and audio device clocks.
pub const STEP: Duration = Duration::from_nanos(CYCLES_PER_FRAME * 1_000_000_000 / CPU_CLOCK_HZ);
pub const STEREO_BYTES: usize = std::mem::size_of::<[i16; 2]>();
// Four refreshes cover a slow present and a device callback. SDL reports
// queued input in source bytes and available output in device bytes.
pub const PREBUFFER: usize = (AUDIO_SAMPLE_RATE * 0.064) as usize;
pub const MAX_BUFFER: usize = (AUDIO_SAMPLE_RATE * 0.14) as usize;

// The SDL device reports frames at its output rate. The stream's
// queue, on the other hand, is measured in guest stereo frames.
pub fn callback_frames(hz: i32, frames: i32) -> usize {
    if hz <= 0 || frames <= 0 {
        return 0;
    }
    (AUDIO_SAMPLE_RATE as f64 * f64::from(frames) / f64::from(hz)).ceil() as usize
}

pub fn set_frequency(stream: &AudioStreamOwner, ratio: f32) -> Result<()> {
    // SDL synchronizes with its device thread. The owner outlives this call.
    if !unsafe { sdl3::sys::audio::SDL_SetAudioStreamFrequencyRatio(stream.raw(), ratio) } {
        return Err(sdl3::get_error().into());
    }
    Ok(())
}

#[derive(Default)]
pub struct Playback {
    pub playing: bool,
    pub starved: u64,
    pub discarded: u64,
    pub skipped: u64,
    consecutive: u8,
    pub started: Option<Instant>,
    pub work: Duration,
    pub measured: (u128, u128),
    pub films: u64,
    pub movie: bool,
    pub lead: Duration,
    pub navigating: u8,
    pub reserve: Option<Duration>,
    pub low: bool,
    adjustment: f32,
    drift: f32,
    pub callback_frames: usize,
    pub available: i32,
    pub ratio_ppm: i32,
}

impl Playback {
    pub fn suspend(&mut self) {
        // Keep cumulative counters and device format across a host pause.
        self.playing = false;
        self.reset_clock();
        self.consecutive = 0;
    }

    pub fn reset_clock(&mut self) {
        self.adjustment = 0.;
        self.drift = 0.;
        self.ratio_ppm = 0;
        self.work = Duration::ZERO;
        self.lead = Duration::ZERO;
        self.navigating = 0;
        self.reserve = None;
        self.started = None;
        self.low = false;
    }
    // Three callback periods cover a two-refresh present stall even if
    // the first callback is already due. Bound extra latency on devices
    // requesting unusually large blocks.
    pub fn target(&self) -> usize {
        self.callback_frames
            .saturating_mul(3)
            .clamp(PREBUFFER, (AUDIO_SAMPLE_RATE * 0.080) as usize)
    }

    // Device and guest clocks run independently. Smooth over callback-sized
    // steps in the queue and limit the resampler correction to one percent.
    pub fn ratio(&mut self, queued: usize) -> f32 {
        // Measure before appending the next tick. Maintain the same reserve
        // we required at startup, including room for a device callback while
        // a new scene is being prepared.
        let error = (queued as f32 - self.target() as f32) / AUDIO_SAMPLE_RATE as f32;
        self.adjustment += (error - self.adjustment) / 32.;
        self.adjustment = self.adjustment.clamp(-0.01, 0.01);
        // A proportional correction alone consumes part of the reserve
        // permanently on a fast device. Learn its steady clock offset over
        // several seconds. Stop integrating while the output is saturated.
        let correction = self.adjustment + self.drift;
        if correction.abs() < 0.01 || self.adjustment * correction < 0. {
            self.drift = (self.drift + self.adjustment / 120.).clamp(-0.01, 0.01);
        }
        1. + (self.adjustment + self.drift).clamp(-0.01, 0.01)
    }
    // Measure time through the actual present, excluding sleep, diagnostic
    // captures and disk writes. The game alternates heavy and light frames,
    // so a late start alone does not imply that the host cannot keep up.
    pub fn observe(&mut self, elapsed: Duration) {
        self.work = (self.work * 7 + elapsed.min(STEP * 2)) / 8;
    }
    // Keep a decaying peak across heavy/light pairs. Leave room for input
    // and wakeup jitter without always sampling controls a full tick early.
    pub fn prepare(&mut self, work: Duration) {
        self.lead = self
            .lead
            .saturating_sub(Duration::from_micros(50))
            .max(work + Duration::from_millis(2))
            .clamp(Duration::from_millis(5), STEP);
    }
    // Bound the gap between presentations. Input, simulation and audio
    // advance on every tick even when a picture is already out of date.
    pub fn draw(&mut self, late: Duration, required: bool) -> bool {
        let budget = if self.low { STEP / 2 } else { STEP };
        if !required && self.work >= STEP * 19 / 20 && late >= budget && self.consecutive < 2 {
            self.skipped += 1;
            self.consecutive += 1;
            return false;
        }
        self.consecutive = 0;
        true
    }
}

fn near_native(hz: f32) -> bool {
    let ratio = f64::from(hz) * STEP.as_secs_f64();
    (1.0..=1.005).contains(&ratio)
}

// A 120 Hz screen can sample the same trajectory every other
// refresh. Leave displays without an integral cadence on guest time.
fn presentation_rate(hz: f32) -> Option<f32> {
    (1..=6)
        .map(|n| hz / n as f32)
        .find(|&rate| near_native(rate))
}

// Phase the first few submits while the display is still blank. Later
// corrections need several agreeing timestamps. A single late picture
// must not move the game clock or provoke an abrupt second adjustment.
#[cfg(target_os = "linux")]
#[derive(Default)]
pub struct Scanout {
    pub target_us: i64,
    observed: u8,
    direction: i8,
}

#[cfg(target_os = "linux")]
impl Scanout {
    pub fn align(&mut self, deadline: &mut Instant, lag: i64, startup: bool) {
        // Zero means no feedback, including a system SDL without the hook.
        // A five-image FIFO can stay four refreshes behind after a
        // window reconfiguration. Keep tracking a sustained backlog.
        if !(500..=100_000).contains(&lag) {
            return;
        }
        let error = lag - self.target_us;
        self.observed = self.observed.saturating_add(1);
        let shift = if self.observed == 4 && startup {
            log::debug!("display phase {lag} us target {}", self.target_us);
            error.unsigned_abs().min(12000)
        } else if self.observed >= 12 {
            let sign = error.signum() as i8;
            if error.abs() < 1000 || self.direction * sign < 0 {
                self.direction = 0;
                return;
            }
            self.direction = (self.direction + sign).clamp(-6, 6);
            if self.direction.abs() < 6 {
                return;
            }
            180
        } else {
            return;
        };
        if error > 0 {
            *deadline += Duration::from_micros(shift);
        } else {
            *deadline -= Duration::from_micros(shift);
        }
    }
}

// At display cadence the GPU normally renders the guest endpoint plus
// two phase-shifted poses. Under sustained load, use its ordinary midpoint
// and the endpoint as the two pictures. Keep the drift correction sample
// armed on both paths, including the grace period across a scene change.
#[derive(Default)]
pub struct SampleBudget {
    forced: Option<bool>,
    ramp: bool,
    first: Option<Duration>,
    warm: u8,
    hold: u8,
    midpoint: bool,
}

impl SampleBudget {
    pub fn midpoint(&self) -> bool {
        self.midpoint
    }
    pub fn discard_pair(&mut self) {
        self.first = None;
    }
    pub fn observe(&mut self, work: Duration) {
        self.hold = self.hold.saturating_sub(1);
        let Some(previous) = self.first.take() else {
            self.first = Some(work);
            return;
        };
        // Two distinct heavy/light pairs close to the budget in ten ticks.
        // Ignore isolated compilation stalls. Avoid oscillating as soon as
        // removing the extra pass makes the spell animation cheaper.
        if previous + work >= STEP * 7 / 4 {
            if self.warm != 0 || self.hold != 0 {
                self.hold = 144;
            }
            self.warm = 4;
        } else {
            self.warm = self.warm.saturating_sub(1);
        }
    }

    fn phase(&mut self, phase: Option<f32>, pending: u8) -> Option<f32> {
        self.midpoint = phase.is_some() && pending == 0 && self.forced.unwrap_or(self.hold != 0);
        phase.filter(|_| !self.midpoint)
    }
}

// Account for the difference between emulated VBlank and physical
// refresh in time, never by advancing the game or its audio faster.
#[derive(Default)]
pub struct Cadence {
    pub budget: SampleBudget,
    pub period: Option<Duration>,
    pub phase: Duration,
    pub pending: u8,
    pub recovery: Duration,
    #[cfg(target_os = "linux")]
    pub scanout: Scanout,
}

impl Cadence {
    pub fn new(hz: f32) -> Self {
        let period = Duration::from_secs_f64(1. / f64::from(hz)).min(STEP);
        Self {
            period: Some(period),
            phase: period / 2,
            ..Self::default()
        }
    }

    pub fn sampling(&mut self, requested: Option<&std::ffi::OsStr>, deck_default: bool) {
        // Only live Deck play on a supported display gets a different default.
        // Preserve the old fallback for explicit, unrecognised overrides.
        let mode = match requested {
            Some(s) => s.to_str().unwrap_or_default(),
            None if deck_default && self.period.is_some() => "ramp",
            None => "phased",
        };
        (self.budget.forced, self.budget.ramp) = match mode {
            "ramp" => (Some(true), true),
            "midpoint" => (Some(true), false),
            "adaptive" => (None, false),
            _ => (Some(false), false),
        };
    }

    pub fn sample_phase(&mut self) -> Option<f32> {
        let period = self.period?;
        let normal = self.phase.as_secs_f32() / period.as_secs_f32();
        if self.budget.ramp && self.pending == 0 {
            // Midpoint pairs end on the unshifted endpoint. A correction
            // pair starts one tick earlier. Spread that shift over twelve
            // two-tick draws before the extra refresh becomes due.
            let span = (STEP - period) * 24;
            let remaining = period.saturating_sub(self.phase);
            if remaining < span {
                self.budget.midpoint = false;
                return Some(1. - remaining.as_secs_f32() / span.as_secs_f32());
            }
        }
        self.budget.phase(Some(normal), self.pending)
    }

    pub fn request(&mut self) -> bool {
        if self.pending == 0 && self.period.is_some_and(|period| self.phase >= period) {
            // A scene change can take several two-tick draws before
            // the first matching pair reaches the LCD. Sixteen ticks of
            // grace cost at most 0.08 of a refresh at the supported rates.
            self.pending = 16;
            return true;
        }
        false
    }

    pub fn consume(&mut self) -> Duration {
        self.pending = 0;
        let period = self.period.unwrap_or(STEP);
        self.phase = self.phase.saturating_sub(period);
        period
    }

    // Slow submissions can leave an extra picture in the FIFO. Pay back
    // its latency only out of audio above the chosen reserve floor.
    pub fn recover(&mut self, available: Duration) -> Duration {
        let amount = self.recovery.min(available).min(Duration::from_micros(250));
        self.recovery -= amount;
        amount
    }

    pub fn advance(&mut self) -> Duration {
        let Some(period) = self.period else {
            return STEP;
        };
        self.phase += STEP - period;
        if self.pending != 0 {
            self.pending -= 1;
            // A still image, movie or cut can have no interpolable pair.
            // Preserve its duration without inventing motion across a cut.
            if self.pending == 0 {
                return period + self.consume();
            }
        }
        period
    }
}

// A queue sample precedes the current audio write and the blocking
// present. One device callback can consume more than one guest tick.
// Budget for the next stall before spending time on display phase.
pub fn prebuffer_surplus(reserve: Option<Duration>) -> Duration {
    let target = Duration::from_secs_f64(PREBUFFER as f64 / AUDIO_SAMPLE_RATE as f64);
    reserve.map_or(Duration::MAX, |available| available.saturating_sub(target))
}

// Once a FIFO present has blocked for two refreshes, a burst of
// submissions queues stale input for hundreds of frames. Let the next
// picture start immediately, then resume at the native interval. Keep
// ordinary heavy/light pairs and sustained render overload on their clock.
pub fn after_present(
    deadline: Instant,
    submit: Instant,
    done: Instant,
    available: Duration,
) -> Instant {
    if done.saturating_duration_since(submit) >= STEP * 2 {
        let debt = done.saturating_duration_since(deadline + STEP);
        deadline + debt.min(available)
    } else {
        deadline
    }
}

pub fn configure(
    canvas: &mut WindowCanvas,
    driver: &str,
    fifo_enabled: &mut bool,
    unpaced: bool,
) -> Cadence {
    // On 60-class displays a late heavy frame and the following light
    // frame may reach the same refresh. Keep both in presentation order.
    // A slower monitor must never throttle simulation or starve audio.
    let hz = canvas
        .window()
        .get_display()
        .and_then(|display| display.get_mode())
        .map_or(0., |mode| mode.refresh_rate);
    // Gamescope reports its integer mode through a synthetic XRandR
    // modeline. CVT rounding depends on resolution (59.63 at 960x540).
    let hz = if driver == "x11" && std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some() {
        hz.round()
    } else {
        hz
    };
    let rate = presentation_rate(hz).filter(|_| !unpaced);
    let fifo = rate.is_some();
    if fifo != *fifo_enabled {
        // SAFETY: the canvas owns this live renderer on the SDL thread.
        if unsafe { sdl3::sys::render::SDL_SetRenderVSync(canvas.raw(), i32::from(fifo)) } {
            *fifo_enabled = fifo;
        } else {
            log::warn!("Cannot change presentation interval: {}", sdl3::get_error());
        }
    }
    #[allow(unused_mut)] // Linux configures scanout feedback below.
    let mut cadence = rate
        .filter(|_| *fifo_enabled)
        .map(Cadence::new)
        .unwrap_or_default();
    #[cfg(target_os = "linux")]
    if let Some(rate) = rate.filter(|_| *fifo_enabled) {
        // Leave room for compositor work and aim near the middle
        // of a refresh interval, even when using every other refresh.
        cadence.scanout.target_us = if hz > rate {
            5100 + (500_000. / hz) as i64
        } else {
            12400
        };
        // SAFETY: this is the window thread and the renderer is live.
        unsafe {
            sdl3::sys::properties::SDL_SetBooleanProperty(
                sdl3::sys::render::SDL_GetRendererProperties(canvas.raw()),
                // Keep the property name understood by existing patched SDL builds.
                c"dagda.measure_present".as_ptr(),
                true,
            );
        }
    }
    log::debug!("display {hz} Hz period {:?}", cadence.period);
    cadence
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn scanout_ignores_missing_feedback_and_isolated_late_presents() {
        let mut scanout = Scanout {
            target_us: 9300,
            ..Scanout::default()
        };
        let start = Instant::now();
        let mut due = start;
        for lag in [0, 5100, 5100, 5100, 0, 5100] {
            scanout.align(&mut due, lag, true);
        }
        let aligned = start - Duration::from_micros(4200);
        assert_eq!(due, aligned);
        for lag in [9300; 12].into_iter().chain([90000, 26000, 9350, 9100]) {
            scanout.align(&mut due, lag, false);
        }
        assert_eq!(due, aligned);
        for _ in 0..6 {
            scanout.align(&mut due, 17600, false);
        }
        assert_eq!(due, aligned + Duration::from_micros(180));
        scanout.align(&mut due, 66_650, false);
        assert_eq!(due, aligned + Duration::from_micros(360));
    }

    #[test]
    fn reduce_pose_count_on_repeated_slow_pairs_only() {
        let mut budget = SampleBudget::default();
        let ms = Duration::from_millis;
        for n in [50, 1, 9, 8, 19, 5, 13, 8, 11, 8, 27, 4] {
            budget.observe(ms(n));
            assert_eq!(budget.phase(Some(0.45), 0), Some(0.45));
        }
        budget.observe(ms(5));
        budget.observe(ms(26));
        assert_eq!(budget.phase(Some(0.45), 0), None);
        for i in 1..144 {
            budget.observe(ms(8));
            assert_eq!(budget.phase(Some(0.45), 0), None, "{i}");
        }
        budget.observe(ms(8));
        assert_eq!(budget.phase(Some(0.45), 0), Some(0.45));
    }

    #[test]
    fn midpoint_retains_drift_correction_and_grace_across_cuts() {
        let mut cadence = Cadence::new(60.);
        let mut reference = Cadence::new(60.);
        let period = cadence.period.unwrap();
        cadence.budget.forced = Some(true);
        let mut extras = 0;
        for tick in 0..12_000 {
            assert_eq!(cadence.request(), reference.request());
            let shift = cadence.phase.as_secs_f32() / period.as_secs_f32();
            let phase = cadence.budget.phase(Some(shift), cadence.pending);
            assert_eq!(phase.is_some(), cadence.pending != 0);
            if cadence.pending == 9 && tick % 1000 < 600 {
                assert_eq!(cadence.consume(), reference.consume());
                extras += 1;
            }
            assert_eq!(cadence.advance(), reference.advance());
        }
        assert!(extras > 10);
        assert_eq!(cadence.budget.phase(None, 0), None);
        assert!(!cadence.budget.midpoint);
    }

    #[test]
    fn deck_default_needs_a_period_and_yields_to_every_override() {
        let mut c = Cadence::default();
        c.sampling(None, true);
        assert!(!c.budget.ramp && c.sample_phase().is_none());
        let mut c = Cadence::new(60.);
        for (mode, deck, forced, ramp) in [
            (None, true, Some(true), true),
            (Some("phased"), true, Some(false), false),
            (Some("adaptive"), true, None, false),
            (Some("midpoint"), true, Some(true), false),
            (Some("other"), true, Some(false), false),
            (None, false, Some(false), false),
            (Some("ramp"), false, Some(true), true),
        ] {
            c.sampling(mode.map(std::ffi::OsStr::new), deck);
            assert_eq!((c.budget.forced, c.budget.ramp), (forced, ramp));
        }
    }

    #[test]
    fn ramp_spreads_each_correction_across_twelve_pairs_without_moving_the_clock() {
        for hz in [59.94, 60., 60.1] {
            let mut c = Cadence::new(hz);
            c.budget.ramp = true;
            c.budget.forced = Some(true);
            let mut base = Cadence::new(hz);
            let mut previous = 0.;
            let mut corrections = 0;
            let mut simple = 0;
            for tick in 0..12000 {
                let due = c.request();
                assert_eq!(due, base.request());
                let shift = c.sample_phase();
                if due {
                    assert!(previous >= 0.958, "{hz} {tick} {previous}");
                    assert!(shift.is_some());
                    corrections += 1;
                    if tick % 3 != 0 {
                        assert_eq!(c.consume(), base.consume());
                    }
                    previous = 0.;
                } else if c.pending == 0 {
                    let value = shift.unwrap_or_default();
                    assert!((value - previous).abs() <= 1. / 24. + 0.0001);
                    previous = value;
                    simple += usize::from(shift.is_none());
                }
                assert_eq!(c.advance(), base.advance());
            }
            assert!(corrections > 10 && simple > 9600);
        }
    }

    #[test]
    fn display_cadence_keeps_native_time_across_motion_and_cuts() {
        for hz in [59.94, 60., 60.1] {
            let mut cadence = Cadence::new(hz);
            let period = cadence.period.unwrap();
            let mut elapsed = Duration::ZERO;
            let mut extra = 0;
            let mut held = 0;
            for tick in 1..=120_000 {
                cadence.request();
                if cadence.pending == 4 && tick % 1000 < 700 {
                    elapsed += cadence.consume();
                    extra += 1;
                }
                let step = cadence.advance();
                if step > period {
                    held += 1;
                }
                elapsed += step;
                assert!(elapsed.abs_diff(STEP * tick) < period * 3 / 5);
            }
            assert!(held > 0 && extra > 0);
            assert_eq!(elapsed, period * (120_000 + extra + held));
        }
        let mut uncapped = Cadence::default();
        assert!(!uncapped.request());
        assert_eq!(uncapped.advance(), STEP);
    }

    #[test]
    fn fifo_only_on_displays_that_can_keep_up_at_native_speed() {
        for hz in [60., 120., 180., 240., 360.] {
            assert_eq!(presentation_rate(hz), Some(60.));
        }
        assert_eq!(presentation_rate(119.88), Some(59.94));
        for hz in [59.94, 59.96, 60.0] {
            assert!(near_native(hz));
        }
        for hz in [0., 50., 59., 75., 144., f32::NAN] {
            assert!(!near_native(hz));
            assert!(presentation_rate(hz).is_none());
        }
    }

    #[test]
    fn rendering_lead_covers_pairs_and_decays_after_a_slow_frame() {
        let mut p = Playback::default();
        p.prepare(Duration::from_millis(9));
        assert_eq!(p.lead, Duration::from_millis(11));
        p.prepare(Duration::ZERO);
        assert!(p.lead > Duration::from_millis(10));
        p.prepare(STEP * 4);
        assert_eq!(p.lead, STEP);
        for _ in 0..300 {
            p.prepare(Duration::ZERO);
        }
        assert_eq!(p.lead, Duration::from_millis(5));
        assert_eq!(p.work, Duration::ZERO);
    }

    #[test]
    fn callback_budget_is_in_guest_frames_and_has_a_latency_cap() {
        let mut p = Playback::default();
        for (hz, frames) in [(48000, 512), (48000, 256), (0, 512), (48000, -1)] {
            p.callback_frames = callback_frames(hz, frames);
            assert_eq!(p.target(), PREBUFFER);
        }
        p.callback_frames = callback_frames(44100, 1024);
        assert_eq!(p.target(), 3 * 760);
        assert_eq!(p.ratio(p.target()), 1.);
        assert!(p.ratio(PREBUFFER) < 1.);
        p.callback_frames = callback_frames(44100, 4096);
        assert_eq!(p.target(), (AUDIO_SAMPLE_RATE * 0.080) as usize);
    }

    #[test]
    fn audio_clock_tracks_drift_without_matching_individual_callback_jumps() {
        let mut playback = Playback::default();
        for _ in 0..100 {
            assert_eq!(playback.ratio(PREBUFFER), 1.);
        }
        assert!(playback.ratio((AUDIO_SAMPLE_RATE * 0.054) as usize) < 1.);
        for _ in 0..100 {
            playback.ratio(1);
        }
        assert_eq!(playback.ratio(1), 0.99);
        for _ in 0..100 {
            playback.ratio(MAX_BUFFER);
        }
        assert_eq!(playback.ratio(MAX_BUFFER), 1.01);
    }

    #[test]
    fn independent_device_clock_does_not_spend_the_reserve() {
        let tick = AUDIO_SAMPLE_RATE as f64 * STEP.as_secs_f64();
        for rate in [0.9935, 1.0065] {
            let mut p = Playback::default();
            let mut queued = PREBUFFER as f64;
            let mut total = 0.;
            for i in 0..7200 {
                let ratio = p.ratio(queued.round() as usize);
                assert!((0.99..=1.01).contains(&ratio));
                queued += tick * (1. - rate * f64::from(ratio));
                if i >= 6600 {
                    total += queued;
                }
            }
            assert!((total / 600. - PREBUFFER as f64).abs() < 2.);
        }
    }

    #[test]
    fn shed_sustained_delay_but_keep_dumps_and_regular_updates() {
        let mut p = Playback::default();
        for _ in 0..40 {
            p.observe(STEP * 3 / 2);
            assert!(p.draw(STEP * 2, false));
            p.observe(STEP / 10);
        }
        p.observe(STEP * 5);
        assert!(p.draw(STEP * 2, false));
        for _ in 0..16 {
            p.observe(STEP * 3 / 2);
        }
        assert!(p.draw(STEP - Duration::from_nanos(1), false));
        assert!(!p.draw(STEP, false));
        assert!(p.draw(STEP * 2, true));
        assert!(!p.draw(STEP, false));
        assert!(!p.draw(STEP * 2, false));
        assert!(p.draw(STEP * 3, false));
        assert!(p.draw(Duration::ZERO, false));
        assert_eq!(p.skipped, 3);
        p.low = true;
        assert!(!p.draw(STEP / 2, false));
    }
}
