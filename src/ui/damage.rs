//! A menu at rest still animates its selection and the acting party member.
//! Keep the composited canvas and replay the original painter into a scratch
//! surface. Only copy the changing rectangles back. This preserves the order
//! and rounding of the layers above AND below the glow, including adjacent rows.
use super::*;

#[derive(Default)]
pub(super) struct Damage {
    scratch: Option<Pixmap>,
    regions: Vec<[u32; 4]>,
    backdrops: Vec<Pixmap>,
    // The selection pulse is periodic. Conditions and the golden portrait
    // have independent clocks, so keep painting them even on a cache hit.
    live: Vec<[u32; 4]>,
    pulses: Pulses,
    phase: u32,
    hit: bool,
    active: usize,
    tracking: bool,
    replay: bool,
    partial: bool,
    sparse: bool,
    bounds: Option<Bands>,
    occupied: Option<Vec<[u32; 4]>>,
    changes: Option<Vec<[u32; 4]>>,
}

// Collect bounds as the painters run, including the full radius of
// rotated arrows and the ink beyond a glyph's text box. Direct writes
// inside map panels and portraits stay within their opaque backplates.
struct Bands {
    size: (u32, u32),
    rows: Vec<[u32; 4]>,
}

const ROWS: u32 = 32;

impl Bands {
    fn new(canvas: &Pixmap) -> Self {
        let (w, h) = (canvas.width(), canvas.height());
        Self {
            size: (w, h),
            rows: (0..h)
                .step_by(ROWS as usize)
                .map(|y| [w, y, 0, h.min(y + ROWS)])
                .collect(),
        }
    }

    fn include(&mut self, [l, t, r, b]: [u32; 4]) {
        if l >= r || t >= b {
            return;
        }
        for row in &mut self.rows[(t / ROWS) as usize..b.div_ceil(ROWS) as usize] {
            row[0] = row[0].min(l);
            row[2] = row[2].max(r);
        }
    }

    fn include_rect(&mut self, [x, y, w, h]: [i32; 4]) {
        let clip = |v: i32, n| v.clamp(0, n as i32) as u32;
        let area = [
            clip(x - 1, W),
            clip(y - 1, H),
            clip(x + w + 1, W),
            clip(y + h + 1, H),
        ];
        self.include(pixels(area, self.size.0, self.size.1));
    }
}

// A moving HUD may change every frame, but most of the window
// stays fully transparent. Derive coverage from the actual pixels so
// labels, moving prompts and the antialiased fringe are all included.
fn coverage(canvas: &Pixmap) -> Vec<[u32; 4]> {
    const ROWS: usize = 32;
    // Find the first nonempty 64-pixel chunk. Keep the last short
    // chunk too, including at fractional scales and odd window widths.
    fn first(bytes: &[u8], reverse: bool) -> Option<usize> {
        const BLOCK: usize = 64 * 4;
        let zero = &[0; BLOCK];
        let start = if reverse {
            bytes.rchunks_exact(BLOCK).position(|b| b != zero)
        } else {
            bytes.chunks_exact(BLOCK).position(|b| b != zero)
        };
        if let Some(i) = start {
            return Some(i * BLOCK);
        }
        let aligned = bytes.len() / BLOCK * BLOCK;
        let tail = if reverse {
            &bytes[..bytes.len() - aligned]
        } else {
            &bytes[aligned..]
        };
        tail.iter().any(|&b| b != 0).then_some(aligned)
    }
    let stride = canvas.width() as usize * 4;
    // Compare a complete empty row in one pass. For a partially
    // drawn band discard only the pixels known to be inside its span.
    static ZERO: [u8; 65536] = [0; 65536];
    let mut boxes = Vec::new();
    for (band, lines) in canvas.data().chunks(ROWS * stride).enumerate() {
        let (mut left, mut right) = (stride, 0);
        for row in lines.chunks_exact(stride) {
            // No need to inspect the part we already know will be sent.
            if right == 0 && stride <= ZERO.len() && row == &ZERO[..stride] {
                continue;
            }
            if let Some(l) = first(&row[..left], false) {
                left = l;
            } else if right == 0 {
                continue;
            }
            if let Some(r) = first(&row[right.max(left)..], true) {
                right = stride - r;
            }
        }
        if left < right {
            let y = band * ROWS;
            boxes.push([
                (left / 4) as u32,
                y as u32,
                (right / 4) as u32,
                (y + lines.len() / stride) as u32,
            ]);
        }
    }
    boxes
}

