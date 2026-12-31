//! Modal operation system: Vim-style main modes with camera/control presets,
//! configurable default mode, disableable modes and auxiliary modes.

use bevy::prelude::*;

use crate::{CameraMode, ControlMode, LudifexCamera, LudifexCharacters, LudifexConsole};

/// A primary operation mode. Each main mode owns the camera framing, control
/// scheme and lock preset; locks are no longer configured independently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MainMode {
    /// First-person action/shooter preset (crosshair pointer, first person).
    Shoot,
    /// Third-person single-protagonist RPG preset.
    Rpg,
    /// Top-down/multi-select RTS preset.
    Rts,
    /// Build/editor preset; drives the app build sub-state.
    Build,
    /// MOBA-style multi-unit preset.
    Moba,
    /// God/editor mode: free viewport, free camera, all locks off.
    God,
    /// Scene-wide asset management (property/library of the whole scene):
    /// available from god mode only.
    Assets,
}

impl MainMode {
    pub const ALL: [MainMode; 7] = [
        MainMode::Shoot,
        MainMode::Rpg,
        MainMode::Rts,
        MainMode::Build,
        MainMode::Moba,
        MainMode::God,
        MainMode::Assets,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            MainMode::Shoot => "shoot",
            MainMode::Rpg => "rpg",
            MainMode::Rts => "rts",
            MainMode::Build => "build",
            MainMode::Moba => "moba",
            MainMode::God => "god",
            MainMode::Assets => "assets",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            MainMode::Shoot => "SHOOT",
            MainMode::Rpg => "RPG",
            MainMode::Rts => "RTS",
            MainMode::Build => "BUILD",
            MainMode::Moba => "MOBA",
            MainMode::God => "GOD",
            MainMode::Assets => "ASSETS",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "shoot" | "fps" | "shooter" | "gun" => Some(MainMode::Shoot),
            "rpg" | "adventure" | "single" => Some(MainMode::Rpg),
            "rts" | "strategy" | "multi" => Some(MainMode::Rts),
            "build" | "builder" | "edit" => Some(MainMode::Build),
            "moba" | "mob" => Some(MainMode::Moba),
            "god" | "editor" | "free" => Some(MainMode::God),
            "asset" | "assets" | "library" => Some(MainMode::Assets),
            _ => None,
        }
    }

    /// Auxiliary modes that may be loaded under this main mode.
    pub fn allowed_aux(self) -> &'static [AuxMode] {
        match self {
            MainMode::Rpg => &[AuxMode::Melee, AuxMode::Shoot],
            MainMode::Shoot => &[AuxMode::Melee],
            MainMode::Rts | MainMode::Build | MainMode::Moba | MainMode::God | MainMode::Assets => {
                &[]
            }
        }
    }

    /// Camera, control and lock preset owned by this main mode.
    pub fn preset(self) -> ModePreset {
        match self {
            MainMode::Shoot => ModePreset {
                control: ControlMode::Rpg,
                camera_mode: CameraMode::Roam,
                viewport_lock: true,
                view_lock: false,
                character_lock: true,
                view_distance: Some(0.0),
            },
            MainMode::Rpg => ModePreset {
                control: ControlMode::Rpg,
                camera_mode: CameraMode::Roam,
                viewport_lock: true,
                view_lock: false,
                character_lock: true,
                view_distance: Some(4.5),
            },
            MainMode::Rts | MainMode::Moba => ModePreset {
                control: ControlMode::Rts,
                camera_mode: CameraMode::Roam,
                viewport_lock: false,
                view_lock: true,
                character_lock: false,
                view_distance: None,
            },
            MainMode::Build => ModePreset {
                control: ControlMode::Rpg,
                camera_mode: CameraMode::Roam,
                viewport_lock: true,
                view_lock: false,
                character_lock: false,
                view_distance: Some(4.5),
            },
            MainMode::God => ModePreset {
                control: ControlMode::God,
                camera_mode: CameraMode::Fly,
                viewport_lock: false,
                view_lock: false,
                character_lock: false,
                view_distance: None,
            },
            MainMode::Assets => ModePreset {
                control: ControlMode::God,
                camera_mode: CameraMode::Roam,
                viewport_lock: true,
                view_lock: true,
                character_lock: false,
                view_distance: None,
            },
        }
    }
}

