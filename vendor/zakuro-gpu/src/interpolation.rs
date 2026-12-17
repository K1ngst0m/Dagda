//! frame interpolation, a picture in between each two of a title's own, for titles that draw one every other refresh
//! the draws of a frame get matched w/ the frame b4's by what they draw and how near their places are,
//! and each one that moved gets drawn a second time w/ the float uniforms of its shaders halfway between its own
//! and its match's
//! that draw goes into twins of the buffers it draws into (see the hardware renderer),
//! and the twin of a screen's buffer is the picture in between
//! a draw's matrices are mostly what changes,
//! and halfway between two of them is close to the transform halfway between,
//! for the lil a 30th of a second moves things

use std::collections::HashMap;

use crate::registers::*;
use crate::shader::{ShaderUnit, Vec4, FLOAT_UNIFORMS};

/// the vertex shader's float uniforms at a draw
pub(crate) type Uniforms = [Vec4; FLOAT_UNIFORMS];

// The physical display samples the trajectory earlier by a fraction
// of a refresh. Advance both samples by that fraction of the distance
// from midpoint to endpoint. The original guest image stays untouched.
pub(crate) fn samples(mid: &mut Uniforms, later: &mut Uniforms, end: &Uniforms, phase: f32) {
    *later = *end;
    for ((early, late), last) in mid.as_flattened_mut().iter_mut().zip(later.as_flattened_mut()).zip(end.as_flattened()) {
        if *early != *last && early.is_finite() && last.is_finite() {
            let shift = (*last - *early) * phase;
            *early -= shift;
            *late -= shift;
        }
    }
}

/// how much a component's move from one frame to the next may differ from its move the frame b4,
/// past that the draw counts as a different one, a jump instead of a move, drawn as is
/// a model in the distance or the camera going on like it went moves like it did however fast,
/// a camera cutting elsewhere, another model taken for this one or a flag kept in a float don't
/// a rotation component turning faster by less than about 30 degrees moves less than half again,
/// a translation less than a quarter of its distance again
const JUMP: f32 = 0.5;
const JUMP_PART: f32 = 0.25;

/// does a component a texture's coords may read step from one round value to another (64ths),
/// like a sprite's offset into its sheet does, instead of moving like a matrix does
fn steps(before: f32, now: f32) -> bool {
    let round = |value: f32| (value * 64.0).fract() == 0.0;
    round(before) && round(now)
}

// A palette can change pose abruptly. A view translation can also cross
// zero with almost unchanged velocity, where a magnitude-relative check
// is unreliable. Keep discontinuities in the basis and nonfinite data out.
fn model_motion(uniform: usize, before: &Vec4, now: &Vec4, velocity: &Vec4, jumping: [bool; 4]) -> bool {
    match uniform {
        25..=54 => before.iter().zip(now).all(|(a, b)| (b - a).is_finite()),
        3..=5 | 90..=92 => !jumping[..3].contains(&true) && velocity[3].is_finite()
            && (now[3] - before[3] - velocity[3]).abs() <= JUMP_PART * velocity[3].abs(),
        _ => false,
    }
}

// For a rotating camera, a static point far from the world origin can
// move thousands of units in the translation column. Compare the eye and
// the point in front of it at the field camera's working distance instead.
type ViewStep = [[f32; 3]; 2];

fn view_step(before: &Uniforms, now: &Uniforms) -> ViewStep {
    [before, now].map(|m| [m[3][3], m[4][3], m[5][3]])
}

fn camera_turn(before: &Uniforms, now: &Uniforms, previous_view: Option<ViewStep>) -> (bool, bool) {
    let dot = |a: &Vec4, b: &Vec4| a[0]*b[0] + a[1]*b[1] + a[2]*b[2];
    for base in [3, 90] {
        for i in base..base + 3 {
            for m in [before, now] {
                if !((dot(&m[i], &m[i]) - 1.).abs() < 0.004 && m[i][3].is_finite()) {
                    return (false, false);
                }
                for j in base..i {
                    if dot(&m[i], &m[j]).abs() > 0.004 {
                        return (false, false);
                    }
                }
            }
            if dot(&before[i], &now[i]) < std::f32::consts::FRAC_1_SQRT_2 {
                return (false, false);
            }
        }
    }
    let displacement = |distance: f32| {
        let point = |m: &Uniforms, axis: usize| {
            -(90..93).map(|i| m[i][axis] * m[i][3]).sum::<f32>() - distance * m[92][axis]
        };
        (0..3).map(|axis| (point(before, axis) - point(now, axis)).powi(2)).sum::<f32>()
    };
    let scenery = [before, now].iter().all(|m| (3..6).all(|i| (m[i][3] - m[i + 87][3]).abs() < 2.));
    let nearby = displacement(0.) < 96. * 96.;
    if scenery {
        let follows = nearby || displacement(400.) < 96. * 96.;
        return (follows, follows);
    }
    // The actor pass can lag the scenery by one draw list. In that
    // case c90 is a different transform, check its own motion too.
    let step = (3..6).map(|i| (before[i][3] - now[i][3]).powi(2)).sum::<f32>();
    let follows = previous_view == Some(view_step(before, now)) || step < 96. * 96.;
    (nearby && follows, false)
}

/// how many draws of the frame b4 drawn the same way a draw's match gets looked for among, around its own place among them
const NEAREST: usize = 32;

/// for how many frames after jumping a draw that jumps again counts as one that keeps jumping instead of a camera cutting elsewhere
/// a sprite's animation stepping every other frame jumps every other frame
const RESTLESS: u8 = 4;

/// the draws of a frame drawn the same way (see key) in the order they came,
/// how far each one's uniforms moved since the frame b4 (zero for one it didn't have),
/// how many frames on a jump still counts as one more of its jumps (see RESTLESS),
/// and which of them a draw of the next frame took for its own
#[derive(Default)]
struct Drawn {
    uniforms: Vec<Uniforms>,
    moves: Vec<Uniforms>,
    restless: Vec<u8>,
    taken: Vec<bool>,
}

