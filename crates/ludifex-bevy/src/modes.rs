//! Modal operation system: two play modes (ARPG / MOBA) plus editor modes,
//! camera/control presets, configurable default, disableable modes and
//! auxiliary modes.
//!
//! ARPG merges the old first-person and third-person play: the camera sits
//! behind and above the head, and a ranged weapon (the `fps` auxiliary
//! combat style) moves it forward toward a first-person framing. MOBA is the
//! top-down mode; its viewport/selection lock is a manual toggle (`moba_lock`)
//! so the unlocked state gives the old RTS free camera and multi-select.

use bevy::prelude::*;

use crate::{
    CameraMode, CameraRig, ClickMoveTarget, ControlMode, LudifexCamera, LudifexCharacters,
    LudifexConsole,
};

/// A primary operation mode. Each main mode owns the camera rig, control
/// scheme and selection preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MainMode {
    /// Action-RPG play mode: third-person camera behind and above the head
    /// (ranged weapon pushes it forward to a first-person framing), single
    /// protagonist.
    Arpg,
    /// Top-down play mode: camera locked to the protagonist and selection
    /// locked while `moba_lock` is on; with the lock off the camera pans
    /// freely and any character can be selected. The only main mode that
    /// accepts the `Build` auxiliary mode.
    Moba,
    /// God/editor mode: free cursor camera, no gameplay locks.
    God,
    /// Scene-wide asset management (property/library of the whole scene):
    /// available from god mode only.
    Assets,
}

impl MainMode {
    pub const ALL: [MainMode; 4] = [MainMode::Arpg, MainMode::Moba, MainMode::God, MainMode::Assets];

    pub const fn id(self) -> &'static str {
        match self {
            MainMode::Arpg => "arpg",
            MainMode::Moba => "moba",
            MainMode::God => "god",
            MainMode::Assets => "assets",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            MainMode::Arpg => "ARPG",
            MainMode::Moba => "MOBA",
            MainMode::God => "GOD",
            MainMode::Assets => "ASSETS",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "arpg" | "rpg" | "fps" | "firstperson" | "shooter" | "adventure" | "single" => {
                Some(MainMode::Arpg)
            }
            "moba" | "mob" => Some(MainMode::Moba),
            "god" | "editor" | "free" => Some(MainMode::God),
            "asset" | "assets" | "library" => Some(MainMode::Assets),
            _ => None,
        }
    }

    /// Auxiliary modes that may be loaded under this main mode.
    pub fn allowed_aux(self) -> &'static [AuxMode] {
        match self {
            MainMode::Arpg => &[AuxMode::Melee, AuxMode::Fps],
            MainMode::Moba => &[AuxMode::Build],
            MainMode::God | MainMode::Assets => &[],
        }
    }

    /// Camera rig, control scheme and selection preset owned by this mode.
    /// MOBA's lock fields are filled from `LudifexModes::moba_lock`.
    pub fn preset(self) -> ModePreset {
        match self {
            MainMode::Arpg => ModePreset {
                control: ControlMode::Rpg,
                rig: CameraRig::ThirdPerson,
                camera_mode: CameraMode::Roam,
                view_distance: Some(4.5),
                topdown_follow: true,
                selection_locked: true,
            },
            MainMode::Moba => ModePreset {
                control: ControlMode::Rts,
                rig: CameraRig::TopDown,
                camera_mode: CameraMode::Roam,
                view_distance: None,
                topdown_follow: true,
                selection_locked: true,
            },
            MainMode::God => ModePreset {
                control: ControlMode::God,
                rig: CameraRig::Free,
                camera_mode: CameraMode::Fly,
                view_distance: None,
                topdown_follow: false,
                selection_locked: false,
            },
            MainMode::Assets => ModePreset {
                control: ControlMode::God,
                rig: CameraRig::Free,
                camera_mode: CameraMode::Roam,
                view_distance: None,
                topdown_follow: false,
                selection_locked: true,
            },
        }
    }
}

/// Auxiliary (sub-)mode loaded on top of a main mode: ARPG + Melee/FPS
/// (ranged weapon style moves the camera forward), MOBA + Build (build mode
/// is a sub-mode of MOBA, bounded by its top-down viewport).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuxMode {
    Melee,
    Fps,
    Build,
}

