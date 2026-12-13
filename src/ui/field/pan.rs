//! The game's stick offset can extend hundreds of tiles past the last path.
//! Integrate its deltas in the host view so reversing at an edge is immediate.
use super::{Atlas, Map, Plane};

#[derive(PartialEq)]
struct Layer {
    id: u32,
    floor: i8,
    world: Option<u8>,
    close: bool,
    goal: bool,
    origin: (i32, i32),
    discovered: usize,
    rooms: usize,
    atlas: bool,
}

#[derive(Default)]
pub(in crate::ui) struct Camera {
    layer: Option<Layer>,
    anchors: Vec<(i32, i32)>,
    last: (i32, i32),
    center: (f32, f32),
}

fn paths(map: &Map, atlas: Option<&Atlas>, out: &mut Vec<(i32, i32)>) {
    if let Some(world) = &map.world {
        out.extend(world.visible.iter().map(|(x, y)| (x + 32, y + 32)));
        return;
    }
    let Some(atlas) = atlas else { return };
    for room in &map.rooms {
        for dy in (0..room.h).step_by(24) {
            for dx in (0..room.w).step_by(24) {
                let (x, y) = (room.x + dx, room.y + dy);
                if room.fog && !map.explored.contains(&(room.cat, x, y)) {
                    continue;
                }
                // A revealed cell may contain very little solid terrain, or none.
                let w = (room.w - dx).min(24);
                let h = (room.h - dy).min(24);
                let visible = |&(u, v): &(i32, i32)| atlas.path(room.u + dx + u, room.v + dy + v);
                let sample = std::iter::once((w / 2, h / 2))
                    .chain((0..h).flat_map(|v| (0..w).map(move |u| (u, v))))
                    .find(visible);
                if let Some((u, v)) = sample {
                    out.push((x + u, y + v));
                }
            }
        }
    }
}

impl Camera {
    pub(super) fn project(
        &mut self,
        map: &Map,
        atlas: Option<&Atlas>,
        plane: Plane,
        drag: (f32, f32),
        recenter: bool,
    ) -> bool {
        let layer = Layer {
            id: map.id,
            floor: map.floor,
            world: map.world.as_ref().map(|w| w.layer),
            close: map.close,
            goal: map.goal,
            origin: (plane.cx, plane.cy),
            discovered: map
                .world
                .as_ref()
                .map_or(map.explored.len(), |w| w.visible.len()),
            rooms: map.rooms.len(),
            atlas: atlas.is_some(),
        };
        let changed = self.layer.as_ref() != Some(&layer);
        if changed {
            self.layer = Some(layer);
            self.anchors.clear();
            paths(map, atlas, &mut self.anchors);
            if self.anchors.is_empty() || map.goal {
                self.anchors.push((plane.cx, plane.cy));
            }
        }
        let before = self.position();
        if recenter && map.world.is_some() && !map.goal {
            self.center = (map.x as f32, map.y as f32);
        } else if changed || recenter {
            self.center = (plane.cx as f32, plane.cy as f32);
        } else {
            self.translate(map.pan, drag, plane.zoom);
        }
        self.last = map.pan;
        self.constrain(plane);
        changed || self.position() != before
    }
    fn translate(&mut self, pan: (i32, i32), drag: (f32, f32), zoom: f32) {
        let rate = (2. / zoom).min(1.);
        self.center.0 -= (pan.0 - self.last.0) as f32 * rate + drag.0 / zoom;
        self.center.1 -= (pan.1 - self.last.1) as f32 * rate + drag.1 / zoom;
    }
    fn constrain(&mut self, view: Plane) {
        // Project onto the nearest valid rectangle, not the bounding box
        // of all rooms. Two distant revealed areas may have a void between.
        let (cx, cy) = self.center;
        let rx = (view.w / 2 - 96) as f32 / view.zoom;
        let ry = (view.h / 2 - 96) as f32 / view.zoom;
        let mut best = f32::INFINITY;
        for &(x, y) in &self.anchors {
            let (x, y) = (x as f32, y as f32);
            let next = (cx.clamp(x - rx, x + rx), cy.clamp(y - ry, y + ry));
            let distance = (cx - next.0).powi(2) + (cy - next.1).powi(2);
            if distance < best {
                best = distance;
                self.center = next;
                if best == 0. {
                    break;
                }
            }
        }
    }
    pub(super) fn position(&self) -> (i32, i32) {
        (self.center.0.round() as i32, self.center.1.round() as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_and_stick_keep_a_discovered_path_visible_even_in_disjoint_rooms() {
        let p = Plane {
            l: 192,
            t: 110,
            w: 896,
            h: 478,
            cx: 0,
            cy: 0,
            zoom: 5.,
        };
        let mut cam = Camera {
            anchors: vec![(10, 10), (510, 510)],
            ..Default::default()
        };
        for (x, y) in [(260., 260.), (999., 999.), (-999., -999.), (999., -999.)] {
            cam.center = (x, y);
            cam.constrain(p);
            let (cx, cy) = cam.position();
            let screen = Plane { cx, cy, ..p };
            assert!(cam.anchors.iter().any(|&(x, y)| {
                let (u, v) = screen.screen(x, y);
                screen.contains(u, v, 92)
            }));
        }
        cam.center = (10., 10.);
        cam.translate((0, 0), (50., -25.), p.zoom);
        assert_eq!(cam.position(), (0, 15));
        cam.translate((0, 585), (0., 0.), p.zoom);
        cam.constrain(p);
        cam.last = (0, 585);
        let limit = cam.position();
        cam.translate((0, 572), (0., 0.), p.zoom);
        cam.constrain(p);
        assert!(cam.position().1 > limit.1);
    }
}
