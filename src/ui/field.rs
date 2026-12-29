mod pan;
use super::*;
use crate::map::{Atlas, Map, Marker, Room};
pub(super) use pan::Camera;
use zakuro_core::services::hid::PadState as Pad;

#[derive(Clone, Copy)]
struct Plane {
    l: i32,
    t: i32,
    w: i32,
    h: i32,
    zoom: f32,
    cx: i32,
    cy: i32,
}
impl Plane {
    fn screen(self, x: i32, y: i32) -> (i32, i32) {
        (
            self.l + self.w / 2 + ((x - self.cx) as f32 * self.zoom).round() as i32,
            self.t + self.h / 2 + ((y - self.cy) as f32 * self.zoom).round() as i32,
        )
    }
    /// Intersect the bearing from the player with the inset minimap
    /// boundary. Clamping each axis separately would change the bearing.
    fn destination(self, x: i32, y: i32) -> (i32, i32, Option<f32>) {
        let (x, y) = self.screen(x, y);
        if self.contains(x, y, 11) {
            return (x, y, None);
        }
        let (cx, cy) = self.screen(self.cx, self.cy);
        let (dx, dy) = ((x - cx) as f32, (y - cy) as f32);
        let scale = ((self.w / 2 - 22) as f32 / dx.abs()).min((self.h / 2 - 22) as f32 / dy.abs());
        (
            cx + (dx * scale).round() as i32,
            cy + (dy * scale).round() as i32,
            Some((-dx).atan2(dy).to_degrees()),
        )
    }
    // The first view of a multi-site quest should show the full route.
    // Retain integral tile widths so adjacent 64-pixel tiles meet exactly.
    fn overview(mut self, goals: impl Iterator<Item = (i32, i32)>) -> Self {
        let mut left = self.cx;
        let mut right = self.cx;
        let mut top = self.cy;
        let mut bottom = self.cy;
        let mut count = 0;
        for (x, y) in goals {
            left = left.min(x);
            right = right.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
            count += 1;
        }
        if count > 1 {
            let tile = ((self.w - 200) * 64 / (right - left).max(1))
                .min((self.h - 96) * 64 / (bottom - top).max(1))
                .clamp(64, 128);
            self.zoom = tile as f32 / 64.;
            self.cx = (left + right) / 2;
            self.cy = (top + bottom) / 2;
        }
        self
    }

    // Offset only off-map icons, along their edge, keeping the arrows
    // pointed at the original destinations and on-map coordinates exact.
    fn separate(self, pins: &mut [(i32, i32, Option<f32>)]) {
        for i in 0..pins.len() {
            let (x, y, Some(_)) = pins[i] else { continue };
            let horizontal = (y - self.t - self.h / 2).abs() == self.h / 2 - 22;
            let free = |a: i32, b: i32| {
                self.contains(a, b, 21)
                    && pins.iter().enumerate().all(|(j, &(u, v, dir))| {
                        j == i
                            || (j > i && dir.is_some())
                            || (a - u).abs() >= 25
                            || (b - v).abs() >= 25
                    })
            };
            if free(x, y) {
                continue;
            }
            if let Some((u, v)) = (1..self.w.max(self.h))
                .flat_map(|d| [d, -d])
                .map(|d| if horizontal { (x + d, y) } else { (x, y + d) })
                .find(|&(u, v)| free(u, v))
            {
                pins[i].0 = u;
                pins[i].1 = v;
            }
        }
    }