#[test]
fn painted_bands_cover_ink_rotation_and_clipped_rectangles() {
    let page = Pixmap::new(1920, 1080).unwrap();
    let mut damage = Damage {
        bounds: Some(Bands::new(&page)),
        ..Damage::default()
    };
    damage.begin_draw([-20, -8, 30, 24]);
    damage.rotated([1260, 707, 20, 13], 1270, 714);
    damage.include_pixels([90, 63, 110, 66]);
    damage.include_pixels([1920, 1080, 0, 0]); // blank glyph
    let rows = &damage.bounds.as_ref().unwrap().rows;
    assert_eq!(rows[0], [0, 0, 17, 32]);
    assert_eq!(rows[1], [90, 32, 110, 64]);
    assert_eq!(rows[2], [90, 64, 110, 96]);
    assert!(rows[3][0] >= rows[3][2]);
    assert_eq!(rows.last().unwrap()[2..], [1920, 1080]);
    damage.bitmap_text();
    assert!(damage.bounds.is_none());
}

#[test]
fn sparse_bands_include_edges_and_partial_rows() {
    for w in [1, 63, 64, 65, 129, 191, 192, 193, 3840] {
        let mut page = Pixmap::new(w, 71).unwrap();
        assert!(coverage(&page).is_empty());
        for (x, y) in [(w / 2, 7), (w - 1, 9), (0, 31), (w - 1, 70)] {
            page.data_mut()[((y * w + x) * 4 + 3) as usize] = 1;
            let mut restored = page.clone();
            for [l, t, r, b] in coverage(&page) {
                assert!(l < r && r <= w && t < b && b <= 71 && (t == 0 || t == 64));
                for row in t..b {
                    restored.data_mut()[((row * w + l) * 4) as usize..((row * w + r) * 4) as usize]
                        .fill(0);
                }
            }
            assert!(restored.data().iter().all(|v| *v == 0));
        }
    }
}

// The animated halo spans an entire portrait or selected row, but most of
// its interior is opaque text and artwork. Keep one full reference and just
// the changed runs of each subsequent phase. Compare the final pixels rather
// than assuming that even a custom atlas has a transparent centre.
#[derive(Default)]
struct Pulses {
    base: Frame,
    frames: std::collections::HashMap<u32, Frame>,
    spares: Vec<Frame>,
    last: Option<u32>,
    bytes: usize,
}

#[derive(Default)]
struct Frame {
    runs: Vec<Run>,
    data: Vec<u8>,
}

struct Run {
    canvas: usize,
    base: usize,
    len: usize,
}

impl Frame {
    fn bytes(&self) -> usize {
        self.data.capacity() + self.runs.capacity() * std::mem::size_of::<Run>()
    }

    fn push(&mut self, src: &[u8], canvas: usize, base: usize) {
        self.runs.push(Run {
            canvas,
            base,
            len: src.len(),
        });
        self.data.extend_from_slice(src);
    }

    fn difference(&self, canvas: &[u8], mut out: Self) -> Self {
        out.data.clear();
        out.runs.clear();
        for row in &self.runs {
            let current = &canvas[row.canvas..][..row.len];
            let original = &self.data[row.base..][..row.len];
            if current == original {
                continue;
            }
            const BLOCK: usize = 64;
            let mut start = None;
            let (blocks, tail) = current.as_chunks::<BLOCK>();
            let (base, rest) = original.as_chunks::<BLOCK>();
            for (n, (a, b)) in blocks.iter().zip(base).enumerate() {
                let at = n * BLOCK;
                if a != b {
                    start.get_or_insert(at);
                } else if let Some(l) = start.take() {
                    out.push(&current[l..at], row.canvas + l, row.base + l);
                }
            }
            if let Some(l) = start {
                out.push(&current[l..], row.canvas + l, row.base + l);
            } else if tail != rest {
                let l = blocks.len() * BLOCK;
                out.push(tail, row.canvas + l, row.base + l);
            }
        }
        out.data.shrink_to_fit();
        out.runs.shrink_to_fit();
        out
    }
}

