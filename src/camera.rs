//! Field controllers and placement for the supported game executable.
use mido::{camera::Rig, camera_hook};
use zakuro_aot::OverrideFn;

// 0x3033d4 selects a distance preset using the option returned by
// 0x162e8c. The normal field controller checks +0x5c8 before turning.
const RIG: Rig = Rig {
    follow: 0x5806a0,
    scene: 0x5f15fc,
    lock: 0x5f15fc + 0x5c8,
    options: 0x57f698,
    zoom: 0x3e91,
    extension: 4,
};
const CONTROL: u32 = 0x33982c;
const PLACE: u32 = 0x292b84;
pub const HOOKS: &[(u32, OverrideFn)] = &[(CONTROL, control), (PLACE, place)];
camera_hook!(RIG, control, control_step, CONTROL);
camera_hook!(RIG, place, place_step, PLACE);