/// the draw of the frame b4, among those drawn the same way and not taken yet,
/// whose vertex placing uniforms are nearest a draw's, around its place among them,
/// the one at its place when that's as near
/// a title can draw a model twice in its own order each frame,
/// Majora's Mask 3D draws the two 3D eyes the other way round every other frame,
/// and in the order they came they'd swap places
fn nearest(drawn: &Drawn, place: usize, now: &Uniforms, placing: u128) -> Option<usize> {
    let distance = |before: &Uniforms| {
        let mut total = 0.0f32;
        let mut uniforms = placing;
        while uniforms != 0 {
            let uniform = uniforms.trailing_zeros() as usize;
            uniforms &= uniforms - 1;
            total += before[uniform].iter().zip(&now[uniform]).map(|(before, now)| (before - now).abs()).sum::<f32>();
        }
        // NaN as far as anything gets
        if total.is_nan() { f32::INFINITY } else { total }
    };
    let count = drawn.uniforms.len();
    let around = match count <= NEAREST {
        true => 0..count,
        false => place.saturating_sub(NEAREST / 2)..(place + NEAREST / 2).min(count),
    };
    let own = (place < count && !drawn.taken[place]).then(|| (place, distance(&drawn.uniforms[place])));
    if own.is_some_and(|(_, distance)| distance == 0.0) {
        return own.map(|(place, _)| place);
    }
    let others = around.filter(|&i| i != place && !drawn.taken[i]).map(|i| (i, distance(&drawn.uniforms[i])));
    own.into_iter().chain(others).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
}

// Some pictures are entirely immediate-mode quads. The title sends
// fades as vertex colours, with no change to the projection uniforms.
// Keep identity separate from the 3D vote so a fading HUD cannot turn
// a camera cut into motion.
#[derive(Clone, PartialEq)]
struct Quad {
    state: [u32; 5],
    projection: [Vec4; 2],
    attributes: [[Vec4; 3]; 4],
}

#[derive(Default)]
struct Fades {
    copied: bool,
    horizontal_scale: f32,
    slide: Option<f32>,
    last: Vec<(Quad, [f32; 3], bool)>,
    now: Vec<(Quad, [f32; 3], bool)>,
    matched: u32,
    moved: u32,
}

impl Fades {
    fn draw(&mut self, r: &[u32], shader: &ShaderUnit, vertices: &[[Vec4; 16]], phase: Option<f32>) -> Option<[[f32; 3]; 2]> {
        // Both uploads execute the same top-screen sprite shader. Entry
        // 7 calls words 0..6 and ends at 11. The different fingerprints
        // come from unused words after 12 and descriptors after 7.
        if vertices.len() != 4 || shader.entry_point != 7
            || shader.float_uniforms[1] != [-0.005, 0., 0., 1.]
            || !matches!(shader.fingerprint(), 0x3761_3487_73df_614d | 0xc915_d32f_0d4c_77b2) {
            return None;
        }
        let alpha = vertices[0][1][3];
        if !(0.0..=1.0).contains(&alpha) || !vertices.iter().all(|v| v[1][3] == alpha) {
            return None;
        }
        let [x, y, ..] = vertices[0][0];
        let quad = Quad {
            state: [REG_COLOR_BUFFER_ADDRESS, REG_TEXTURE_CONFIG, REG_TEXTURE0_DIMENSIONS, REG_TEXTURE0_ADDRESS, REG_BLEND_FUNC].map(|i| r[i]),
            projection: [shader.float_uniforms[0], shader.float_uniforms[1]],
            attributes: std::array::from_fn(|i| {
                let v = &vertices[i];
                let mut color = v[1];
                color[3] = 0.;
                let mut position = v[0];
                position[0] -= x;
                position[1] -= y;
                [position, color, v[2]]
            }),
        };
        self.record(quad, [x, y, alpha], phase)
    }

    fn record(&mut self, quad: Quad, point: [f32; 3], phase: Option<f32>) -> Option<[[f32; 3]; 2]> {
        // Collect the preceding draw even as the title resumes its
        // two-tick rhythm after a cut. Only count motion when a partner
        // is actually being drawn.
        let Some(phase) = phase else {
            self.now.push((quad, point, false));
            return None;
        };
        self.sample(quad, point, phase)
    }

    fn sample(&mut self, quad: Quad, point: [f32; 3], phase: f32) -> Option<[[f32; 3]; 2]> {
        let index = self.now.len();
        self.now.push((quad, point, false));
        let (before, prev, moved) = self.last.get(index)?;
        let current = &self.now[index].0;
        let mut prev = *prev;
        let dx = point[0] - prev[0];
        let horizontal = prev[1] == point[1] && point[2] == prev[2] && dx != 0. && dx.abs() <= 96.;
        // The area banner and its underline move with the lettering.
        // Widescreen anchoring changes their width at the left clip
        // edge. Interpolate the visible right edge of those solid bars.
        let bar = horizontal && current.state[1] & 7 == 0
            && point[0].max(prev[0]) <= 0.
            && matches!((point[1], current.attributes[1][0][1]), (0., 22.) | (19., 2.))
            && current.attributes[2][0][0] > 32.;
        if bar {
            let mut aligned = before.clone();
            let growth = current.attributes[2][0][0] - before.attributes[2][0][0];
            for vertex in &mut aligned.attributes[2..] {
                vertex[0][0] += growth;
            }
            if aligned != *current || growth.abs() > dx.abs() * 0.5 || prev[0] - growth > 0. {
                return None;
            }
            prev[0] -= growth;
            if point[1] == 0. {
                self.slide = Some(dx * self.horizontal_scale);
            }
        } else if before != current {
            return None;
        }
        self.matched += 1;
        // Solid vertices stop scaling at the viewport boundary. Letters
        // keep their scale even after the background has gone offscreen.
        let glyph = horizontal && point[1] == 0. && current.state[1] & 1 != 0
            && self.slide.is_some_and(|shift| (dx - shift).abs() < 0.001);
        // The loading wash and the field fade can overlap. When the
        // first black layer reaches zero the remaining one moves into
        // its slot. Continue from their combined source-over opacity.
        if *moved && prev[0..2] == [0., 0.] && point[0..2] == [0., 0.]
            && point[2] - prev[2] > 0.2 && prev[2] <= 0.1
            && current.state[1] & 7 == 0 && current.state[4] == 0x7676_0000
            && current.attributes[3][0][0..2] == [400., 240.]
            && current.attributes.iter().all(|v| v[1] == [0.; 4])
        {
            if let Some((next, [0., 0., alpha], true)) = self.last.get(index + 1) {
                if next == current && *alpha > point[2] && *alpha - point[2] <= 0.1 {
                    prev[2] += (1. - prev[2]) * alpha;
                }
            }
        }
        let delta = [0, 1, 2].map(|i| point[i] - prev[i]);
        let fading = delta[2] != 0. && delta[2].abs() <= 0.2 && delta[0].abs() <= 16. && delta[1].abs() <= 16.;
        if !fading && !((bar || glyph) && point[0].max(prev[0]) + current.attributes[2][0][0] > 0.) {
            return None;
        }
        self.moved += 1;
        self.now[index].2 = true;
        let late = 1. - phase * 0.5;
        let times = if *moved {
            [late - 0.5, late]
        } else if phase == 1. {
            // No preceding subframe at the start of a fade. Sampling
            // t=0 here would hold its first image for three refreshes.
            [1. / 3., 2. / 3.]
        } else {
            [late * 0.5, late]
        };
        Some(times.map(|t| std::array::from_fn(|i| prev[i] + delta[i] * t)))
    }

