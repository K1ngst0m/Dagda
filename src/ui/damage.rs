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
    pulses: std::collections::HashMap<u32, Vec<Pixmap>>,
    bytes: usize,
    phase: u32,
    hit: bool,
    active: usize,
    tracking: bool,
    replay: bool,
    partial: bool,
    sparse: bool,
    occupied: Option<Vec<[u32; 4]>>,
    changes: Option<Vec<[u32; 4]>>,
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

impl Damage {
    fn copy_cycle(&self, canvas: &mut Pixmap) {
        let parts = &self.pulses[&self.phase];
        let (width, height) = (canvas.width(), canvas.height());
        for (&a, part) in self.regions.iter().zip(parts) {
            let [l, t, r, b] = pixels(a, width, height);
            for (y, src) in (t..b).zip(part.pixels().chunks_exact((r - l) as usize)) {
                let pos = y * width;
                canvas.pixels_mut()[(pos + l) as usize..(pos + r) as usize].copy_from_slice(src);
            }
        }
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
    pub fn intersects(&self, [x, y, w, h]: [i32; 4]) -> bool {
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

fn pixels([l, t, r, b]: [u32; 4], width: u32, height: u32) -> [u32; 4] {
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

    fn patchable(&self, game: &Game) -> bool {
        let v = game.view;
        if v.field_prompt
            || game.choices.is_some()
            || game.skill_change.is_some()
            || game.partner_offer.is_some()
            || !self.motion.steady()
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
                            && matches!(b.mode, 1 | 8 | 18 | 19)
                            && b.spent_mp == 0
                            && b.impacts.iter().all(|&v| v == 0)
                    })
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
        let track = !keyboard && self.patchable(game);
        let damage = &mut self.damage;
        damage.replay = track && damage.tracking && same;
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
        // Replayed animations already supply their own exact regions.
        // Forget full-paint coverage before any pulse extends beyond it.
        if damage.replay {
            damage.sparse = false;
            damage.occupied = None;
        }
        damage.active = 0;
        damage.phase = self.motion.pulse().to_bits();
        damage.hit = damage.replay && damage.pulses.contains_key(&damage.phase);
        damage.tracking = track;
        if damage.hit && damage.live.is_empty() {
            damage.copy_cycle(&mut self.canvas);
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
        damage.pulses.clear();
        damage.bytes = 0;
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
        }
        true
    }

    pub(super) fn finish_paint(&mut self) -> bool {
        let damage = &mut self.damage;
        if damage.sparse {
            let current = coverage(&self.canvas);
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
            let extra: usize = damage.backdrops.iter().map(|im| im.data().len()).sum();
            if !damage.hit && damage.bytes + extra <= 64 << 20 {
                let parts = damage
                    .regions
                    .iter()
                    .map(|&a| {
                        let [l, t, r, b] = pixels(a, width, height);
                        let rect = tiny_skia::IntRect::from_xywh(l as i32, t as i32, r - l, b - t)
                            .unwrap();
                        image.clone_rect(rect).unwrap()
                    })
                    .collect();
                damage.pulses.insert(damage.phase, parts);
                damage.bytes += extra;
            }
            let area = if damage.hit {
                damage.copy_cycle(&mut self.canvas);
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