impl AuxMode {
    pub const ALL: [AuxMode; 3] = [AuxMode::Melee, AuxMode::Fps, AuxMode::Build];

    pub const fn id(self) -> &'static str {
        match self {
            AuxMode::Melee => "melee",
            AuxMode::Fps => "fps",
            AuxMode::Build => "build",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            AuxMode::Melee => "MELEE",
            AuxMode::Fps => "FPS",
            AuxMode::Build => "BUILD",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "melee" | "fight" | "combat" | "格斗" => Some(AuxMode::Melee),
            "fps" | "shooter" | "射击" => Some(AuxMode::Fps),
            "build" | "builder" | "edit" => Some(AuxMode::Build),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModePreset {
    pub control: ControlMode,
    pub rig: CameraRig,
    pub camera_mode: CameraMode,
    pub view_distance: Option<f32>,
    pub topdown_follow: bool,
    pub selection_locked: bool,
}

/// Global modal state: current main mode, configurable default mode, disabled
/// main modes, MOBA viewport lock and loaded auxiliary modes for the active
/// main mode.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct LudifexModes {
    pub main: MainMode,
    pub default: MainMode,
    disabled: [bool; 4],
    pub aux: Vec<AuxMode>,
    /// MOBA manual viewport lock: locked follows the protagonist and locks the
    /// selection; unlocked pans freely and selects any character.
    pub moba_lock: bool,
    pub revision: u64,
}

impl Default for LudifexModes {
    fn default() -> Self {
        Self {
            main: MainMode::Arpg,
            default: MainMode::Arpg,
            disabled: [false; 4],
            aux: Vec::new(),
            moba_lock: true,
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

    /// Manual MOBA viewport lock toggle. Returns whether the lock changed.
    pub fn set_moba_lock(&mut self, locked: bool) -> bool {
        if self.moba_lock == locked {
            return false;
        }
        self.moba_lock = locked;
        self.revision = self.revision.wrapping_add(1);
        true
    }

    pub fn toggle_moba_lock(&mut self) -> bool {
        self.moba_lock = !self.moba_lock;
        self.revision = self.revision.wrapping_add(1);
        self.moba_lock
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

    pub fn build_active(&self) -> bool {
        self.main == MainMode::Moba && self.has_aux(AuxMode::Build)
    }

    pub fn preset(&self) -> ModePreset {
        let mut preset = self.main.preset();
        if self.main == MainMode::Moba {
            preset.topdown_follow = self.moba_lock;
            preset.selection_locked = self.moba_lock;
        }
        preset
    }

    /// Camera rig after auxiliary modes: the ranged-weapon auxiliary style
    /// pulls the ARPG camera forward to a first-person-like framing.
    pub fn camera_rig(&self) -> CameraRig {
        if self.main == MainMode::Arpg && self.has_aux(AuxMode::Fps) {
            CameraRig::FirstPerson
        } else {
            self.preset().rig
        }
    }
}

/// Apply the active main mode's camera/control preset whenever modal state
/// changes. Camera rig and selection behaviour stay derived from the mode.
pub fn apply_mode_preset(
    modes: Res<LudifexModes>,
    mut camera: ResMut<LudifexCamera>,
    characters: Res<LudifexCharacters>,
    mut console: ResMut<LudifexConsole>,
    click_move: Option<ResMut<ClickMoveTarget>>,
) {
    if !modes.is_changed() {
        return;
    }
    let preset = modes.preset();
    camera.control = preset.control;
    camera.rig = modes.camera_rig();
    camera.mode = preset.camera_mode;
    camera.topdown_follow = preset.topdown_follow;
    camera.selection_locked = preset.selection_locked;
    if let Some(distance) = preset.view_distance {
        camera.view_distance = distance;
    }
    if camera.selection_locked {
        let protagonist = characters.protagonist().unwrap_or(0);
        console.selected_characters = vec![protagonist];
    }
    if camera.control != ControlMode::Rts
        && let Some(mut click_move) = click_move
    {
        click_move.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_mode_parse_and_presets() {
        assert_eq!(MainMode::parse("arpg"), Some(MainMode::Arpg));
        assert_eq!(MainMode::parse("rpg"), Some(MainMode::Arpg));
        assert_eq!(MainMode::parse("fps"), Some(MainMode::Arpg));
        assert_eq!(MainMode::parse("moba"), Some(MainMode::Moba));
        assert_eq!(MainMode::parse("rts"), None);
        assert_eq!(MainMode::parse("build"), None);
        assert_eq!(MainMode::parse("nope"), None);
        let arpg = MainMode::Arpg.preset();
        assert_eq!(arpg.rig, CameraRig::ThirdPerson);
        assert!(arpg.selection_locked);
        let moba = MainMode::Moba.preset();
        assert_eq!(moba.control, ControlMode::Rts);
        assert_eq!(moba.rig, CameraRig::TopDown);
        assert!(moba.topdown_follow && moba.selection_locked);
    }

    #[test]
    fn moba_lock_is_a_manual_toggle() {
        let mut modes = LudifexModes::default();
        modes.set_main(MainMode::Moba).unwrap();
        let locked = modes.preset();
        assert_eq!(locked.control, ControlMode::Rts);
        assert!(locked.topdown_follow && locked.selection_locked);
        assert!(modes.set_moba_lock(false));
        let unlocked = modes.preset();
        assert_eq!(unlocked.rig, CameraRig::TopDown);
        assert!(!unlocked.topdown_follow && !unlocked.selection_locked);
        assert!(modes.set_moba_lock(true));
        assert!(modes.preset().selection_locked);
    }

    #[test]
    fn default_and_disabled_modes() {
        let mut modes = LudifexModes::default();
        modes.set_default(MainMode::God).unwrap();
        assert_eq!(modes.default, MainMode::God);
        assert!(modes.disable(MainMode::God).is_err());
        modes.set_default(MainMode::Arpg).unwrap();
        modes.disable(MainMode::Moba).unwrap();
        assert!(modes.set_main(MainMode::Moba).is_err());
        modes.enable(MainMode::Moba);
        modes.set_main(MainMode::Moba).unwrap();
        assert_eq!(modes.main, MainMode::Moba);
    }

    #[test]
    fn assets_requires_god_mode() {
        let mut modes = LudifexModes::default();
        assert!(modes.set_main(MainMode::Assets).is_err());
        modes.set_main(MainMode::God).unwrap();
        assert!(modes.set_main(MainMode::Assets).is_ok());
        let presets = MainMode::Assets.preset();
        assert_eq!(presets.rig, CameraRig::Free);
        assert!(presets.selection_locked);
        assert_eq!(MainMode::God.preset().camera_mode, CameraMode::Fly);
    }

    #[test]
    fn ranged_auxiliary_style_pulls_the_arpg_camera_forward() {
        let mut modes = LudifexModes::default();
        assert_eq!(modes.camera_rig(), CameraRig::ThirdPerson);
        modes.set_aux(AuxMode::Fps, true).unwrap();
        assert_eq!(modes.camera_rig(), CameraRig::FirstPerson);
        modes.set_aux(AuxMode::Fps, false).unwrap();
        assert_eq!(modes.camera_rig(), CameraRig::ThirdPerson);
    }

    #[test]
    fn auxiliary_modes_follow_main_mode() {
        let mut modes = LudifexModes::default();
        modes.set_aux(AuxMode::Fps, true).unwrap();
        assert!(modes.has_aux(AuxMode::Fps));
        modes.set_main(MainMode::Moba).unwrap();
        assert!(modes.aux.is_empty());
        assert!(modes.set_aux(AuxMode::Melee, true).is_err());
        modes.set_main(MainMode::Arpg).unwrap();
        modes.set_aux(AuxMode::Melee, true).unwrap();
        assert!(modes.has_aux(AuxMode::Melee));
    }

    #[test]
    fn build_is_a_moba_auxiliary_mode_only() {
        let mut modes = LudifexModes::default();
        assert!(modes.set_aux(AuxMode::Build, true).is_err());
        modes.set_main(MainMode::Moba).unwrap();
        assert!(modes.set_aux(AuxMode::Build, true).is_ok());
        assert!(modes.build_active());
        modes.set_main(MainMode::Arpg).unwrap();
        assert!(!modes.build_active());
    }
}