impl Pulses {
    // Changing the cursor invalidates every pixel, but the following
    // selection needs similarly sized deltas. Recycle just their storage
    // for this battle. Never carry a phase across a layout change.
    fn reset(&mut self, battle: bool) {
        if !battle {
            *self = Self::default();
            return;
        }
        self.last = None;
        self.spares.extend(
            self.frames
                .drain()
                .filter_map(|(_, frame)| (frame.bytes() != 0).then_some(frame)),
        );
        self.base = Frame::default();
        self.bytes = 0;
    }

    fn remember(&mut self, phase: u32, image: &Pixmap, regions: &[[u32; 4]], live: &[[u32; 4]]) {
        const LIMIT: usize = 64 << 20;
        self.last = None;
        if self.bytes >= LIMIT {
            return;
        }
        let next = if self.frames.is_empty() {
            for &area in regions {
                // Live overlays are repainted on every hit, even when they
                // overlap a cached pulse. They need no reference of their own.
                if live.contains(&area) {
                    continue;
                }
                let [l, t, r, b] = pixels(area, image.width(), image.height());
                let len = (r - l) as usize * 4;
                if self.base.data.len() + len * (b - t) as usize > LIMIT {
                    self.base = Frame::default();
                    self.bytes = LIMIT;
                    return;
                }
                for y in t..b {
                    let start = (y * image.width() + l) as usize * 4;
                    self.base
                        .push(&image.data()[start..][..len], start, self.base.data.len());
                }
            }
            self.base.data.shrink_to_fit();
            self.bytes = self.base.bytes();
            Frame::default()
        } else {
            self.base
                .difference(image.data(), self.spares.pop().unwrap_or_default())
        };
        // Cached phases take priority over empty storage within the same cap.
        let mut used =
            self.bytes + next.bytes() + self.spares.iter().map(Frame::bytes).sum::<usize>();
        while used > LIMIT {
            let Some(spare) = self.spares.pop() else {
                break;
            };
            used -= spare.bytes();
        }
        if self.bytes + next.bytes() <= LIMIT {
            self.bytes += next.bytes();
            self.frames.insert(phase, next);
            self.last = Some(phase);
        } else {
            if self.frames.is_empty() {
                self.base = Frame::default();
            }
            self.bytes = LIMIT;
        }
    }

    fn apply(&mut self, phase: u32, image: &mut Pixmap) {
        // The previous phase and this phase can touch disjoint pixels.
        // An uncached predecessor requires restoring the entire reference.
        let canvas = image.data_mut();
        let old = self.last.map_or(&self.base, |k| &self.frames[&k]);
        let next = &self.frames[&phase];
        // Runs are ordered in the packed reference even if the canvas
        // rectangles overlap. Do not restore a span that will be completely
        // overwritten by the incoming phase.
        let mut upcoming = next.runs.iter().peekable();
        for r in &old.runs {
            while upcoming.next_if(|n| n.base + n.len <= r.base).is_some() {}
            if upcoming
                .peek()
                .is_some_and(|n| n.base <= r.base && r.base + r.len <= n.base + n.len)
            {
                continue;
            }
            canvas[r.canvas..][..r.len].copy_from_slice(&self.base.data[r.base..][..r.len]);
        }
        let mut src = next.data.as_slice();
        for r in &next.runs {
            canvas[r.canvas..][..r.len].copy_from_slice(&src[..r.len]);
            src = &src[r.len..];
        }
        self.last = Some(phase);
    }
}

impl Damage {
    /// All pixels are known to be transparent. Keep upload history
    /// separate from the CPU's list of areas to clear before painting.
    pub(super) fn clear_canvas(&mut self) {
        self.occupied = Some(Vec::new());
    }

