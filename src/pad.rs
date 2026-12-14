//! Keep SDL's positional button names in preferences. Only the displayed
//! legends follow the active controller's mapping and physical labels.
use sdl3::gamepad::{Button, ButtonLabel as Label, Gamepad, GamepadType as Type};

const FACE: [Button; 4] = [Button::South, Button::East, Button::West, Button::North];

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Legends([Label; 4], Type);

impl Default for Legends {
    fn default() -> Self {
        Self([Label::A, Label::B, Label::X, Label::Y], Type::Unknown)
    }
}

impl Legends {
    pub fn launcher() -> Option<Self> {
        match std::env::var("RECOMPLAUNCHER_PAD").as_deref() {
            Ok("playstation") => Some(Self(
                [Label::Cross, Label::Circle, Label::Square, Label::Triangle],
                Type::PS5,
            )),
            Ok("xbox") => Some(Self(Self::default().0, Type::XboxOne)),
            _ => None,
        }
    }
    pub fn read(pad: &Gamepad) -> Self {
        if pad.r#type() == Type::Unknown {
            if let Some(labels) = Self::launcher() {
                return labels;
            }
        }
        Self::from_labels(pad.r#type(), |button| {
            pad.button_label_for_gamepad_type(button)
        })
    }

    fn from_labels(ty: Type, label: impl Fn(Button) -> Label) -> Self {
        let mut result = Self(Self::default().0, ty);
        for (slot, button) in result.0.iter_mut().zip(FACE) {
            let physical = label(button);
            if physical != Label::Unknown {
                *slot = physical;
            }
        }
        result
    }

    pub fn name(self, button: Button) -> String {
        let sony =
            matches!(self.1, Type::PS3 | Type::PS4 | Type::PS5) || self.0.contains(&Label::Cross);
        let nintendo = matches!(
            self.1,
            Type::NintendoSwitchPro
                | Type::NintendoSwitchJoyconPair
                | Type::NintendoSwitchJoyconLeft
                | Type::NintendoSwitchJoyconRight
        );
        if let Some(i) = FACE.iter().position(|b| *b == button) {
            return crate::i18n::binding(&format!("{:?}", self.0[i])).to_owned();
        }
        match button {
            Button::LeftStick if sony => "L3",
            Button::RightStick if sony => "R3",
            Button::LeftStick => "LS",
            Button::RightStick => "RS",
            Button::LeftShoulder if sony => "L1",
            Button::RightShoulder if sony => "R1",
            Button::LeftShoulder if nintendo => "L",
            Button::RightShoulder if nintendo => "R",
            Button::LeftShoulder => "LB",
            Button::RightShoulder => "RB",
            Button::Start if matches!(self.1, Type::PS4 | Type::PS5) => crate::i18n::OPTIONS,
            Button::Back if self.1 == Type::PS5 => crate::i18n::CREATE,
            Button::Back if self.1 == Type::PS4 => crate::i18n::SHARE,
            Button::Back if self.1 == Type::PS3 => crate::i18n::SELECT,
            Button::Start if self.1 == Type::XboxOne => crate::i18n::MENU,
            Button::Back if self.1 == Type::XboxOne => crate::i18n::VIEW,
            Button::Start if nintendo => "+",
            Button::Back if nintendo => "−",
            Button::Start => crate::i18n::START,
            Button::Back => crate::i18n::BACK,
            Button::DPadUp => crate::i18n::UP,
            Button::DPadDown => crate::i18n::DOWN,
            Button::DPadLeft => crate::i18n::LEFT,
            Button::DPadRight => crate::i18n::RIGHT,
            _ => return button.string(),
        }
        .to_owned()
    }
}

#[cfg(test)]
pub fn check_labels(
    hub: &sdl3::GamepadSubsystem,
    menu: &mut crate::preferences::Menu,
    ui: &mut crate::ui::Ui,
    memory: &zakuro_core::memory::Memory,
) -> crate::Result<()> {
    for (ty, faces, shoulder) in [
        (Type::XboxOne, ["A", "B", "X", "Y"], "LB"),
        (
            Type::PS5,
            [
                crate::i18n::CROSS,
                crate::i18n::CIRCLE,
                crate::i18n::SQUARE,
                crate::i18n::TRIANGLE,
            ],
            "L1",
        ),
        (Type::NintendoSwitchPro, ["B", "A", "Y", "X"], "L"),
    ] {
        let legends = Legends::from_labels(ty, |b| hub.button_label_for_gamepad_type(ty, b));
        assert_eq!(FACE.map(|b| legends.name(b)), faces);
        assert_eq!(legends.name(Button::LeftShoulder), shoulder);
        menu.legends = legends;
        menu.touch();
        ui.options(menu, memory);
        if let Some(out) = crate::developer_env("TEST_CAPTURES") {
            ui.canvas
                .save_png(std::path::Path::new(&out).join(format!("pad-{ty:?}.png")))?;
        }
    }
    assert_eq!(
        Legends::from_labels(Type::Unknown, |_| Label::Unknown).name(Button::East),
        "B"
    );
    Ok(())
}