    fn begin_scene(&mut self) {
        // A second sprite pass can still belong to the same image
        // (e.g. a logo). A new geometry list after the completed copy
        // instead starts a new scene under the next set of sprites.
        if self.copied {
            self.finish();
        }
    }

    fn finish(&mut self) {
        std::mem::swap(&mut self.now, &mut self.last);
        self.now.clear();
        self.copied = false;
        self.slide = None;
        self.matched = 0;
        self.moved = 0;
    }
}

/// what frame interpolation keeps of the draws of a frame and the one b4
#[derive(Default)]
pub(crate) struct Interpolation {
    /// the uniforms of the frame b4's draws, by what they drew
    before: HashMap<u64, Drawn>,
    /// this frame's so far
    now: HashMap<u64, Drawn>,
    /// uniforms in between given back, for the next ones instead of allocating
    spare: Option<Box<Uniforms>>,
    later: Option<Box<Uniforms>>,
    /// the uniforms each program places its vertices w/, by its fingerprint, its entry point,
    /// the outputs that place them and those of the textures' coords (see ShaderUnit::uniforms_feeding),
    /// the ones it may read for the coords too second
    /// only those move in between, a texture's offset into a sprite sheet or a flag stay as the frame has them
    placing: HashMap<(u64, u32, u16, u16), (u128, u128)>,
    // The guest can finish another picture before flipping the screen.
    // Include both eyes and the bottom screen across buffered frames.
    transfers: std::collections::VecDeque<(u64, Matches)>,
    previous_view: Option<ViewStep>,
    current_view: Option<ViewStep>,
    fades: Fades,
    /// this frame's counts, see Matches
    draws: u32,
    matched: u32,
    moved: u32,
    jumped: u32,
    jumping: u32,
}

/// how the draws of a frame went (see Interpolation::frame_done)
/// of those the frame b4 had too, the ones that moved, the ones that jumped,
/// and the ones that jumped a few frames b4 too (see RESTLESS),
/// like a batch of sprites sorted fresh every frame or a flipping flag does
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Matches {
    pub draws: u32,
    pub matched: u32,
    pub moved: u32,
    pub jumped: u32,
    pub jumping: u32,
}

impl Matches {
    /// does the picture in between look right
    /// most of the draws were there the frame b4, and few of those that hadn't jumped lately jumped now,
    /// like everything does when the camera cuts somewhere else
    pub fn smooth(&self) -> bool {
        self.moved > 0 && self.matched * 2 >= self.draws && self.jumped * 4 <= self.matched
    }
}

impl Interpolation {
    /// the uniforms halfway between the draw's and those of the frame b4's draw that matches it, to draw it again in between
    /// none when they're the same, it has no match, it jumped, or nothing is drawn in between
    /// the draw's own are kept for the next frame's to match, a draw thru a geometry shader is left as is
    /// give the uniforms back once drawn w/
    pub(crate) fn draw(&mut self, registers: &[u32], vertex: &ShaderUnit, geometry: Option<&ShaderUnit>, between: bool) -> Option<Box<Uniforms>> {
        if self.draws == 0 {
            self.fades.begin_scene();
        }
        self.draws += 1;
        let key = key(registers, vertex, geometry);
        let drawn = self.now.entry(key).or_default();
        drawn.uniforms.push(*vertex.float_uniforms);
        drawn.moves.push([[0.0; 4]; FLOAT_UNIFORMS]);
        drawn.restless.push(0);
        let place = drawn.uniforms.len() - 1;
        if !between {
            return None;
        }
        if geometry.is_some() {
            self.matched += self.before.get(&key).is_some_and(|before| place < before.uniforms.len()) as u32;
            return None;
        }
        let (outputs, coordinates) = crate::raster::placing_outputs(registers);
        let (placing, shared) = *self
            .placing
            .entry((vertex.fingerprint(), vertex.entry_point, outputs, coordinates))
            .or_insert_with(|| vertex.uniforms_feeding(outputs, coordinates));
        let drawn = self.before.get_mut(&key)?;
        let now = self.now.get_mut(&key)?;
        let found = nearest(drawn, place, &now.uniforms[place], placing | shared)?;
        drawn.taken[found] = true;
        let (before, moved_before, restless) = (&drawn.uniforms[found], &drawn.moves[found], drawn.restless[found]);
        let (now, moved_now, still_restless) = (&now.uniforms[place], &mut now.moves[place], &mut now.restless[place]);
        *still_restless = restless.saturating_sub(1);
        for ((moved, now), before) in moved_now.iter_mut().zip(now).zip(before) {
            *moved = std::array::from_fn(|i| now[i] - before[i]);
        }
        self.matched += 1;
        // SMT IV:A's skinned mesh program also reads the palette through
        // indexed uniforms. A new stride changes several bones at once,
        // even on a stationary camera. Keep the palette together, including
        // its first row group (not shared with the texture coordinates).
        // c10 is a discrete switch. The view and projection still vote on cuts.
        let skinned = vertex.fingerprint() == 0x956a_fb65_0394_cdc3;
        let mut turn = false;
        if skinned {
            let (follows, scenery) = camera_turn(before, now, self.previous_view);
            turn = follows;
            if scenery {
                self.current_view = Some(view_step(before, now));
            }
        }
        let placed = |uniform: usize| !(skinned && uniform == 10) && (placing | shared) & (1 << uniform) != 0;
        let shared = |uniform: usize| shared & (1 << uniform) != 0;
        // what moves, the components that changed of the vertex placing uniforms, except steps of those the coords may read
        let moves = |uniform: usize, before: f32, now: f32| placed(uniform) && before != now && !(shared(uniform) && steps(before, now));
        let changes = |uniform: usize, before: &Vec4, now: &Vec4| (0..4).any(|i| moves(uniform, before[i], now[i]));
        if !before.iter().zip(now.iter()).enumerate().any(|(uniform, (before, now))| changes(uniform, before, now)) {
            return None;
        }
        let mut between = self.spare.take().unwrap_or_else(|| Box::new([[0.0; 4]; FLOAT_UNIFORMS]));
        let mut jumped = false;
        // a component jumps when its move differs from its move the frame b4 by more than JUMP says,
        // NaN and infinity compare false and jump
        let jumps = |before: f32, now: f32, moved_before: f32| {
            let change = (now - before - moved_before).abs();
            !(change <= JUMP || change <= JUMP_PART * before.abs().max(now.abs()))
        };
        let mut lerped = false;
        // a shared one that moved w/o jumping, so the block the coords may read moves along (bones, a camera)
        let block_moves = before.iter().zip(now.iter()).zip(moved_before.iter()).enumerate().any(|(uniform, ((before, now), moved_before))| {
            let moving: [bool; 4] = std::array::from_fn(|i| moves(uniform, before[i], now[i]));
            shared(uniform) && moving.contains(&true) && !(0..4).any(|i| moving[i] && jumps(before[i], now[i], moved_before[i]))
        });
        let mut torn = false;
        let uniforms = between.iter_mut().zip(before.iter()).zip(now.iter()).zip(moved_before.iter());
        for (uniform, (((out, before), now), moved_before)) in uniforms.enumerate() {
            let moving: [bool; 4] = std::array::from_fn(|i| moves(uniform, before[i], now[i]));
            let jumping: [bool; 4] = std::array::from_fn(|i| moving[i] && jumps(before[i], now[i], moved_before[i]));
            let turning = turn && matches!(uniform, 3..=5 | 90..=92);
            if jumping.contains(&true) && !turning && !(skinned && model_motion(uniform, before, now, moved_before, jumping)) {
                // one that only places the vertices says the draw is another than the one b4
                if !shared(uniform) {
                    jumped = true;
                    break;
                }
                // one the coords may read too moves w/ the rest when its block moves, it's a row of a matrix turning fast
                // (a bone) or slowing down (the camera), and kept as is it'd tear that matrix (Ultra Moon's limbs and outlines)
                // the draw counts as a jump tho, so a cut that moves only the block isn't shown in between
                // when nothing else there moves it's a flag or a wrap, as the frame has it
                if !block_moves {
                    *out = *now;
                    continue;
                }
                torn = true;
            }
            *out = std::array::from_fn(|i| if moving[i] { before[i] + (now[i] - before[i]) * 0.5 } else { now[i] });
            lerped |= moving.contains(&true);
        }
        if torn && !jumped {
            match restless {
                0 => self.jumped += 1,
                _ => self.jumping += 1,
            }
            *still_restless = RESTLESS;
        }
        if !jumped && !lerped {
            // what moved jumped, and is as the frame has it
            self.spare = Some(between);
            return None;
        }
        if jumped {
            match restless {
                0 => self.jumped += 1,
                _ => self.jumping += 1,
            }
            *still_restless = RESTLESS;
            self.spare = Some(between);
            return None;
        }
        self.moved += 1;
        Some(between)
    }