    pub fn replaying(&self) -> bool {
        self.replay
    }
    fn active_areas(&self) -> &[[u32; 4]] {
        if self.hit {
            &self.live
        } else {
            &self.regions[..self.active]
        }
    }
    pub fn clip(&self, canvas: &Pixmap) -> Option<[usize; 4]> {
        if !self.hit {
            return None;
        }
        let mut bounds = [canvas.width(), canvas.height(), 0, 0];
        for &area in &self.live {
            let [l, t, r, b] = pixels(area, canvas.width(), canvas.height());
            bounds = [
                bounds[0].min(l),
                bounds[1].min(t),
                bounds[2].max(r),
                bounds[3].max(b),
            ];
        }
        Some(bounds.map(|v| v as usize))
    }
    pub fn hits(&self, canvas: &Pixmap, [x, y, r, b]: [u32; 4]) -> bool {
        !self.replay
            || self.active_areas().iter().any(|&area| {
                let [left, top, right, bottom] = pixels(area, canvas.width(), canvas.height());
                left < r && top < b && x < right && y < bottom
            })
    }
    pub fn include_pixels(&mut self, bounds: [u32; 4]) {
        if let Some(bands) = &mut self.bounds {
            bands.include(bounds);
        }
    }

    pub fn bitmap_text(&mut self) {
        // The original bitmap font applies its own transform and shadow.
        // Use the full coverage scan when a string falls back to that font.
        self.bounds = None;
    }

    pub fn rotated(&mut self, [x, y, w, h]: [i32; 4], cx: i32, cy: i32) {
        if let Some(bands) = &mut self.bounds {
            let r = (x - cx).abs().max((x + w - cx).abs()) + (y - cy).abs().max((y + h - cy).abs());
            bands.include_rect([cx - r, cy - r, 2 * r, 2 * r]);
        }
    }

    pub fn begin_draw(&mut self, [x, y, w, h]: [i32; 4]) -> bool {
        if let Some(bands) = &mut self.bounds {
            bands.include_rect([x, y, w, h]);
        }
        !self.replay
            || self.active_areas().iter().any(|&[l, t, r, b]| {
                // One more logical pixel for fractional rasterization.
                x - 1 < r as i32 && x + w + 1 > l as i32 && y - 1 < b as i32 && y + h + 1 > t as i32
            })
    }
    pub fn track(&mut self, canvas: &mut Pixmap, [x, y, w, h]: [i32; 4], live: bool) {
        if !self.tracking {
            return;
        }
        let l = (x - 1).max(0) as u32;
        let t = (y - 1).max(0) as u32;
        let r = ((x + w + 1).max(0) as u32).min(W);
        let b = ((y + h + 1).max(0) as u32).min(H);
        if l >= r || t >= b {
            return;
        }
        let area = [l, t, r, b];
        let (width, height) = (canvas.width(), canvas.height());
        let [left, top, right, bottom] = pixels(area, width, height);
        if !self.replay {
            // Keep exactly the pixels before the first changing layer, not
            // the blended result. Retain positions in the original canvas.
            let rect =
                tiny_skia::IntRect::from_ltrb(left as i32, top as i32, right as i32, bottom as i32)
                    .unwrap();
            self.backdrops.push(canvas.clone_rect(rect).unwrap());
            self.regions.push(area);
            if live {
                self.live.push(area);
            }
            return;
        }
        if self.regions.get(self.active) != Some(&area) {
            // A change of layout invalidates every saved layer above it.
            self.tracking = false;
            return;
        }
        if self.hit && !self.hits(canvas, [left, top, right, bottom]) {
            self.active += 1;
            return;
        }
        let [clip_l, clip_t, clip_r, clip_b] =
            self.clip(canvas)
                .unwrap_or([0, 0, width as usize, height as usize]);
        let stride = width as usize;
        let img = &self.backdrops[self.active];
        for (row, src) in img.pixels().chunks_exact(img.width() as usize).enumerate() {
            let y = row + top as usize;
            if y < clip_t || y >= clip_b {
                continue;
            }
            let dst = &mut canvas.pixels_mut()[y * stride + left as usize..][..src.len()];
            // Earlier animations already painted any intersection. A
            // selection rim can overlap a neighbour's portrait or badge.
            let mut at = clip_l.saturating_sub(left as usize);
            let last = src.len().min(clip_r.saturating_sub(left as usize));
            while at < last {
                let mut end = last;
                let mut skip = at;
                for &prior in &self.regions[..self.active] {
                    let [a, b, c, d] = pixels(prior, width, height);
                    if y < b as usize || y >= d as usize {
                        continue;
                    }
                    let from = a.saturating_sub(left) as usize;
                    let to = c.saturating_sub(left) as usize;
                    if from > at {
                        end = end.min(from);
                    } else {
                        skip = skip.max(to);
                    }
                }
                if at == skip {
                    dst[at..end].copy_from_slice(&src[at..end]);
                    at = end;
                } else {
                    at = skip;
                }
            }
        }
        self.active += 1;
    }
}