    fn contains(self, x: i32, y: i32, r: i32) -> bool {
        x >= self.l + r && y >= self.t + r && x < self.l + self.w - r && y < self.t + self.h - r
    }
}
fn bounds(map: &Map) -> (i32, i32, i32, i32) {
    let Some(r) = map.rooms.first() else {
        return (map.x - 48, map.y - 48, map.x + 48, map.y + 48);
    };
    let (mut x0, mut y0, mut x1, mut y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
    for r in &map.rooms {
        x0 = x0.min(r.x);
        y0 = y0.min(r.y);
        x1 = x1.max(r.x + r.w);
        y1 = y1.max(r.y + r.h);
    }
    (x0, y0, x1, y1)
}
// The two high bits in the atlas dimensions encode independent flips.
// Scale the long edge to the HUD icon size without widening narrow seals.
fn marker_size(w: i32, h: i32, edge: i32) -> (i32, i32) {
    let (w, h) = (w & 0x7fff, h & 0x7fff);
    let divisor = w.max(h).max(1);
    let scale = |n: i32| ((n * edge + divisor / 2) / divisor).max(1);
    (scale(w), scale(h))
}
fn source(pos: i32, span: i32, encoded: i32) -> i32 {
    let size = encoded & 0x7fff;
    let texel = pos * size / span;
    if encoded & 0x8000 != 0 {
        size - 1 - texel
    } else {
        texel
    }
}
fn expanded(map: &Map) -> Plane {
    if map.world.is_some() {
        let view = Plane {
            l: 192,
            t: 110,
            w: 896,
            h: 478,
            cx: map.x,
            cy: map.y,
            zoom: 2.,
        };
        if map.goal {
            view
        } else {
            view.overview(
                map.markers
                    .iter()
                    .filter(|p| p.kind == 7122)
                    .map(|p| (p.x, p.y)),
            )
        }
    } else {
        let (x0, y0, x1, y1) = bounds(map);
        let same_floor = map.floor == map.home;
        let fit = (844. / (x1 - x0) as f32)
            .min(464. / (y1 - y0) as f32)
            .min(3.);
        let (cx, cy) = if (map.close || map.goal) && same_floor {
            (map.x, map.y)
        } else {
            ((x1 + x0) / 2, (y1 + y0) / 2)
        };
        Plane {
            l: 192,
            t: 110,
            w: 896,
            h: 478,
            cx,
            cy,
            zoom: if map.close {
                (fit * 2.).clamp(2., 5.)
            } else {
                fit
            },
        }
    }
}

// Discovery and atlas lookups depend on room coordinates, not device
// pixels. Group consecutive identical coordinates, keeping both rounds of
// the original nearest-neighbour sampler at fractional DPI and zoom.
fn samples(
    start: i32,
    end: i32,
    origin: i32,
    size: i32,
    scale: f32,
    zoom: f32,
) -> Vec<(usize, usize, i32)> {
    let first = (start.max(origin) as f32 * scale).round() as usize;
    let last = (end.min(origin + size) as f32 * scale).round() as usize;
    if first >= last {
        return Vec::new();
    }
    let texel = |p: usize| {
        let logical = ((p as f32 + 0.5) / scale) as i32;
        ((logical - start) as f32 / zoom) as i32
    };
    let mut spans = Vec::with_capacity(last - first);
    let (mut at, mut src) = (first, texel(first));
    for p in first + 1..last {
        let next = texel(p);
        if next != src {
            spans.push((at, p, src));
            (at, src) = (p, next);
        }
    }
    spans.push((at, last, src));
    spans
}

#[test]
fn terrain_spans_match_clipped_pixel_samples() {
    for scale in [0.5, 1., 1.25, 1.5, 1.926, 2., 3.] {
        for zoom in [0.84, 1., 1.36, 3., 5.] {
            for (a, b) in [
                (-74, 400),
                (10, 30),
                (61, 85),
                (34, 286),
                (280, 389),
                (300, 410),
            ] {
                let spans = samples(a, b, 34, 252, scale, zoom);
                let actual: Vec<_> = spans
                    .into_iter()
                    .flat_map(|(l, r, i)| (l..r).map(move |p| (p, i)))
                    .collect();
                let left = (a.max(34) as f32 * scale).round() as i32;
                let right = (b.min(286) as f32 * scale).round() as i32;
                let expected: Vec<_> = (left..right)
                    .map(|p| {
                        let x = ((p as f32 + 0.5) / scale) as i32;
                        (p as usize, ((x - a) as f32 / zoom) as i32)
                    })
                    .collect();
                assert_eq!(actual, expected);
            }
        }
    }
}

impl Ui {
    pub fn pan_map(&mut self, game: &Game, drag: (f32, f32), recenter: bool) {
        let Some(map) = game
            .map
            .as_ref()
            .filter(|m| m.open && !m.unknown_goal && game.view.page == Page::Field)
        else {
            self.camera = Camera::default();
            return;
        };
        let atlas = game.atlas.as_ref().filter(|a| a.id == map.id);
        if self
            .camera
            .project(map, atlas, expanded(map), drag, recenter)
        {
            self.invalidate();
        }
    }

    fn terrain(&mut self, map: &Map, r: &Room, atlas: &Atlas, view: Plane) {
        let (left, top) = view.screen(r.x, r.y);
        let (right, bottom) = view.screen(r.x + r.w, r.y + r.h);
        let tint = if r.cat == map.cat || map.floor != map.home {
            [136, 203, 208, 255]
        } else {
            [71, 101, 109, 255]
        };
        let (kx, ky) = self.density();
        let cols = samples(left, right, view.l, view.w, kx, view.zoom);
        let rows = samples(top, bottom, view.t, view.h, ky, view.zoom);
        if cols.is_empty() || rows.is_empty() {
            return;
        }
        let stride = self.canvas.width() as usize;
        let buf = self.canvas.data_mut().as_chunks_mut::<4>().0;
        for (t, b, dy) in rows {
            let mut cell = None;
            let mut seen = false;
            for &(l, end, dx) in &cols {
                if cell != Some(dx / 24) {
                    cell = Some(dx / 24);
                    seen = !r.fog
                        || map.explored.contains(&(
                            r.cat,
                            r.x + (dx / 24) * 24,
                            r.y + (dy / 24) * 24,
                        ));
                }
                if seen && r.path(atlas, dx, dy) {
                    for y in t..b {
                        buf[y * stride + l..y * stride + end].fill(tint);
                    }
                }
            }
        }
    }
    fn connections(&mut self, map: &Map, atlas: &Atlas, view: Plane) {
        for item in &map.features {
            let [x, y, w, h] = item.rect;
            let (left, top) = view.screen(x, y);
            let (right, bottom) = view.screen(x + w, y + h);
            let x0 = left.max(view.l);
            let y0 = top.max(view.t);
            let x1 = right.min(view.l + view.w);
            let y1 = bottom.min(view.t + view.h);
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            if item.gate {
                if (x0, y0, x1, y1) == (left, top, right, bottom) {
                    self.art(
                        "seal",
                        item.crop,
                        [left, top, right - left, bottom - top],
                        0xffffff,
                        1.,
                    );
                }
                continue;
            }
            let [u, v, sw, sh] = item.crop;
            let (kx, ky) = self.density();
            let stride = self.canvas.width() as usize;
            let xs = |x: i32| (x as f32 * kx).round() as i32;
            let ys = |y: i32| (y as f32 * ky).round() as i32;
            let buf = self.canvas.data_mut();
            for py in ys(y0)..ys(y1) {
                let y = ((py as f32 + 0.5) / ky) as i32;
                let sy = v + source(y - top, bottom - top, sh);
                for px in xs(x0)..xs(x1) {
                    let x = ((px as f32 + 0.5) / kx) as i32;
                    let sx = u + source(x - left, right - left, sw);
                    if let Some(rgb) = atlas.pixel(sx, sy) {
                        let p = (py as usize * stride + px as usize) * 4;
                        buf[p..p + 4].copy_from_slice(&rgb);
                    }
                }
            }
        }
    }
    pub fn toggle_minimap(&mut self) {
        self.close_minimap = !self.close_minimap;
        self.invalidate();
    }
    pub(super) fn field(&mut self, game: &Game) {
        // The scan report occupies the right side of the scene. Keep the
        // chart above the hunter's head until the map is interactive again.
        const SCAN_LEFT: i32 = 34;
        const SCAN_TOP: i32 = 62;
        const SCAN_HEIGHT: i32 = 104;
        let Some(map) = game.map.as_ref() else {
            self.active = false;
            return;
        };
        let big = map.open;
        let local = !big && map.world.is_none() && map.scanning.is_none();
        // Relic totals and the crawl camera take over the chart area.
        // Neither modal needs the map or a separate control strip.
        if !big
            && !game.view.field_prompt
            && map.scanning.is_none()
            && matches!(
                map.keys,
                crate::map::FieldKeys::Confirm | crate::map::FieldKeys::Crawl
            )
        {
            self.active = false;
            return;
        }
        let show_keys = !game.view.field_prompt
            && (!map.keys.exploration() || self.motion.inspecting())
            && map.keys != crate::map::FieldKeys::Off;
        let view = if big {
            let (cx, cy) = self.camera.position();
            Plane {
                cx,
                cy,
                ..expanded(map)
            }
        } else {
            let (l, t) = if map.scanning.is_some() {
                (SCAN_LEFT, SCAN_TOP)
            } else {
                crate::map::FieldKeys::CHART
            };
            Plane {
                l,
                t,
                w: 252,
                h: if map.scanning.is_some() {
                    SCAN_HEIGHT
                } else {
                    192
                },
                cx: map.x,
                cy: map.y,
                zoom: if local && self.close_minimap {
                    1.25
                } else if map.world.is_some() {
                    1.
                } else {
                    0.84
                },
            }
        };
        let Plane { l, t, w, h, .. } = view;
        let border = if big {
            105
        } else if !show_keys && map.scanning.is_none() {
            50
        } else {
            82
        };
        let inset = if !big && self.motion.banner { 40 } else { 0 };
        self.panel(l - 5, t - 45 + inset, w + 10, h + border - inset);
        self.rect(l - 5, t - 45 + inset, w + 10, 2, RULE);
        self.rect(l - 5, t - 45 + inset, 49, 3, AQUA);
        if big && map.unknown_goal {
            self.art(
                "mapper",
                [32, 141, 39, 13],
                [l + 8, t - 36, 90, 30],
                0xffffff,
                1.,
            );
            self.shade(l, t, w, h, 0x09101e, 105);
            self.shade(l + 106, t + h / 2 - 35, w - 212, 70, 0x110300, 237);
            for y in [t + h / 2 - 35, t + h / 2 + 34] {
                self.rect(l + 106, y, w - 212, 2, 0x972522);
            }
            self.center(
                l + 120,
                t + h / 2 + 10,
                w - 240,
                30.,
                0xff6140,
                crate::i18n::MAPPER_DESTINATION_UNKNOWN,
            );
            self.mapper_bar(map, view);
            return;
        }
        if big || !self.motion.banner {
            self.label(
                l + 7,
                t - 16,
                if big { 26. } else { 18. },
                LIGHT,
                true,
                &game.area,
                if !big {
                    w - 14
                } else if map.world.is_some() {
                    w - 372
                } else {
                    w - 202
                },
            );
        }
        self.shade(l, t, w, h, 0x09101e, 155);
        let origin = view.screen(0, 0);
        let step = (view.zoom * 24.).round().max(16.) as i32;
        for n in ((origin.0 - l).rem_euclid(step)..w).step_by(step as usize) {
            self.shade(l + n, t, 1, h, 0x5792a5, 77)
        }
        for n in ((origin.1 - t).rem_euclid(step)..h).step_by(step as usize) {
            self.shade(l, t + n, w, 1, 0x5792a5, 77)
        }
        if let Some(atlas) = game.atlas.as_ref().filter(|a| a.id == map.id) {
            for room in &map.rooms {
                self.terrain(map, room, atlas, view);
            }
            self.connections(map, atlas, view);
        }
        if let Some(world) = &map.world {
            if let Some(key) = assets::region_key(map.id) {
                for &(tx, ty) in &world.visible {
                    let (ax, ay) = view.screen(tx, ty);
                    let (bx, by) = view.screen(tx + 64, ty + 64);
                    let span = bx - ax;
                    let left = ax.max(l);
                    let up = ay.max(t);
                    let width = bx.min(l + w) - left;
                    let height = by.min(t + h) - up;
                    if width > 0 && height > 0 {
                        let col = (left - ax) * 64 / span;
                        let row = (up - ay) * 64 / span;
                        self.art(
                            key,
                            [
                                tx + col,
                                ty + row,
                                (width * 64 / span).max(1),
                                (height * 64 / span).max(1),
                            ],
                            [left, up, width, height],
                            0xffffff,
                            1.,
                        );
                    }
                }
            }
        }
        // Only the local travel view follows the player. Panning and
        // switching layers on the large map must keep absolute positions.
        let tracked = |m: &&Marker| {
            m.kind == 7122
                && !big
                && !map.goal
                && !map.unknown_goal
                && (map.world.is_some() || m.cat == map.cat)
        };
        let mut pins: Vec<_> = map
            .markers
            .iter()
            .filter(tracked)
            .map(|m| view.destination(m.x, m.y))
            .collect();
        view.separate(&mut pins);
        let radius = if local && self.close_minimap {
            12
        } else if big {
            11
        } else {
            8
        };
        for marker in &map.markers {
            let (x, y) = view.screen(marker.x, marker.y);
            if tracked(&marker)
                || (map.goal
                    && marker.kind == 7122
                    && (map.world.is_none() || (marker.x, marker.y) == (map.x, map.y)))
            {
                continue;
            }
            let r = match marker.kind {
                7108 => 6,
                7104 | 7185 => 4,
                7018 => radius + 1,
                _ => radius,
            };
            if !view.contains(x, y, r + 2) {
                continue;
            }
            if let Some((u, v, w, h)) = marker.sprite {
                let (width, height) = marker_size(w, h, r * 2 + 1);
                let (left, top) = (x - width / 2, y - height / 2);
                self.shade(left - 1, top - 1, width + 2, height + 2, BG, 218);
                self.sampled_sprite(
                    local,
                    "map",
                    [u, v, w, h],
                    [left, top, width, height],
                    match marker.kind {
                        7001..=7004 => 0x218ed6,
                        7005 => 0x39baff,
                        7012 => 0x38e292,
                        7013 => 0xff2336,
                        7015 => 0x54e294,
                        // World glyphs in automap_icon3 are monochrome. Both
                        // directions of a traversable crossing share a tint.
                        7108 => 0x00be73,
                        7131 | 7182 => 0x10aaff,
                        7008 | 7185 => 0xe7cb21,
                        7006..=7018 => 0xffce2a,
                        7130 => 0xe9344f,
                        _ => 0xffffff,
                    },
                    1.,
                    None,
                );
            }
        }
        for &(x, y, bearing) in &pins {
            if let Some(angle) = bearing {
                self.sampled_sprite(
                    local,
                    "compass",
                    [10, 2, 12, 7],
                    [x - 7, y + 10, 14, 9],
                    0xff3e44,
                    1.,
                    Some((angle, x, y)),
                );
            }
            self.sampled_sprite(
                local,
                "map",
                [66, 79, 20, 20],
                [x - 10, y - 10, 20, 20],
                0xffffff,
                1.,
                None,
            );
        }
        if let Some(region) = map.world.as_ref().filter(|r| r.names) {
            let (px, py) = view.screen(map.x, map.y);
            let mut occupied = vec![(px - 16, py - 16, px + 16, py + 16)];
            let (font, height, pad) = if big { (21, 29, 14) } else { (15, 20, 9) };
            let mut labels = Vec::new();
            let mut pins = pins.into_iter();
            for mark in &map.markers {
                let goal = mark.kind == 7122;
                let pin = if tracked(&mark) { pins.next() } else { None };
                let (x, y, radius) = match pin {
                    Some((x, y, bearing)) => (x, y, if bearing.is_some() { 20 } else { 11 }),
                    _ => {
                        let (x, y) = view.screen(mark.x, mark.y);
                        (x, y, if goal { 22 } else { pad })
                    }
                };
                occupied.push((x - radius, y - radius, x + radius, y + radius));
                let name = region.name(mark.cat, mark.index, mark.kind);
                if !name.is_empty() && view.contains(x, y, pad) {
                    labels.push((
                        goal,
                        x,
                        y,
                        radius + 1,
                        name,
                        pin.is_some_and(|(_, _, dir)| dir.is_some()),
                    ));
                }
            }
            // A city and its active quest share a name and nearly the
            // same position. Place that name first and draw it only once.
            labels.sort_by_key(|&(goal, ..)| !goal);
            let mut placed = Vec::new();
            for (goal, x, y, gap, name, edge) in labels {
                if placed.contains(&name) {
                    continue;
                }
                let width = (self.pixels(name, font as f32) + 10).clamp(46, 224);
                let left = x - width / 2;
                let above = y - gap - height;
                let below = y + gap;
                let mut candidates = [
                    (left, above),
                    (left, below),
                    (x + gap, y - height / 2),
                    (x - width - gap, y - height / 2),
                    (x - 9, above),
                    (x - width + 9, above),
                    (x - 9, below),
                    (x - width + 9, below),
                    (left, above - 12),
                    (left, below + 12),
                    (x + gap, above),
                    (x - width - gap, above),
                    (x + gap, below),
                    (x - width - gap, below),
                ];
                // Keep the inside edge of a distant flag free for nearby
                // streets when a label fits alongside its direction arrow.
                if edge {
                    candidates[..4].rotate_left(2);
                }
                let Some((left, top)) = candidates
                    .into_iter()
                    .map(|(lx, ty)| (lx.clamp(l, l + w - width), ty))
                    .find(|&(x, y)| {
                        y >= t
                            && y + height <= t + h
                            && !occupied.iter().any(|&(a, b, c, d)| {
                                x < c && x + width > a && y < d && y + height > b
                            })
                    })
                else {
                    continue;
                };
                placed.push(name);
                occupied.push((left, top, left + width, top + height));
                self.shade(left, top, width, height, BG, 214);
                self.center(
                    left + 3,
                    top + font,
                    width - 6,
                    font as f32,
                    if goal { 0xffedbe } else { LIGHT },
                    name,
                );
            }
        }
        let (x, y) = view.screen(map.x, map.y);
        if map.goal && view.contains(x, y, 20) {
            self.art(
                "mapper",
                [0, 406, 30, 30],
                [x - 21, y - 21, 42, 42],
                0xffffff,
                1.,
            );
        } else if map.floor == map.home && view.contains(x, y, 15) {
            let facing = Some((-(map.heading as f32), x, y));
            let c = 0x12e6ff;
            if view.contains(x, y, 22) {
                self.sampled_sprite(
                    local,
                    "compass",
                    [1, 11, 28, 21],
                    [x - 16, y, 32, 24],
                    0xe21ad2,
                    0.78,
                    facing,
                );
            }
            self.sampled_sprite(
                local,
                "compass",
                [10, 2, 12, 7],
                [x - 8, y + 6, 16, 10],
                c,
                1.,
                facing,
            );
            self.sampled_sprite(
                local,
                "compass",
                [0, 0, 10, 10],
                [x - 6, y - 6, 12, 12],
                c,
                1.,
                None,
            );
        }
        if big {
            self.label(
                l + w - 182,
                t - 16,
                23.,
                AQUA,
                true,
                if map.world.is_some() {
                    crate::i18n::TOKYO
                } else if map.goal {
                    crate::i18n::GOAL
                } else if map.floor == map.home {
                    crate::i18n::CURRENT
                } else {
                    ""
                },
                125,
            );
            self.art(
                "mapper",
                [32, 141, 39, 13],
                [l + w - 80, t - 33, 73, 24],
                0xffffff,
                1.,
            );
            if map.world.is_some() {
                self.hint(l + w - 353, t - 16, 154, Pad::R, crate::i18n::NAMES, true);
            }
            self.mapper_bar(map, view);
            return;
        }
        if map.scanning.is_none() && show_keys {
            self.field_keys(map.keys, t + h);
        }
        if let Some((phase, shift)) = self.motion.scan_band(map.scanning, w) {
            let (l, top) = (SCAN_LEFT, SCAN_TOP + SCAN_HEIGHT);
            self.rect(l, top, w, 36, 0x03080a);
            self.rect(l, top, w, 2, AQUA);
            self.rect(l, top + 34, w, 2, AQUA);
            self.center(l + 22, top + 26, 157, 23., AQUA, crate::i18n::ACTIVATING);
            for (i, offset) in [0, 1, 2, 5, 8, 7, 6, 3].into_iter().enumerate() {
                let c = match phase.wrapping_sub(i as u8) & 3 {
                    0 => 0x20d7ff,
                    1 => 0x179ebe,
                    _ => 0x106577,
                };
                self.rect(l + 186 + offset % 3 * 8, top + 7 + offset / 3 * 8, 6, 6, c);
            }
            self.rect(l + 194, top + 15, 6, 6, 0x106577);
            if shift > 0 {
                let (sx, sy) = self.density();
                let xs = |x: i32| (x as f32 * sx).round() as usize;
                let ys = |y: i32| (y as f32 * sy).round() as usize;
                for y in ys(top)..ys(top + 36) {
                    let a = (y * self.canvas.width() as usize + xs(l)) * 4;
                    let b = a + (xs(l + w) - xs(l)) * 4;
                    let n = (xs(l + shift) - xs(l)) * 4;
                    let row = self.canvas.data_mut();
                    row.copy_within(a + n..b, a);
                    row[b - n..b].fill(0);
                }
            }
        }
    }

    fn field_keys(&mut self, keys: crate::map::FieldKeys, top: i32) {
        for (x, y, key, caption) in keys.slots() {
            let width = keys.slot_width();
            if let crate::map::FieldKeys::Trap { remaining, effort } = keys {
                let wave = self.motion.pulse();
                // The scene text names the 3DS X button even when the
                // player uses a different key or controller layout.
                self.rect(x, y, width, 40, 0x20090c);
                self.shade(x, y + 3, 72, 34, 0xa32337, 155 + (97. * wave) as u8);
                self.center(x, y + 26, 72, 19., LIGHT, "3DS X");
                self.hint(x + 72, y + 25, width - 72, key, caption, true);
                // Draw the gauges last. The keycap backing extends
                // above and below the hit area.
                for (dy, fill, color) in [(0, remaining, 0xffbe55), (34, effort, AQUA)] {
                    self.rect(x, y + dy, width, 4, 0x071421);
                    self.rect(x, y + dy, width * i32::from(fill) / 100, 4, color);
                }
                continue;
            } else if y > top {
                self.shade(x, y, 125, 37, BG, 210);
                self.rect(x, y, 125, 1, RULE);
            }
            self.hint(x + 4, y + 25, width - 8, key, caption, true);
        }
    }

    fn mapper_bar(&mut self, map: &Map, view: Plane) {
        let Plane { l, t, h, .. } = view;
        if let Some(region) = map.world.as_ref().filter(|_| !map.unknown_goal) {
            self.label(l + 12, t + h + 36, 22., AQUA, true, crate::i18n::LAYER, 94);
            for j in 0..3 {
                self.shade(
                    l + 107 + 50 * j,
                    t + h + 23,
                    44,
                    11,
                    if region.layer == j as u8 { AQUA } else { MUTED },
                    230,
                );
            }
        }
        for (left, width, key) in crate::map::mapper_slots(map.world.is_some(), map.unknown_goal) {
            let (u, v, caption) = match key {
                Pad::UP => (30, 286, crate::i18n::FLOOR_UP),
                Pad::DOWN => (30, 406, crate::i18n::FLOOR_DOWN),
                Pad::Y => (0, 286, crate::i18n::POSITION),
                Pad::X => (0, 406, crate::i18n::GOAL),
                Pad::A => (
                    if map.close { 30 } else { 0 },
                    256,
                    if map.world.is_some() {
                        crate::i18n::SWITCH
                    } else {
                        crate::i18n::ZOOM
                    },
                ),
                Pad::B => (30, 376, crate::i18n::CLOSE),
                _ => continue,
            };
            let enabled = map.floors.allows(key);
            self.art(
                "mapper",
                [u, v, 30, 30],
                [left, t + h + 13, 30, 30],
                0xffffff,
                if enabled { 1. } else { 0.4 },
            );
            self.hint(left + 31, t + h + 36, width - 33, key, caption, enabled);
        }
    }
}

#[test]
fn world_minimap_points_along_the_bearing_until_the_goal_is_visible() {
    let view = Plane {
        l: 0,
        t: 0,
        w: 252,
        h: 192,
        cx: 373,
        cy: 210,
        zoom: 1.,
    };
    assert_eq!(view.destination(373, 400), (126, 170, Some(0.)));
    assert_eq!(view.destination(72, 210), (22, 96, Some(90.)));
    let (x, y, angle) = view.destination(320, 320);
    assert_eq!((x, y), (90, 170));
    assert!((angle.unwrap() - 25.72).abs() < 0.1);
    assert_eq!(view.destination(390, 246), (143, 132, None));
}

#[test]
fn world_overview_fits_distant_sites_and_minimap_separates_similar_bearings() {
    let view = Plane {
        l: 192,
        t: 110,
        w: 896,
        h: 478,
        cx: 227,
        cy: 326,
        zoom: 2.,
    };
    let goals = [(179, 440), (68, 365), (198, 168), (267, 127), (378, 138)];
    let full = view.overview(goals.into_iter());
    for (x, y) in goals.into_iter().chain([(view.cx, view.cy)]) {
        let (u, v) = full.screen(x, y);
        assert!(full.contains(u, v, 44));
    }
    assert_eq!(view.overview([(179, 440)].into_iter()).zoom, 2.);
    let small = Plane {
        l: 0,
        t: 0,
        w: 252,
        h: 192,
        cx: 174,
        cy: 372,
        zoom: 1.,
    };
    let mut pins = goals.map(|(x, y)| small.destination(x, y));
    let orig = pins;
    small.separate(&mut pins);
    for (i, &(x, y, dir)) in pins.iter().enumerate() {
        assert_eq!(dir, orig[i].2);
        if dir.is_none() {
            assert_eq!(pins[i], orig[i]);
        }
        assert!(pins[..i]
            .iter()
            .all(|&(u, v, _)| (x - u).abs() >= 25 || (y - v).abs() >= 25));
    }
}

#[test]
fn flipped_gates_keep_their_atlas_proportions() {
    assert_eq!(marker_size(0x8006, 16, 17), (6, 17));
    assert_eq!(marker_size(16, 0x8006, 23), (23, 9));
    assert_eq!(marker_size(14, 14, 17), (17, 17));
}

#[test]
fn escape_prompt_tracks_bindings_and_keeps_both_gauges_visible() -> crate::Result<()> {
    use crate::preferences::{Menu, ACTIONS};
    let Some(path) = crate::developer_env("TEST_GAME") else {
        return Ok(());
    };
    let root = tempfile::tempdir()?;
    let title = zakuro_fs::Title::load(std::path::Path::new(&path))?;
    let mut ui = Ui::new(
        root.path(),
        &title,
        &Default::default(),
        false,
        &Default::default(),
        "en",
    )?;
    let mut menu = Menu::new(Default::default(), root.path().to_owned());
    let index = ACTIONS.iter().position(|a| a.1 == Pad::X).unwrap();
    let keys = crate::map::FieldKeys::Trap {
        remaining: 75,
        effort: 25,
    };
    let (x, y, key, _) = keys.slots().next().unwrap();
    for (pad, label) in [(false, "H"), (true, "Y")] {
        menu.keys[index] = sdl3::keyboard::Scancode::H;
        menu.pad_prompts = pad;
        ui.input_source(&menu);
        assert_eq!(ui.binding(key), label);
        ui.field_keys(keys, y);
        for (offset, width, color) in [(1, 189, 0xffbe55), (35, 63, AQUA)] {
            let pixel = |i: i32| {
                ui.canvas
                    .pixel((x + i) as u32, (y + offset) as u32)
                    .unwrap()
            };
            assert_eq!(
                pixel(width - 1),
                super::color(color).to_color_u8().premultiply()
            );
            assert_eq!(
                pixel(width),
                super::color(0x071421).to_color_u8().premultiply()
            );
        }
    }
    Ok(())
}
