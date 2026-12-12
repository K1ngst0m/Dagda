use super::*;
use crate::map::{Atlas, Map, Room};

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
impl Ui {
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
    pub(super) fn field(&mut self, game: &Game) {
        let Some(map) = game.map.as_ref() else {
            self.active = false;
            return;
        };
        let big = map.open;
        let view = if big {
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
                cx: cx - map.pan.0,
                cy: cy - map.pan.1,
                zoom: if map.close {
                    (fit * 2.).clamp(2., 5.)
                } else {
                    fit
                },
            }
        } else {
            Plane {
                l: 994,
                t: 123,
                w: 252,
                h: 192,
                cx: map.x,
                cy: map.y,
                zoom: 1.22,
            }
        };
        let Plane { l, t, w, h, .. } = view;
        self.panel(l - 5, t - 45, w + 10, h + if big { 105 } else { 82 });
        self.rect(l - 5, t - 45, w + 10, 2, RULE);
        self.rect(l - 5, t - 45, 49, 3, AQUA);
        self.label(
            l + 7,
            t - 16,
            if big { 26. } else { 18. },
            LIGHT,
            true,
            &game.area,
            w - 14,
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
        }
        let radius = if big { 10 } else { 7 };
        for marker in &map.markers {
            let (x, y) = view.screen(marker.x, marker.y);
            let r = if marker.kind == 7018 { 3 } else { radius };
            if !view.contains(x, y, r + 2) {
                continue;
            }
            if let Some((u, v, w, h)) = marker.sprite {
                let size = r * 2 + 1;
                self.shade(x - r - 1, y - r - 1, size + 2, size + 2, BG, 218);
                self.art(
                    "map",
                    [u, v, w & 0x7fff, h & 0x7fff],
                    [x - r, y - r, size, size],
                    if marker.kind == 7018 {
                        0xffd171
                    } else if marker.cat == map.cat || map.floor != map.home {
                        0xf1ffff
                    } else {
                        0x80b2bd
                    },
                    1.,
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
            let a = (map.heading as f32).to_radians();
            let pt = |d: f32, len: f32| {
                (
                    x + ((a + d).sin() * len).round() as i32,
                    y + ((a + d).cos() * len).round() as i32,
                )
            };
            for (len, c) in [(15., BG), (11., 0xff718a)] {
                self.poly(
                    &[
                        pt(0., len),
                        pt(2.32, len * 0.94),
                        pt(std::f32::consts::PI, len * 0.4),
                        pt(-2.32, len * 0.94),
                    ],
                    c,
                );
            }
        }
        if big {
            self.label(
                l + w - 182,
                t - 16,
                23.,
                AQUA,
                true,
                &match map.floor {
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
            for (i, (u, v, caption)) in [
                (30, 286, "Up"),
                (30, 406, "Down"),
                (0, 286, "Y   Position"),
                (0, 406, "X   Goal"),
                (if map.close { 30 } else { 0 }, 256, "A   Zoom"),
                (30, 376, "B   Close"),
            ]
            .into_iter()
            .enumerate()
            {
                let left = l + 149 * i as i32;
                self.art(
                    "mapper",
                    [u, v, 30, 30],
                    [left, t + h + 7, 43, 43],
                    0xffffff,
                    1.,
                );
                self.label(left + 47, t + h + 36, 20., LIGHT, true, caption, 100);
            }
        } else {
            self.label(l + 8, t + h + 24, 19., AQUA, true, "M    Map", 110);
            self.label(
                l + w - 119,
                t + h + 24,
                19.,
                LIGHT,
                true,
                "Tab    Camp",
                115,
            );
        }
    }
}