pub(super) fn pixels([l, t, r, b]: [u32; 4], width: u32, height: u32) -> [u32; 4] {
    [
        l * width / W,
        t * height / H,
        (r * width).div_ceil(W),
        (b * height).div_ceil(H),
    ]
}

impl Ui {
    pub fn damage(&self) -> Option<Vec<[u32; 4]>> {
        if let Some(changes) = &self.damage.changes {
            return Some(changes.clone());
        }
        self.damage.partial.then(|| {
            self.damage
                .regions
                .iter()
                .map(|&area| pixels(area, self.canvas.width(), self.canvas.height()))
                .collect()
        })
    }

    fn patchable(motion: &anim::Motion, game: &Game) -> bool {
        let v = game.view;
        if v.field_prompt
            || game.choices.is_some()
            || game.skill_change.is_some()
            || game.partner_offer.is_some()
            || motion.closing_effects()
            || !motion.steady()
        {
            return false;
        }
        match v.page {
            Page::Battle => {
                !v.horizontal_party
                    && !crate::actions::speaking(v)
                    && !crate::actions::assist_strip(v)
                    && game.battle.as_ref().is_some_and(|b| {
                        b.visible()
                            // With no command grid the only moving parts are
                            // the tracked portraits and assist meter. During
                            // a team switch the whole party strip also fades.
                            && (matches!(b.mode, 1 | 8 | 18 | 19)
                                || (b.rows.is_empty() && !matches!(b.mode, 35 | 36 | 46..=48)))
                            && b.spent_mp == 0
                            && b.impacts.iter().all(|&v| v == 0)
                    })
            }
            Page::Camp => {
                // The rail moves and fades independently of the party. Only
                // retain its background once both transforms have settled.
                // A Smirk intro can change the number of rotating icons.
                crate::controls::camp_sidebar(v)
                    && motion.reveal() == 1.
                    && game
                        .camp
                        .as_ref()
                        .is_some_and(|c| (1..=6).contains(&c.state))
                    && game
                        .roster
                        .iter()
                        .flatten()
                        .all(|u| motion.smirk_intro(u.id).is_none())
            }
            Page::Load | Page::Save => !matches!(v.mode, 10 | 11 | 21),
            Page::Dialogue | Page::Level => {
                v.mode != crate::dialogue::BATTLE_TUTORIAL
                    && game.results.is_none()
                    && game.settings.is_none()
                    && game.list.is_none()
            }
            Page::Offline | Page::Audio | Page::Difficulty | Page::List => true,
            _ => false,
        }
    }