    pub(crate) fn split(&mut self, mid: &mut Uniforms, end: &Uniforms, phase: f32) -> Box<Uniforms> {
        let mut later = self.later.take().unwrap_or_else(|| Box::new([[0.; 4]; FLOAT_UNIFORMS]));
        samples(mid, &mut later, end, phase);
        later
    }

    /// takes back the uniforms draw gave
    pub(crate) fn give_back(&mut self, uniforms: Box<Uniforms>) {
        self.later = self.spare.take();
        self.spare = Some(uniforms);
    }

    pub(crate) fn fade(&mut self, r: &[u32], vertex: &ShaderUnit, vertices: &[[Vec4; 16]], phase: Option<f32>, scale: f32) -> Option<[[f32; 3]; 2]> {
        self.fades.horizontal_scale = scale;
        self.fades.draw(r, vertex, vertices, phase)
    }

    fn counts(&self) -> Matches {
        if self.draws == 0 && !self.fades.now.is_empty() {
            let fades = &self.fades;
            return Matches { draws: fades.now.len() as u32, matched: fades.matched, moved: fades.moved, ..Matches::default() };
        }
        Matches { draws: self.draws, matched: self.matched, moved: self.moved, jumped: self.jumped, jumping: self.jumping }
    }

    #[cfg(feature = "vulkan")]
    pub(crate) fn transferred(&mut self, batch: u64, source: u32) -> bool {
        // Two top-screen lists can be completed before the next flip.
        // Start a new set of quads only after the previous colour
        // buffer was copied. Repeated copies alone have no effect.
        self.fades.copied |= self.fades.now.last().is_some_and(|(q, _, _)| {
            (q.state[0] & 0x0FFF_FFFF) << 3 == source
        });
        if self.transfers.len() == 16 {
            self.transfers.pop_front();
        }
        let counts = self.counts();
        self.transfers.push_back((batch, counts));
        counts.smooth()
    }

    pub(crate) fn displayed(&self, batch: u64) -> Option<Matches> {
        self.transfers.iter().rev().find(|(id, _)| *id == batch).map(|(_, counts)| *counts)
    }

    /// the frame's done, its draws are the ones the next frame's match, plus how they matched the frame b4's
    pub(crate) fn frame_done(&mut self) -> Matches {
        let matches = self.counts();
        self.previous_view = self.current_view.take();
        self.fades.finish();
        let mut older = std::mem::replace(&mut self.before, std::mem::take(&mut self.now));
        for drawn in self.before.values_mut() {
            drawn.taken.clear();
            drawn.taken.resize(drawn.uniforms.len(), false);
        }
        // emptied, w/ the lists of the draws that frame had, the next one mostly draws them too
        older.retain(|_, drawn| {
            let kept = !drawn.uniforms.is_empty();
            drawn.uniforms.clear();
            drawn.moves.clear();
            drawn.restless.clear();
            kept
        });
        self.now = older;
        (self.draws, self.matched, self.moved, self.jumped, self.jumping) = (0, 0, 0, 0, 0);
        matches
    }
}