/// Auxiliary (sub-)mode loaded on top of a main mode, e.g. RPG + Melee/Shoot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuxMode {
    Melee,
    Shoot,
}

impl AuxMode {
    pub const ALL: [AuxMode; 2] = [AuxMode::Melee, AuxMode::Shoot];

    pub const fn id(self) -> &'static str {
        match self {
            AuxMode::Melee => "melee",
            AuxMode::Shoot => "shoot",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            AuxMode::Melee => "MELEE",
            AuxMode::Shoot => "SHOOT",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "melee" | "fight" | "combat" | "格斗" => Some(AuxMode::Melee),
            "shoot" | "shooter" | "fps" | "射击" => Some(AuxMode::Shoot),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModePreset {
    pub control: ControlMode,
    pub camera_mode: CameraMode,
    pub viewport_lock: bool,
    pub view_lock: bool,
    pub character_lock: bool,
    pub view_distance: Option<f32>,
}

/// Global modal state: current main mode, configurable default mode, disabled
/// main modes and loaded auxiliary modes for the active main mode.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct LudifexModes {
    pub main: MainMode,
    pub default: MainMode,
    disabled: [bool; 7],
    pub aux: Vec<AuxMode>,
    pub revision: u64,
}

impl Default for LudifexModes {
    fn default() -> Self {
        Self {
            main: MainMode::Rpg,
            default: MainMode::Rpg,
            disabled: [false; 7],
            aux: Vec::new(),
            revision: 0,
        }
    }
}

impl LudifexModes {
    fn index(mode: MainMode) -> usize {
        MainMode::ALL
            .iter()
            .position(|candidate| *candidate == mode)
            .unwrap_or(0)
    }

    pub fn is_enabled(&self, mode: MainMode) -> bool {
        !self.disabled[Self::index(mode)]
    }

    pub fn is_default(&self, mode: MainMode) -> bool {
        self.default == mode
    }

    pub fn set_main(&mut self, mode: MainMode) -> Result<(), String> {
        if !self.is_enabled(mode) {
            return Err(format!("mode `{}` is disabled", mode.id()));
        }
        if mode == MainMode::Assets && self.main != MainMode::God && self.main != MainMode::Assets {
            return Err(
                "asset management is only available in god mode (enter `mode god` first)"
                    .to_string(),
            );
        }
        if self.main != mode {
            self.main = mode;
            self.aux.clear();
            self.revision = self.revision.wrapping_add(1);
        }
        Ok(())
    }

    pub fn set_default(&mut self, mode: MainMode) -> Result<(), String> {
        if !self.is_enabled(mode) {
            return Err(format!("mode `{}` is disabled", mode.id()));
        }
        if self.default != mode {
            self.default = mode;
            self.revision = self.revision.wrapping_add(1);
        }
        Ok(())
    }

    pub fn disable(&mut self, mode: MainMode) -> Result<(), String> {
        if self.default == mode {
            return Err(format!(
                "mode `{}` is the default mode; set another default first",
                mode.id()
            ));
        }
        let index = Self::index(mode);
        if !self.disabled[index] {
            self.disabled[index] = true;
            if self.main == mode {
                self.main = self.default;
                self.aux.clear();
            }
            self.revision = self.revision.wrapping_add(1);
        }
        Ok(())
    }