    pub(super) fn start_paint(&mut self, game: &Game, same: bool, keyboard: bool) -> bool {
        let track = !keyboard && Self::patchable(&self.motion, game);
        let damage = &mut self.damage;
        damage.replay = track && damage.tracking && same;
        // The initial coverage may omit a fully transparent highlight. Keep
        // its entire animated footprint until the first paint of the next
        // page, rather than clearing and uploading a full canvas on exit.
        if damage.replay && !damage.partial {
            if let Some(areas) = &mut damage.occupied {
                let (w, h) = (self.canvas.width(), self.canvas.height());
                areas.extend(damage.regions.iter().map(|&area| pixels(area, w, h)));
            }
        }
        damage.partial = false;
        damage.changes = None;
        damage.sparse = !keyboard
            && self.canvas.height() >= 900
            && match game.view.page {
                Page::Field => game.map.as_ref().is_some_and(|map| !map.open),
                Page::Title
                | Page::Battle
                | Page::Dialogue
                | Page::Load
                | Page::Save
                | Page::Camp => true,
                _ => false,
            };
        if damage.replay {
            damage.sparse = false;
        }
        if damage.replay && damage.regions.is_empty() {
            // A fresh revision still paints normally. A stable screen with
            // no animated regions only needs the compositor transform.
            damage.replay = false;
            damage.partial = true;
            return false;
        }
        damage.bounds = damage.sparse.then(|| Bands::new(&self.canvas));
        damage.active = 0;
        damage.phase = self.motion.pulse().to_bits();
        damage.hit = damage.replay && damage.pulses.frames.contains_key(&damage.phase);
        damage.tracking = track;
        if damage.hit && damage.live.is_empty() {
            damage.pulses.apply(damage.phase, &mut self.canvas);
            damage.replay = false;
            damage.partial = true;
            return false;
        }
        if damage.replay {
            let (width, height) = (self.canvas.width(), self.canvas.height());
            if damage.scratch.is_none() {
                damage.scratch = Pixmap::new(width, height);
            }
            if let Some(image) = &mut damage.scratch {
                std::mem::swap(image, &mut self.canvas);
                return true;
            }
            damage.replay = false;
        }
        damage.regions.clear();
        damage.backdrops.clear();
        damage.live.clear();
        damage
            .pulses
            .reset(game.view.page == Page::Battle && !keyboard);
        damage.hit = false;
        if let Some(areas) = &damage.occupied {
            let stride = self.canvas.width() as usize * 4;
            for &[l, t, r, b] in areas {
                for y in t..b {
                    let row = y as usize * stride;
                    self.canvas.data_mut()[row + l as usize * 4..row + r as usize * 4].fill(0);
                }
            }
        } else {
            self.canvas.data_mut().fill(0);
        }
        if !damage.sparse {
            damage.occupied = None;
            if game.view.page == Page::Hidden
                && !game.view.field_prompt
                && game.choices.is_none()
                && game.skill_change.is_none()
                && game.partner_offer.is_none()
                && !keyboard
            {
                damage.clear_canvas();
            }
        }
        true
    }

    pub(super) fn finish_paint(&mut self) -> bool {
        let damage = &mut self.damage;
        if damage.sparse {
            let current = if let Some(mut bands) = damage.bounds.take() {
                bands.rows.retain(|r| r[0] < r[2]);
                bands.rows
            } else {
                coverage(&self.canvas)
            };
            if let Some(previous) = damage.occupied.replace(current) {
                let mut changes = previous;
                for &area in damage.occupied.as_ref().unwrap() {
                    if !changes.contains(&area) {
                        changes.push(area);
                    }
                }
                damage.changes = Some(changes);
            }
        }
        if damage.replay {
            if !damage.tracking || damage.active != damage.regions.len() {
                *damage = Damage::default();
                return false;
            }
            std::mem::swap(damage.scratch.as_mut().unwrap(), &mut self.canvas);
            let image = damage.scratch.as_ref().unwrap();
            let (width, height) = (self.canvas.width(), self.canvas.height());
            if !damage.hit {
                damage
                    .pulses
                    .remember(damage.phase, image, &damage.regions, &damage.live);
            }
            let area = if damage.hit {
                damage.pulses.apply(damage.phase, &mut self.canvas);
                &damage.live
            } else {
                &damage.regions
            };
            for &area in area {
                let [l, t, r, b] = pixels(area, width, height);
                for y in t..b {
                    let pos = y * width;
                    let range = (pos + l) as usize..(pos + r) as usize;
                    self.canvas.pixels_mut()[range.clone()].copy_from_slice(&image.pixels()[range]);
                }
            }
            damage.partial = true;
            damage.replay = false;
        }
        true
    }
}