/// what a draw draws, the same from frame to frame for a model drawn the same way, its programs,
/// its vertex arrays, the buffers it draws into and its first texture
fn key(registers: &[u32], vertex: &ShaderUnit, geometry: Option<&ShaderUnit>) -> u64 {
    let mix = |hash: u64, word: u64| (hash.rotate_left(5) ^ word).wrapping_mul(0x517C_C1B7_2722_0A95);
    // from an odd start, so words of zero still count
    let mut hash = mix(mix(0x9E37_79B9_7F4A_7C15, vertex.fingerprint()), vertex.entry_point as u64);
    if let Some(geometry) = geometry {
        hash = mix(mix(mix(hash, 1), geometry.fingerprint()), geometry.entry_point as u64);
    }
    let arrays = REG_ATTRIBUTE_BASE..=REG_INDEX_ARRAY;
    let others = [
        REG_VERTEX_COUNT,
        REG_VERTEX_OFFSET,
        REG_PRIMITIVE_CONFIG,
        REG_GEOSTAGE_CONFIG,
        REG_COLOR_BUFFER_ADDRESS,
        REG_DEPTH_BUFFER_ADDRESS,
        REG_TEXTURE0_ADDRESS,
    ];
    for register in arrays.chain(others) {
        hash = mix(hash, registers[register] as u64);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "vulkan")]
    #[test]
    fn another_sprite_pass_after_the_copy_stays_in_the_same_list() {
        let mut i = Interpolation::default();
        let q = Quad {
            state: [0x3000000, 0, 0, 0, 0],
            projection: [[0.; 4]; 2],
            attributes: [[[0.; 4]; 3]; 4],
        };
        for (batch, alpha) in [(1, 0.5), (2, 0.375)] {
            i.fades.record(q.clone(), [0., 0., alpha], Some(0.));
            i.transferred(batch, 0x18000000);
            i.fades.record(q.clone(), [0., 0., 1.], Some(0.));
            assert_eq!(i.frame_done().draws, 2);
        }
        assert!(i.displayed(2).unwrap().smooth());
    }

    #[cfg(feature = "vulkan")]
    #[test]
    fn fades_match_the_last_completed_list_before_a_flip() {
        let mut i = Interpolation::default();
        let q = Quad {
            state: [0x3000000, 0, 0, 0, 0],
            projection: [[0.; 4]; 2],
            attributes: [[[0.; 4]; 3]; 4],
        };
        i.fades.record(q.clone(), [0., 0., 0.5], None);
        i.transferred(1, 0x19000000);
        assert!(!i.fades.copied);
        for batch in 2..=3 {
            i.transferred(batch, 0x18000000);
        }
        i.fades.begin_scene();
        let next = i.fades.record(q.clone(), [0., 0., 0.375], Some(0.));
        assert_eq!(next.unwrap()[0][2], 0.4375);
        assert!(i.transferred(4, 0x18000000));
        i.fades.begin_scene();
        let last = i.fades.record(q, [0., 0., 0.25], Some(0.));
        assert_eq!(last.unwrap()[0][2], 0.3125);
        assert_eq!(i.frame_done().draws, 1);
        assert!(!i.displayed(3).unwrap().smooth());
        assert!(i.displayed(4).unwrap().smooth());
    }

    #[test]
    fn overlapping_black_fades_keep_their_combined_opacity() {
        let mut wash = Quad {
            state: [0, 0, 0, 0, 0x7676_0000],
            projection: [[0.; 4]; 2],
            attributes: [[[0.; 4]; 3]; 4],
        };
        wash.attributes[3][0] = [400., 240., 0., 1.];
        let mut f = Fades::default();
        for pair in [[0.125, 0.4375], [0.0625, 0.375]] {
            for alpha in pair {
                f.sample(wash.clone(), [0., 0., alpha], 0.);
            }
            f.finish();
        }
        let pair = f.sample(wash, [0., 0., 0.3125], 0.).unwrap();
        assert_eq!(pair[0][2], (0.0625 + 0.9375 * 0.375 + 0.3125) / 2.);
        assert_eq!(pair[1][2], 0.3125);
    }

    #[test]
    fn banner_tracks_the_visible_edge_and_only_its_own_letters() {
        let quad = |texture, width| {
            let mut q = Quad {
                state: [0, texture, 0, texture, 0],
                projection: [[0.; 4]; 2],
                attributes: [[[0.; 4]; 3]; 4],
            };
            q.attributes[1][0][1] = 22.;
            for v in &mut q.attributes[2..] {
                v[0][0] = width;
            }
            q
        };
        let mut f = Fades { horizontal_scale: 15. / 16., ..Default::default() };
        f.sample(quad(0, 175.), [-22., 0., 1.], 0.);
        for _ in 0..3 {
            f.sample(quad(1, 10.), [80., 0., 1.], 0.);
        }
        f.finish();
        let bar = f.sample(quad(0, 177.5), [-62., 0., 1.], 0.).unwrap();
        let letter = f.sample(quad(1, 10.), [42.5, 0., 1.], 0.).unwrap();
        assert_eq!(bar[0][0] + 177.5, 134.25);
        assert_eq!(letter[0][0], 61.25);
        assert_eq!(f.sample(quad(1, 10.), [40., 0., 1.], 0.), None);
        assert_eq!(f.sample(quad(3, 10.), [42.5, 0., 1.], 0.), None);
        f.finish();
        assert_eq!(f.sample(quad(0, 177.5), [-180., 0., 1.], 0.), None);
        assert_eq!(f.sample(quad(1, 10.), [5., 0., 1.], 0.), None);
    }

    #[test]
    fn fades_follow_only_the_same_quad_and_do_not_outvote_a_cut() {
        let quad = |texture| Quad {
            state: [0, 0, 0, texture, 0],
            projection: [[0.; 4]; 2],
            attributes: [[[0.; 4]; 3]; 4],
        };
        let mut i = Interpolation::default();
        assert_eq!(i.fades.sample(quad(1), [0., 0., 0.25], 0.), None);
        assert!(!i.frame_done().smooth());
        let pair = i.fades.sample(quad(1), [0., 8., 0.375], 0.5);
        assert_eq!(pair, Some([[0., 3., 0.296875], [0., 6., 0.34375]]));
        assert!(i.counts().smooth());
        i.draws = 1;
        i.jumped = 1;
        assert!(!i.frame_done().smooth());
        assert_eq!(i.fades.sample(quad(2), [0., 8., 0.5], 0.), None);
        i.frame_done();
        assert_eq!(i.fades.sample(quad(2), [0., 8., 1.], 0.), None);
        i.frame_done();
        let pair = i.fades.sample(quad(2), [0., 8., 0.875], 1.).unwrap();
        assert!(pair[0][2] < 1. && pair[0][2] > pair[1][2] && pair[1][2] > 0.875);
        i.frame_done();
        assert_eq!(i.fades.sample(quad(2), [0., 8., 0.75], 1.), Some([[0., 8., 0.875], [0., 8., 0.8125]]));
        i.frame_done();
        assert_eq!(i.fades.sample(quad(2), [0., 90., 0.625], 0.), None);
        i.frame_done();
        i.frame_done();
        assert_eq!(i.fades.sample(quad(2), [0., 90., 0.5], 0.), None);
    }

    #[test]
    fn samples_preserve_flags_and_only_move_accepted_components() {
        let mut end = [[0.; 4]; FLOAT_UNIFORMS];
        end[3] = [10., 0., -0., f32::from_bits(0x7fc01234)];
        let mut early = end;
        early[3][0] = 7.;
        let mut late = end;
        samples(&mut early, &mut late, &end, 1. / 3.);
        assert_eq!(early[3][0], 6.);
        assert_eq!(late[3][0], 9.);
        for i in 1..4 {
            assert_eq!(early[3][i].to_bits(), end[3][i].to_bits());
            assert_eq!(late[3][i].to_bits(), end[3][i].to_bits());
        }
    }

    #[test]
    fn camera_can_turn_around_a_nearby_pivot_but_not_teleport() {
        let view = |angle: f32, x: f32| {
            let mut m = [[0.; 4]; FLOAT_UNIFORMS];
            let (s, c) = angle.sin_cos();
            for start in [3, 90] {
                m[start] = [c, 0., -s, -x * c];
                m[start + 1] = [0., 1., 0., 0.];
                m[start + 2] = [s, 0., c, -400. - x * s];
            }
            m
        };
        let a = view(0., 3500.);
        let b = view(0.68, 3500.);
        assert_eq!(camera_turn(&a, &b, None), (true, true));
        assert!(!camera_turn(&a, &view(0.68, 5000.), None).0);
        assert!(!camera_turn(&a, &view(1.2, 3500.), None).0);
        let mut actor = b;
        actor[90..93].copy_from_slice(&a[90..93]);
        assert!(!camera_turn(&a, &actor, None).0);
        assert!(camera_turn(&a, &actor, Some(view_step(&a, &b))).0);
        actor[90][0] = f32::NAN;
        assert!(!camera_turn(&a, &actor, Some(view_step(&a, &b))).0);
    }

    #[cfg(feature = "vulkan")]
    #[test]
    fn cut_belongs_to_the_transferred_picture_even_after_a_later_draw() {
        let mut i = Interpolation { draws: 4, matched: 4, moved: 4, ..Default::default() };
        i.transferred(100, 0);
        i.frame_done();
        i.draws = 4;
        i.matched = 4;
        i.jumped = 4;
        i.transferred(103, 0);
        assert!(i.displayed(100).unwrap().smooth());
        assert!(!i.displayed(103).unwrap().smooth());
        assert_eq!(i.displayed(101), None);
        for batch in 104..120 {
            i.transferred(batch, 0);
        }
        assert_eq!(i.displayed(100), None);
    }

    #[test]
    fn animation_and_continuous_translation_do_not_mask_camera_cuts() {
        let before = [-0.579, 0., 0.815, 67.];
        let now = [-0.608, 0., 0.794, -96.];
        let velocity = [-0.034, 0., -0.023, -187.];
        let translation = [false, false, false, true];
        assert!(model_motion(3, &before, &now, &velocity, translation));
        assert!(!model_motion(3, &before, &now, &velocity, [true; 4]));
        assert!(!model_motion(90, &before, &now, &[0.; 4], translation));
        assert!(!model_motion(10, &before, &now, &velocity, translation));
        for row in [26, 41, 53] {
            assert!(model_motion(row, &before, &now, &[0.; 4], translation));
            assert!(!model_motion(row, &before, &[f32::NAN; 4], &velocity, translation));
        }
    }

    fn registers(vertices: u32) -> Vec<u32> {
        let mut registers = vec![0; 0x300];
        registers[REG_VERTEX_COUNT] = vertices;
        registers
    }

    fn unit(x: f32) -> ShaderUnit {
        let mut unit = ShaderUnit::new();
        unit.float_uniforms[0] = [1.0, 0.0, 0.0, x];
        unit.float_uniforms[1] = [0.0, 1.0, 0.0, 2.0];
        unit
    }

    /// a draw that moved between two frames gets drawn in between halfway,
    /// one that stayed or is new isn't drawn again, and draws of the same model match in the order they come
    #[test]
    fn draws_match_the_frame_before_in_order() {
        let mut interpolation = Interpolation::default();
        assert!(interpolation.draw(&registers(3), &unit(0.0), None, true).is_none(), "nothing before");
        assert!(interpolation.draw(&registers(3), &unit(4.0), None, true).is_none());
        assert!(interpolation.draw(&registers(6), &unit(1.0), None, true).is_none());
        let first = interpolation.frame_done();
        assert_eq!(first, Matches { draws: 3, matched: 0, moved: 0, jumped: 0, jumping: 0 });
        assert!(!first.smooth());

        let between = interpolation.draw(&registers(3), &unit(0.5), None, true).expect("moved");
        assert_eq!(between[0], [1.0, 0.0, 0.0, 0.25]);
        assert_eq!(between[1], [0.0, 1.0, 0.0, 2.0]);
        interpolation.give_back(between);
        let between = interpolation.draw(&registers(3), &unit(4.2), None, true).expect("the second matches the second");
        assert!((between[0][3] - 4.1).abs() < 1e-6);
        interpolation.give_back(between);
        assert!(interpolation.draw(&registers(6), &unit(1.0), None, true).is_none(), "stayed");
        assert!(interpolation.draw(&registers(9), &unit(1.0), None, true).is_none(), "new");
        let second = interpolation.frame_done();
        assert_eq!(second, Matches { draws: 4, matched: 3, moved: 2, jumped: 0, jumping: 0 });
        assert!(second.smooth());
    }

    /// a uniform the coords may read too that jumps is as the frame has it,
    /// while what only places the vertices moves, and the draw doesn't count as a jump
    #[test]
    fn a_shared_uniform_that_jumps_stays_as_the_frame_has_it() {
        // o0.x = c0 . v0, o0.y = c[a0.x + 20] . v0, o2 = c[a0.x + 20]
        let mut program = ShaderUnit::new();
        program.program[0] = (0x02 << 26) | (0x20 << 12);
        program.program[1] = (0x02 << 26) | (1 << 19) | ((0x20 + 20) << 12) | 1;
        program.program[2] = (0x13 << 26) | (0x02 << 21) | (1 << 19) | ((0x20 + 20) << 12);
        program.program[3] = 0x22 << 26;
        program.descriptors[0] = 0x8 | (0b00_01_10_11 << 5) | (0b00_01_10_11 << 14);
        program.descriptors[1] = 0x4 | (0b00_01_10_11 << 5) | (0b00_01_10_11 << 14);
        program.prepare();
        let mut registers = registers(3);
        registers[REG_SHADER_OUTPUT_TOTAL] = 3;
        registers[REG_SHADER_OUTPUT_MAP] = 0x0302_0100;
        registers[REG_SHADER_OUTPUT_MAP + 2] = 0x1F1F_0D0C;
        let at = |x: f32, shared: f32| {
            let mut unit = program.clone();
            unit.float_uniforms[0] = [1.0, 0.0, 0.0, x];
            unit.float_uniforms[20] = [shared, 0.0, 0.0, 0.0];
            unit
        };
        let mut interpolation = Interpolation::default();
        for (x, shared) in [(0.0, 0.3), (0.1, 5.0)] {
            if let Some(between) = interpolation.draw(&registers, &at(x, shared), None, true) {
                interpolation.give_back(between);
            }
            interpolation.frame_done();
        }
        let between = interpolation.draw(&registers, &at(0.2, -5.0), None, true).expect("its place moved");
        assert!((between[0][3] - 0.15).abs() < 1e-6);
        assert_eq!(between[20][0], -5.0, "the shared one as the frame has it");
        interpolation.give_back(between);
        assert_eq!(interpolation.frame_done().jumped, 0);
        assert!(interpolation.draw(&registers, &at(0.2, 6.0), None, true).is_none(), "only the shared one changed, and jumped");
    }

    /// a model going on like it went moves in between however fast, thru zero too, once it's moved a frame, its first move that fast jumps
    #[test]
    fn going_on_as_before_moves_however_fast() {
        let mut interpolation = Interpolation::default();
        let mut moved = Vec::new();
        for x in [-16.3, -5.7, 5.1, 16.2, 27.5] {
            let between = interpolation.draw(&registers(3), &unit(x), None, true);
            moved.push(between.is_some());
            if let Some(between) = between {
                interpolation.give_back(between);
            }
            interpolation.frame_done();
        }
        assert_eq!(moved, [false, false, true, true, true], "nothing before, then the first move jumps");
    }

    /// a shared row that jumps while the rest of its block moves (a bone turning fast, Ultra Moon's limbs) moves w/ it,
    /// halfway like the other rows of its matrix instead of as the frame has it, and the draw counts as a jump
    #[test]
    fn a_shared_row_that_jumps_moves_with_its_block() {
        // o0 = c[a0.x + 20] . v0, o2 = c[a0.x + 20], so c20 and up are shared
        let mut program = ShaderUnit::new();
        program.program[0] = (0x02 << 26) | (1 << 19) | ((0x20 + 20) << 12);
        program.program[1] = (0x13 << 26) | (0x02 << 21) | (1 << 19) | ((0x20 + 20) << 12);
        program.program[2] = 0x22 << 26;
        program.descriptors[0] = 0xF | (0b00_01_10_11 << 5) | (0b00_01_10_11 << 14);
        program.prepare();
        let mut registers = registers(3);
        registers[REG_SHADER_OUTPUT_TOTAL] = 3;
        registers[REG_SHADER_OUTPUT_MAP] = 0x0302_0100;
        registers[REG_SHADER_OUTPUT_MAP + 2] = 0x1F1F_0D0C;
        // a bone, rows c20 and c21 turn steadily, c22 turns slow then fast (none of them round, see steps)
        let at = |t: f32, turn: f32| {
            let mut unit = program.clone();
            unit.float_uniforms[20] = [0.9, 0.1 * t, -0.3, 10.1 + 1.3 * t];
            unit.float_uniforms[21] = [0.1 * t, 0.95, 0.2, 5.0];
            unit.float_uniforms[22] = [0.3, -0.2, turn, 7.0];
            unit
        };
        let mut interpolation = Interpolation::default();
        for (t, turn) in [(0.0, 0.8), (1.0, 0.75)] {
            if let Some(between) = interpolation.draw(&registers, &at(t, turn), None, true) {
                interpolation.give_back(between);
            }
            interpolation.frame_done();
        }
        let between = interpolation.draw(&registers, &at(2.0, -0.6), None, true).expect("the bone moved");
        assert!((between[20][3] - 12.05).abs() < 1e-5, "the steady rows halfway");
        assert!((between[22][2] - 0.075).abs() < 1e-6, "the row that jumped halfway too, not as the frame has it");
        interpolation.give_back(between);
        assert_eq!(interpolation.frame_done().jumped, 1, "and it counts as a jump");
    }

    /// a draw that jumps frame after frame (a batch of sprites sorted fresh each frame) gets drawn as is and
    /// counts apart, the frame's still smooth for the rest of its draws
    /// one that jumps after moving counts as a jump
    #[test]
    fn draws_that_keep_jumping_count_apart() {
        let mut interpolation = Interpolation::default();
        let mut frame = |batch: f32, model: f32| {
            let batch = interpolation.draw(&registers(3), &unit(batch), None, true);
            let model = interpolation.draw(&registers(4), &unit(model), None, true);
            for between in [batch, model].into_iter().flatten() {
                interpolation.give_back(between);
            }
            interpolation.frame_done()
        };
        frame(0.0, 0.0);
        frame(5.0, 0.1);
        assert_eq!(frame(-5.0, 0.2), Matches { draws: 2, matched: 2, moved: 1, jumped: 0, jumping: 1 });
        let matches = frame(5.0, 0.3);
        assert!(matches.smooth() && matches.jumping == 1);
        assert_eq!(frame(-5.0, 9.0).jumped, 1, "the model jumped after moving");
        // an animation stepping every other frame
        let mut interpolation = Interpolation::default();
        let jumps: Vec<(u32, u32)> = [0.0, 0.0, 5.0, 5.0, 10.0, 10.0, 15.0]
            .into_iter()
            .map(|x| {
                if let Some(between) = interpolation.draw(&registers(3), &unit(x), None, true) {
                    interpolation.give_back(between);
                }
                let matches = interpolation.frame_done();
                (matches.jumped, matches.jumping)
            })
            .collect();
        assert_eq!(jumps, [(0, 0), (0, 0), (1, 0), (0, 0), (0, 1), (0, 0), (0, 1)]);
    }

    /// a model drawn twice (the two 3D eyes) in the other order the next frame matches the draw nearest it, not the one in its place
    #[test]
    fn draws_drawn_the_other_way_round_match_the_nearest() {
        let mut interpolation = Interpolation::default();
        interpolation.draw(&registers(3), &unit(-3.7), None, true);
        interpolation.draw(&registers(3), &unit(3.7), None, true);
        interpolation.frame_done();
        let right = interpolation.draw(&registers(3), &unit(3.8), None, true).expect("the right eye");
        assert!((right[0][3] - 3.75).abs() < 1e-6);
        interpolation.give_back(right);
        let left = interpolation.draw(&registers(3), &unit(-3.6), None, true).expect("the left eye");
        assert!((left[0][3] + 3.65).abs() < 1e-6);
        interpolation.give_back(left);
        assert_eq!(interpolation.frame_done(), Matches { draws: 2, matched: 2, moved: 2, jumped: 0, jumping: 0 });
    }

    /// a draw whose uniforms jump, like a matrix does when the camera cuts or a flag kept in a float flips,
    /// gets drawn as is, and a frame where most of them jump isn't smooth
    #[test]
    fn jumps_are_not_drawn_in_between() {
        let mut interpolation = Interpolation::default();
        interpolation.draw(&registers(3), &unit(100.0), None, true);
        interpolation.draw(&registers(4), &unit(0.0), None, true);
        interpolation.frame_done();
        let between = interpolation.draw(&registers(3), &unit(120.0), None, true).expect("a fifth of its distance");
        interpolation.give_back(between);
        assert!(interpolation.draw(&registers(4), &unit(1.0), None, true).is_none(), "a flag flipped");
        let matches = interpolation.frame_done();
        assert_eq!(matches, Matches { draws: 2, matched: 2, moved: 1, jumped: 1, jumping: 0 });
        assert!(!matches.smooth());
        interpolation.draw(&registers(3), &unit(200.0), None, true);
        assert_eq!(interpolation.frame_done().jumped, 1, "five sixths of its distance");
    }

    /// a draw thru a geometry shader gets drawn as is and never matches one w/o it
    #[test]
    fn geometry_shaders_are_drawn_as_they_are() {
        let mut interpolation = Interpolation::default();
        let geometry = unit(0.0);
        interpolation.draw(&registers(3), &unit(0.0), Some(&geometry), true);
        interpolation.frame_done();
        assert!(interpolation.draw(&registers(3), &unit(0.2), None, true).is_none(), "no geometry stage");
        assert!(interpolation.draw(&registers(3), &unit(0.2), Some(&geometry), true).is_none());
        assert_eq!(interpolation.frame_done(), Matches { draws: 2, matched: 1, moved: 0, jumped: 0, jumping: 0 });
    }

    /// only the uniforms that place the vertices move in between,
    /// a texture's offset into a sprite sheet stays as the frame has it, and its jumping doesn't count
    #[test]
    fn only_what_places_the_vertices_moves() {
        // o0 = c0 . v0, o2 = c1, w/ o0 the position and o2 a texture's coords
        let mut program = ShaderUnit::new();
        program.program[0] = (0x02 << 26) | (0x20 << 12);
        program.program[1] = (0x13 << 26) | (0x02 << 21) | (0x21 << 12);
        program.program[2] = 0x22 << 26;
        program.descriptors[0] = 0xF | (0b00_01_10_11 << 5) | (0b00_01_10_11 << 14);
        program.prepare();
        let mut registers = registers(3);
        registers[REG_SHADER_OUTPUT_TOTAL] = 3;
        registers[REG_SHADER_OUTPUT_MAP] = 0x0302_0100;
        registers[REG_SHADER_OUTPUT_MAP + 2] = 0x1F1F_0D0C;
        let at = |x: f32, sprite: f32| {
            let mut unit = program.clone();
            unit.float_uniforms[0] = [1.0, 0.0, 0.0, x];
            unit.float_uniforms[1] = [sprite, 0.0, 0.0, 0.0];
            unit
        };
        let mut interpolation = Interpolation::default();
        interpolation.draw(&registers, &at(0.0, 0.25), None, true);
        interpolation.frame_done();
        let between = interpolation.draw(&registers, &at(0.4, 0.5), None, true).expect("moved");
        assert_eq!(between[0], [1.0, 0.0, 0.0, 0.2]);
        assert_eq!(between[1], [0.5, 0.0, 0.0, 0.0], "the next sprite, not half of each");
        interpolation.give_back(between);
        interpolation.frame_done();
        assert!(interpolation.draw(&registers, &at(0.4, 0.75), None, true).is_none(), "only the sprite changed");
        interpolation.frame_done();
        assert!(interpolation.draw(&registers, &at(0.6, 9.0), None, true).is_some(), "the sprite's jump does not count");
    }

    /// uniforms the coords may read thru an addr register too (a block holding both a sprite's place and its
    /// offset into its sheet) move except for steps between round values, the offsets'
    #[test]
    fn shared_uniforms_move_but_for_round_steps() {
        // o0 = c[a0.x + 20] . v0, o2 = c[a0.x + 20]
        let mut program = ShaderUnit::new();
        program.program[0] = (0x02 << 26) | (1 << 19) | ((0x20 + 20) << 12);
        program.program[1] = (0x13 << 26) | (0x02 << 21) | (1 << 19) | ((0x20 + 20) << 12);
        program.program[2] = 0x22 << 26;
        program.descriptors[0] = 0xF | (0b00_01_10_11 << 5) | (0b00_01_10_11 << 14);
        program.prepare();
        let mut registers = registers(3);
        registers[REG_SHADER_OUTPUT_TOTAL] = 3;
        registers[REG_SHADER_OUTPUT_MAP] = 0x0302_0100;
        registers[REG_SHADER_OUTPUT_MAP + 2] = 0x1F1F_0D0C;
        let at = |x: f32| {
            let mut unit = program.clone();
            unit.float_uniforms[20] = [1.0, 0.0, 0.0, x];
            unit
        };
        let mut interpolation = Interpolation::default();
        interpolation.draw(&registers, &at(0.25), None, true);
        interpolation.frame_done();
        assert!(interpolation.draw(&registers, &at(0.5), None, true).is_none(), "a step between round values");
        interpolation.frame_done();
        interpolation.draw(&registers, &at(0.3), None, true);
        interpolation.frame_done();
        let between = interpolation.draw(&registers, &at(0.4), None, true).expect("a move");
        assert!((between[20][3] - 0.35).abs() < 1e-6);
    }
}
