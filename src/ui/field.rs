mod pan;
use super::*;
use crate::map::{Atlas, Map, Room};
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
        Plane {
            l: 192,
            t: 110,
            w: 896,
            h: 478,
            cx: map.x,
            cy: map.y,
            zoom: 2.,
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
        let buf = self.canvas.data_mut();
        for y in top.max(view.t)..bottom.min(view.t + view.h) {
            let dy = ((y - top) as f32 / view.zoom) as i32;
            let mut seen = false;
            let mut cell = -1;
            for x in left.max(view.l)..right.min(view.l + view.w) {
                let dx = ((x - left) as f32 / view.zoom) as i32;
                if dx / 24 != cell {
                    cell = dx / 24;
                    seen = !r.fog
                        || map
                            .explored
                            .contains(&(r.cat, r.x + cell * 24, r.y + (dy / 24) * 24));
                }
                if seen && dx < r.w && dy < r.h && atlas.path(r.u + dx, r.v + dy) {
                    let p = (y as usize * W as usize + x as usize) * 4;
                    buf[p..p + 4].copy_from_slice(&tint);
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
            let buf = self.canvas.data_mut();
            for y in y0..y1 {
                let sy = v + source(y - top, bottom - top, sh);
                for x in x0..x1 {
                    let sx = u + source(x - left, right - left, sw);
                    if let Some(rgb) = atlas.pixel(sx, sy) {
                        let p = (y as usize * W as usize + x as usize) * 4;
                        buf[p..p + 4].copy_from_slice(&rgb);
                    }
                }
            }
        }
    }
    pub(super) fn field(&mut self, game: &Game) {
        let Some(map) = game.map.as_ref() else {
            self.active = false;
            return;
        };
        let big = map.open;
        let view = if big {
            let (cx, cy) = self.camera.position();
            Plane {
                cx,
                cy,
                ..expanded(map)
            }
        } else {
            let (l, t) = map.keys.corner();
            Plane {
                l,
                t,
                w: 252,
                h: 192,
                cx: map.x,
                cy: map.y,
                zoom: if map.world.is_some() { 1. } else { 0.84 },
            }
        };
        let Plane { l, t, w, h, .. } = view;
        self.panel(l - 5, t - 45, w + 10, h + if big { 105 } else { 82 });
        self.rect(l - 5, t - 45, w + 10, 2, RULE);
        self.rect(l - 5, t - 45, 49, 3, AQUA);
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
                "Mapper Destination Unknown",
            );
            self.mapper_bar(map, view);
            return;
        }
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
                    let z = view.zoom as i32;
                    let left = ax.max(l);
                    let up = ay.max(t);
                    let width = bx.min(l + w) - left;
                    let height = by.min(t + h) - up;
                    if width >= z && height >= z {
                        self.art(
                            key,
                            [
                                tx + (left - ax) / z,
                                ty + (up - ay) / z,
                                width / z,
                                height / z,
                            ],
                            [left, up, width, height],
                            0xffffff,
                            1.,
                        );
                    }
                }
            }
        }
        let radius = if big { 11 } else { 8 };
        for marker in &map.markers {
            let (x, y) = view.screen(marker.x, marker.y);
            if map.goal && marker.kind == 7122 {
                continue;
            }
            let r = match marker.kind {
                7108 => 6,
                7104 => 4,
                7018 => radius + 1,
                _ => radius,
            };
            if !view.contains(x, y, r + 2) {
                continue;
            }
            if let Some((u, v, w, h)) = marker.sprite {
                let size = r * 2 + 1;
                self.shade(x - r - 1, y - r - 1, size + 2, size + 2, BG, 218);
                self.art(
                    "map",
                    [u, v, w, h],
                    [x - r, y - r, size, size],
                    match marker.kind {
                        7001..=7005 => 0x39baff,
                        7012 => 0x38e292,
                        7013 => 0xff2336,
                        7015 | 7108 => 0x54e294,
                        7006..=7018 => 0xffce2a,
                        7130 => 0xe9344f,
                        _ => 0xffffff,
                    },
                    1.,
                );
            }
        }
        if let Some(region) = map.world.as_ref().filter(|r| r.names) {
            let (px, py) = view.screen(map.x, map.y);
            let mut occupied = vec![(px - 16, py - 16, px + 16, py + 16)];
            let (font, height, advance, gap) = if big {
                (21, 29, 13, 16)
            } else {
                (15, 21, 9, 13)
            };
            for mark in &map.markers {
                let (x, y) = view.screen(mark.x, mark.y);
                let radius = if mark.kind == 7122 { 22 } else { 12 };
                occupied.push((x - radius, y - radius, x + radius, y + radius));
            }
            for mark in &map.markers {
                if mark.kind == 7122 {
                    continue;
                }
                let name = region.name(mark.cat, mark.index, mark.kind);
                let (x, y) = view.screen(mark.x, mark.y);
                if !view.contains(x, y, 12) || name.is_empty() {
                    continue;
                }
                let width = (name.chars().count() as i32 * advance + 12).clamp(46, 224);
                let left = x - width / 2;
                let Some((left, top)) = [
                    (left, y - gap - height),
                    (left, y + gap),
                    (x + gap, y - height / 2),
                    (x - width - gap, y - height / 2),
                    (left, y - height - 25),
                    (left, y + 25),
                ]
                .into_iter()
                .map(|(lx, ty)| (lx.clamp(l, l + w - width), ty))
                .find(|&(x, y)| {
                    y >= t
                        && y + height <= t + h
                        && !occupied
                            .iter()
                            .any(|&(a, b, c, d)| x < c && x + width > a && y < d && y + height > b)
                }) else {
                    continue;
                };
                occupied.push((left, top, left + width, top + height));
                self.shade(left, top, width, height, BG, 214);
                self.center(left + 3, top + font, width - 6, font as f32, LIGHT, name);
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
                self.sprite(
                    "compass",
                    [1, 11, 28, 21],
                    [x - 16, y, 32, 24],
                    0xe21ad2,
                    0.78,
                    facing,
                );
            }
            self.sprite(
                "compass",
                [10, 2, 12, 7],
                [x - 8, y + 6, 16, 10],
                c,
                1.,
                facing,
            );
            self.art("compass", [0, 0, 10, 10], [x - 6, y - 6, 12, 12], c, 1.);
        }
        if big {
            self.label(
                l + w - 182,
                t - 16,
                23.,
                AQUA,
                true,
                &match map.floor {
                    _ if map.world.is_some() => "Tokyo".into(),
                    0 => "Ground".into(),
                    n if n < 0 => format!("B{}F", -(n as i16)),
                    n => format!("{}F", n),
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
                self.hint(l + w - 353, t - 16, 154, Pad::R, "Names", true);
            }
            self.mapper_bar(map, view);
        } else if let Some((phase, _)) = map.scanning {
            let top = t + h;
            let shift = self.motion.scan_shift(w);
            self.rect(l, top, w, 36, 0x03080a);
            self.rect(l, top, w, 2, AQUA);
            self.rect(l, top + 34, w, 2, AQUA);
            self.center(l + 22, top + 26, 157, 23., AQUA, "Activating...");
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
                for y in top..top + 36 {
                    let a = ((y * W as i32 + l) * 4) as usize;
                    let b = a + (w * 4) as usize;
                    let n = (shift * 4) as usize;
                    let row = self.canvas.data_mut();
                    row.copy_within(a + n..b, a);
                    row[b - n..b].fill(0);
                }
            }
        } else {
            for (x, y, key, caption) in map.keys.slots() {
                let width = map.keys.slot_width();
                if let crate::map::FieldKeys::Trap { remaining, effort } = map.keys {
                    let wave = self.motion.pulse();
                    self.shade(x, y, width, 37, 0x781a28, 182 + (70. * wave) as u8);
                    self.rect(x, y, width * i32::from(remaining) / 100, 3, 0xffbe55);
                    self.rect(x, y + 34, width * i32::from(effort) / 100, 3, AQUA);
                } else if y > t + h {
                    self.shade(x, y, 125, 37, BG, 210);
                    self.rect(x, y, 125, 1, RULE);
                }
                self.hint(x + 4, y + 25, width - 8, key, caption, true);
            }
        }
    }

    fn mapper_bar(&mut self, map: &Map, view: Plane) {
        let Plane { l, t, h, .. } = view;
        for (i, (u, v, key, caption)) in [
            (30, 286, Pad::UP, "Floor +"),
            (30, 406, Pad::DOWN, "Floor −"),
            (0, 286, Pad::Y, "Position"),
            (0, 406, Pad::X, "Goal"),
            (
                if map.close { 30 } else { 0 },
                256,
                Pad::A,
                if map.world.is_some() {
                    "Switch"
                } else {
                    "Zoom"
                },
            ),
            (30, 376, Pad::B, "Close"),
        ]
        .into_iter()
        .enumerate()
        {
            if map.unknown_goal && !matches!(i, 2 | 3 | 5) {
                continue;
            }
            if let Some(region) = map.world.as_ref().filter(|_| i < 2) {
                if i == 0 {
                    self.label(l + 12, t + h + 36, 22., AQUA, true, "Layer", 100);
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
                continue;
            }
            let left = l + 149 * i as i32;
            self.art(
                "mapper",
                [u, v, 30, 30],
                [left, t + h + 10, 37, 37],
                0xffffff,
                1.,
            );
            self.hint(left + 38, t + h + 36, 109, key, caption, true);
        }
    }
}