#[test]
fn camp_repaints_through_entry_navigation_and_confirmation() {
    let mut game = Game::default();
    game.view.page = Page::Camp;
    game.view.mode = 1;
    game.camp = Some(crate::menu::Camp {
        state: 1,
        ..Default::default()
    });
    let mut motion = anim::Motion::default();
    for tick in 1..=24 {
        if tick == 10 {
            game.view.row = 1;
        }
        motion.tick(&game, tick, tick == 16);
        assert_eq!(
            Ui::patchable(&motion, &game),
            matches!(tick, 8 | 9 | 15 | 23..=24),
            "tick {tick}"
        );
    }
    game.view.mode = 9;
    motion.tick(&game, 25, false);
    assert!(!Ui::patchable(&motion, &game));
    motion.tick(&game, 32, false);
    assert!(Ui::patchable(&motion, &game));
    game.camp.as_mut().unwrap().state = 23;
    assert!(!Ui::patchable(&motion, &game));
}

#[test]
fn pulse_deltas_restore_overlapping_rows_and_partial_blocks() {
    // The regions overlap and the right edge isn't on a cache line.
    let (w, h) = (127, 39);
    let areas = [[0, 0, 840, 600], [400, 180, W, H]];
    let mut phases = Pulses::default();
    let mut frames = Vec::new();
    for (k, (begin, end)) in [(0, 0), (15, 44), (91, 127), (2, 9), (35, 126)]
        .into_iter()
        .enumerate()
    {
        let mut img = Pixmap::new(w, h).unwrap();
        for y in 10..22 {
            for x in begin..end {
                let i = ((y * w + x) * 4) as usize;
                img.data_mut()[i..i + 4].copy_from_slice(&[x as u8, y as u8, k as u8, 255]);
            }
        }
        phases.remember(k as u32, &img, &areas, &[]);
        frames.push(img);
    }
    let mut out = frames.last().unwrap().clone();
    for k in [3, 4, 1, 2, 2, 0, 3] {
        phases.apply(k, &mut out);
        assert!(out.data() == frames[k as usize].data());
    }
    phases.bytes = 64 << 20;
    out = frames[2].clone();
    phases.remember(5, &out, &areas, &[]);
    assert!(!phases.frames.contains_key(&5));
    phases.apply(0, &mut out);
    assert!(out.data() == frames[0].data());
}

#[test]
fn recycled_pulses_follow_the_new_layout_and_reference() {
    let mut pulses = Pulses::default();
    let mut canvas = Pixmap::new(257, 49).unwrap();
    for left in [0, 611, 1044, 13] {
        pulses.reset(true);
        assert!(pulses.frames.is_empty() && pulses.last.is_none());
        let areas = [[left, 0, W, 500], [left + 10, 100, W - 1, 600]];
        let mut expected = Vec::new();
        for (phase, n) in [0, 77, 41, 168, 5].into_iter().enumerate() {
            canvas.data_mut().fill(left as u8);
            for y in 0..30 {
                let end = (y + 1) * 257 * 4;
                canvas.data_mut()[end - n..end].fill(255);
            }
            // A narrower layout can leave untouched bytes outside the
            // tracked regions. Keep those bytes constant for this cycle.
            let l = (left * 257 / W) as usize;
            for row in canvas.data_mut().chunks_exact_mut(257 * 4) {
                row[..4 * l].fill(left as u8);
            }
            pulses.remember(phase as u32, &canvas, &areas, &[]);
            expected.push(canvas.clone());
        }
        for phase in [3, 2, 0, 1, 1, 4, 3] {
            pulses.apply(phase, &mut canvas);
            assert_eq!(canvas.data(), expected[phase as usize].data());
        }
        pulses.reset(true);
        assert!(!pulses.spares.is_empty());
    }
    pulses.reset(false);
    assert!(pulses.spares.is_empty());
}