    pub fn enable(&mut self, mode: MainMode) {
        let index = Self::index(mode);
        if self.disabled[index] {
            self.disabled[index] = false;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub fn toggle_aux(&mut self, aux: AuxMode) -> Result<bool, String> {
        if !self.main.allowed_aux().contains(&aux) {
            return Err(format!(
                "mode `{}` has no auxiliary mode `{}`",
                self.main.id(),
                aux.id()
            ));
        }
        if let Some(index) = self.aux.iter().position(|candidate| *candidate == aux) {
            self.aux.remove(index);
            self.revision = self.revision.wrapping_add(1);
            Ok(false)
        } else {
            self.aux.push(aux);
            self.revision = self.revision.wrapping_add(1);
            Ok(true)
        }
    }

    pub fn set_aux(&mut self, aux: AuxMode, loaded: bool) -> Result<(), String> {
        if !self.main.allowed_aux().contains(&aux) {
            return Err(format!(
                "mode `{}` has no auxiliary mode `{}`",
                self.main.id(),
                aux.id()
            ));
        }
        let present = self.aux.contains(&aux);
        if loaded != present {
            if loaded {
                self.aux.push(aux);
            } else {
                self.aux.retain(|candidate| *candidate != aux);
            }
            self.revision = self.revision.wrapping_add(1);
        }
        Ok(())
    }

    pub fn clear_aux(&mut self) {
        if !self.aux.is_empty() {
            self.aux.clear();
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub fn has_aux(&self, aux: AuxMode) -> bool {
        self.aux.contains(&aux)
    }

    pub fn preset(&self) -> ModePreset {
        self.main.preset()
    }
}

/// Apply the active main mode's camera/control preset whenever modal state
/// changes. Locks stay derived from the mode instead of independent config.
pub fn apply_mode_preset(
    modes: Res<LudifexModes>,
    mut camera: ResMut<LudifexCamera>,
    characters: Res<LudifexCharacters>,
    mut console: ResMut<LudifexConsole>,
) {
    if !modes.is_changed() {
        return;
    }
    let preset = modes.preset();
    camera.control = preset.control;
    camera.mode = preset.camera_mode;
    camera.viewport_lock = preset.viewport_lock;
    camera.view_lock = preset.view_lock;
    camera.character_lock = preset.character_lock;
    if let Some(distance) = preset.view_distance {
        camera.view_distance = distance;
    }
    if camera.character_lock {
        let protagonist = characters.protagonist().unwrap_or(0);
        console.selected_characters = vec![protagonist];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_mode_parse_and_presets() {
        assert_eq!(MainMode::parse("shoot"), Some(MainMode::Shoot));
        assert_eq!(MainMode::parse("build"), Some(MainMode::Build));
        assert_eq!(MainMode::parse("nope"), None);
        let shoot = MainMode::Shoot.preset();
        assert_eq!(shoot.view_distance, Some(0.0));
        assert!(shoot.viewport_lock && shoot.character_lock);
        let rts = MainMode::Rts.preset();
        assert_eq!(rts.control, ControlMode::Rts);
        assert!(!rts.viewport_lock && rts.view_lock && !rts.character_lock);
    }

    #[test]
    fn default_and_disabled_modes() {
        let mut modes = LudifexModes::default();
        modes.set_default(MainMode::Shoot).unwrap();
        assert_eq!(modes.default, MainMode::Shoot);
        assert!(modes.disable(MainMode::Shoot).is_err());
        modes.disable(MainMode::Rts).unwrap();
        assert!(modes.set_main(MainMode::Rts).is_err());
        modes.enable(MainMode::Rts);
        modes.set_main(MainMode::Rts).unwrap();
        assert_eq!(modes.main, MainMode::Rts);
    }

    #[test]
    fn assets_requires_god_mode() {
        let mut modes = LudifexModes::default();
        assert!(modes.set_main(MainMode::Assets).is_err());
        modes.set_main(MainMode::God).unwrap();
        assert!(modes.set_main(MainMode::Assets).is_ok());
        let presets = MainMode::Assets.preset();
        assert!(presets.viewport_lock && presets.view_lock && !presets.character_lock);
        assert_eq!(MainMode::God.preset().camera_mode, CameraMode::Fly);
    }

    #[test]
    fn auxiliary_modes_follow_main_mode() {
        let mut modes = LudifexModes::default();
        modes.set_aux(AuxMode::Shoot, true).unwrap();
        assert!(modes.has_aux(AuxMode::Shoot));
        modes.set_main(MainMode::Rts).unwrap();
        assert!(modes.aux.is_empty());
        assert!(modes.set_aux(AuxMode::Melee, true).is_err());
        modes.set_main(MainMode::Rpg).unwrap();
        modes.set_aux(AuxMode::Melee, true).unwrap();
        assert!(modes.has_aux(AuxMode::Melee));
    }
}
