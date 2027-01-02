//! Modal operation system: two play modes (Embodied / Observer; 代入 / 旁观)
//! plus editor modes, camera/control presets, configurable default,
//! disableable modes and auxiliary modes.
//!
//! Embodied merges the old first-person and third-person play: the camera
//! sits behind and above the head, and a ranged weapon (the `aim` auxiliary,
//! 瞄准) moves it forward toward a first-person framing. Observer is the
//! top-down mode; its viewport/selection lock is a manual toggle
//! (`observer_lock`; unlocked = Command, 指挥) giving a free camera and
//! multi-select.

use bevy::prelude::*;

use crate::{CameraMode, CameraRig, ControlMode, LudifexCamera, LudifexCharacters, LudifexConsole};

/// A primary operation mode. Each main mode owns the camera rig, control
/// scheme and selection preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MainMode {
    /// Embodied play mode (代入; internal alias Embodied): third-person camera
    /// behind and above the head (ranged weapon pushes it forward to a
    /// first-person framing), single protagonist.
    Embodied,
    /// Observer play mode (旁观; internal alias Observer): top-down; camera and
    /// selection locked to the protagonist while `observer_lock` is on; with
    /// the lock off it is the Command state (指挥, free pan, multi-select).
    /// The only main mode that accepts the `Build` auxiliary mode.
    Observer,
    /// God/editor mode: free cursor camera, no gameplay locks.
    God,
    /// Scene-wide asset management (property/library of the whole scene):
    /// available from god mode only.
    Assets,
}

impl MainMode {
    pub const ALL: [MainMode; 4] = [
        MainMode::Embodied,
        MainMode::Observer,
        MainMode::God,
        MainMode::Assets,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            MainMode::Embodied => "embodied",
            MainMode::Observer => "observer",
            MainMode::God => "god",
            MainMode::Assets => "assets",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            MainMode::Embodied => "EMBODIED",
            MainMode::Observer => "OBSERVER",
            MainMode::God => "GOD",
            MainMode::Assets => "ASSETS",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "embodied" | "代入" | "arpg" | "rpg" | "fps" | "firstperson" | "shooter"
            | "adventure" | "single" => Some(MainMode::Embodied),
            "observer" | "旁观" | "moba" | "mob" => Some(MainMode::Observer),
            "god" | "editor" | "free" => Some(MainMode::God),
            "asset" | "assets" | "library" => Some(MainMode::Assets),
            _ => None,
        }
    }

    /// Auxiliary modes that may be loaded under this main mode.
    pub fn allowed_aux(self) -> &'static [AuxMode] {
        match self {
            MainMode::Embodied => &[AuxMode::Melee, AuxMode::Aim],
            MainMode::Observer => &[AuxMode::Build],
            MainMode::God | MainMode::Assets => &[],
        }
    }

    /// Camera rig, control scheme and selection preset owned by this mode.
    /// Observer's lock fields are filled from `LudifexModes::observer_lock`.
    pub fn preset(self) -> ModePreset {
        match self {
            MainMode::Embodied => ModePreset {
                control: ControlMode::Embodied,
                rig: CameraRig::ThirdPerson,
                camera_mode: CameraMode::Roam,
                topdown_follow: true,
                selection_locked: true,
            },
            MainMode::Observer => ModePreset {
                control: ControlMode::Command,
                rig: CameraRig::TopDown,
                camera_mode: CameraMode::Roam,
                topdown_follow: true,
                selection_locked: true,
            },
            MainMode::God => ModePreset {
                control: ControlMode::God,
                rig: CameraRig::Free,
                camera_mode: CameraMode::Fly,
                topdown_follow: false,
                selection_locked: false,
            },
            MainMode::Assets => ModePreset {
                control: ControlMode::God,
                rig: CameraRig::Free,
                camera_mode: CameraMode::Roam,
                topdown_follow: false,
                selection_locked: true,
            },
        }
    }
}

/// Auxiliary (sub-)mode loaded on top of a main mode: Embodied + Melee/Aim
/// (the Aim state, 瞄准: a ranged weapon pulls the camera forward), Observer
/// + Build (建造: build mode bounded by the top-down viewport).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuxMode {
    Melee,
    Aim,
    Build,
}

impl AuxMode {
    pub const ALL: [AuxMode; 3] = [AuxMode::Melee, AuxMode::Aim, AuxMode::Build];

    pub const fn id(self) -> &'static str {
        match self {
            AuxMode::Melee => "melee",
            AuxMode::Aim => "aim",
            AuxMode::Build => "build",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            AuxMode::Melee => "MELEE",
            AuxMode::Aim => "AIM",
            AuxMode::Build => "BUILD",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "melee" | "fight" | "combat" | "格斗" => Some(AuxMode::Melee),
            "aim" | "瞄准" | "fps" | "shooter" | "射击" => Some(AuxMode::Aim),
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
    pub topdown_follow: bool,
    pub selection_locked: bool,
}

/// Every legal change to the mode state. The mode machine (`LudifexModes::apply`)
/// is the single place that validates and applies these; UI, build editor,
/// teleport skill and console all go through it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeTransition {
    /// Switch the main mode (console / start mode). Guarded by enabled and
    /// Assets-requires-God; switching main clears the auxiliary modes.
    SetMain(MainMode),
    /// Tab: fast switch Embodied <-> Observer (any other main mode falls to
    /// Embodied). Guarded like `SetMain`.
    TogglePlayMode,
    /// Observer viewport/selection lock.
    SetObserverLock(bool),
    ToggleObserverLock,
    /// Load an auxiliary mode; refused when the main mode does not allow it.
    EnterAux(AuxMode),
    /// Unload one auxiliary mode (no-op when absent).
    ExitAux(AuxMode),
    /// Toggle an auxiliary mode (same guard as `EnterAux`).
    ToggleAux(AuxMode),
    /// Esc: clear every auxiliary mode.
    ExitAllAux,
}

/// Structured result of one transition; lets the app controller log and sync
/// derived state (e.g. build editor, teleport skill) without re-deriving why.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModeChange {
    pub main_changed: bool,
    pub aux_changed: bool,
    pub observer_lock_changed: bool,
    pub entered_aux: Vec<AuxMode>,
    pub exited_aux: Vec<AuxMode>,
    pub changed: bool,
}

/// Global modal state: current main mode, configurable default mode, disabled
/// main modes, Observer viewport lock and loaded auxiliary modes for the active
/// main mode.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct LudifexModes {
    pub main: MainMode,
    pub default: MainMode,
    disabled: [bool; 4],
    pub aux: Vec<AuxMode>,
    /// Per-main-mode suspended auxiliary lists: switching main mode parks the
    /// active aux list here and restores the target mode's saved list, so a
    /// main-mode round trip (Tab twice) changes nothing. Only an explicit
    /// `ExitAllAux` (Esc) or an explicit aux command clears a list.
    aux_by_main: [Vec<AuxMode>; 4],
    /// Per-main-mode selection memory restored by `apply_mode_preset`.
    selection_by_main: [Vec<u32>; 4],
    /// Observer manual viewport lock: locked follows the protagonist and locks the
    /// selection; unlocked pans freely and selects any character.
    pub observer_lock: bool,
    pub revision: u64,
}

impl Default for LudifexModes {
    fn default() -> Self {
        Self {
            main: MainMode::Embodied,
            default: MainMode::Embodied,
            disabled: [false; 4],
            aux: Vec::new(),
            aux_by_main: std::array::from_fn(|_| Vec::new()),
            selection_by_main: std::array::from_fn(|_| Vec::new()),
            observer_lock: true,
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

    /// The mode state machine's only mutation entry: validate `transition`,
    /// update `main` / `aux` / `observer_lock`, bump `revision` when anything
    /// changed and report what changed. Every other mode method wraps this.
    pub fn apply(&mut self, transition: ModeTransition) -> Result<ModeChange, String> {
        let mut change = ModeChange::default();
        match transition {
            ModeTransition::SetMain(mode) => self.enter_main(mode, &mut change)?,
            ModeTransition::TogglePlayMode => {
                let target = if self.main == MainMode::Embodied {
                    MainMode::Observer
                } else {
                    MainMode::Embodied
                };
                self.enter_main(target, &mut change)?;
            }
            ModeTransition::SetObserverLock(locked) => {
                if self.observer_lock != locked {
                    self.observer_lock = locked;
                    change.observer_lock_changed = true;
                }
            }
            ModeTransition::ToggleObserverLock => {
                self.observer_lock = !self.observer_lock;
                change.observer_lock_changed = true;
            }
            ModeTransition::EnterAux(aux) => {
                self.check_aux(aux)?;
                if !self.aux.contains(&aux) {
                    self.aux.push(aux);
                    change.entered_aux.push(aux);
                    change.aux_changed = true;
                }
            }
            ModeTransition::ExitAux(aux) => {
                if self.aux.contains(&aux) {
                    self.aux.retain(|candidate| *candidate != aux);
                    change.exited_aux.push(aux);
                    change.aux_changed = true;
                }
            }
            ModeTransition::ToggleAux(aux) => {
                self.check_aux(aux)?;
                if let Some(index) = self.aux.iter().position(|candidate| *candidate == aux) {
                    self.aux.remove(index);
                    change.exited_aux.push(aux);
                    change.aux_changed = true;
                } else {
                    self.aux.push(aux);
                    change.entered_aux.push(aux);
                    change.aux_changed = true;
                }
            }
            ModeTransition::ExitAllAux => {
                if !self.aux.is_empty() {
                    change.exited_aux = std::mem::take(&mut self.aux);
                    change.aux_changed = true;
                }
            }
        }
        change.changed =
            change.main_changed || change.aux_changed || change.observer_lock_changed;
        if change.changed {
            self.revision = self.revision.wrapping_add(1);
        }
        Ok(change)
    }

    fn enter_main(&mut self, mode: MainMode, change: &mut ModeChange) -> Result<(), String> {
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
            let old_index = Self::index(self.main);
            let old_aux = std::mem::take(&mut self.aux);
            self.aux_by_main[old_index] = old_aux.clone();
            let new_index = Self::index(mode);
            let restored = std::mem::take(&mut self.aux_by_main[new_index]);
            self.aux = restored
                .into_iter()
                .filter(|aux| mode.allowed_aux().contains(aux))
                .collect();
            change.main_changed = true;
            change.exited_aux = old_aux
                .iter()
                .copied()
                .filter(|aux| !self.aux.contains(aux))
                .collect();
            change.entered_aux = self
                .aux
                .iter()
                .copied()
                .filter(|aux| !old_aux.contains(aux))
                .collect();
            change.aux_changed = !change.exited_aux.is_empty() || !change.entered_aux.is_empty();
            self.main = mode;
        }
        Ok(())
    }

    fn check_aux(&self, aux: AuxMode) -> Result<(), String> {
        if !self.main.allowed_aux().contains(&aux) {
            return Err(format!(
                "mode `{}` has no auxiliary mode `{}`",
                self.main.id(),
                aux.id()
            ));
        }
        Ok(())
    }

    pub fn set_main(&mut self, mode: MainMode) -> Result<(), String> {
        self.apply(ModeTransition::SetMain(mode)).map(|_| ())
    }

    /// Manual Observer viewport lock set. Returns whether the lock changed.
    pub fn set_observer_lock(&mut self, locked: bool) -> bool {
        let was = self.observer_lock;
        let _ = self.apply(ModeTransition::SetObserverLock(locked));
        self.observer_lock != was
    }

    /// Manual Observer viewport lock toggle. Returns the new lock value.
    pub fn toggle_observer_lock(&mut self) -> bool {
        let _ = self.apply(ModeTransition::ToggleObserverLock);
        self.observer_lock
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

    /// Toggle an auxiliary mode. Returns whether it is loaded after the call.
    pub fn toggle_aux(&mut self, aux: AuxMode) -> Result<bool, String> {
        let change = self.apply(ModeTransition::ToggleAux(aux))?;
        Ok(!change.exited_aux.contains(&aux))
    }

    pub fn set_aux(&mut self, aux: AuxMode, loaded: bool) -> Result<(), String> {
        let transition = if loaded {
            ModeTransition::EnterAux(aux)
        } else {
            ModeTransition::ExitAux(aux)
        };
        self.apply(transition).map(|_| ())
    }

    pub fn clear_aux(&mut self) {
        let _ = self.apply(ModeTransition::ExitAllAux);
    }

    pub fn has_aux(&self, aux: AuxMode) -> bool {
        self.aux.contains(&aux)
    }

    pub fn build_active(&self) -> bool {
        self.main == MainMode::Observer && self.has_aux(AuxMode::Build)
    }

    pub fn preset(&self) -> ModePreset {
        let mut preset = self.main.preset();
        if self.main == MainMode::Observer {
            preset.topdown_follow = self.observer_lock;
            preset.selection_locked = self.observer_lock;
        }
        preset
    }

    /// Camera rig after auxiliary modes: the ranged-weapon auxiliary style
    /// pulls the Embodied camera forward to a first-person-like framing.
    pub fn camera_rig(&self) -> CameraRig {
        if self.main == MainMode::Embodied && self.has_aux(AuxMode::Aim) {
            CameraRig::FirstPerson
        } else {
            self.preset().rig
        }
    }
}

/// Apply the active main mode's camera/control preset whenever modal state
/// changes. Camera rig and selection behaviour stay derived from the mode.
pub fn apply_mode_preset(
    mut modes: ResMut<LudifexModes>,
    mut camera: ResMut<LudifexCamera>,
    characters: Res<LudifexCharacters>,
    mut console: ResMut<LudifexConsole>,
    mut last_main: Local<Option<MainMode>>,
) {
    if !modes.is_changed() {
        return;
    }
    let main = modes.main;
    if let Some(previous) = *last_main
        && previous != main
    {
        // Park the previous main mode's selection and restore the target's, so
        // a main-mode round trip keeps each mode's selection context.
        let modes_mut = modes.bypass_change_detection();
        modes_mut.selection_by_main[LudifexModes::index(previous)] =
            console.selected_characters.clone();
        let saved = modes_mut.selection_by_main[LudifexModes::index(main)].clone();
        if !saved.is_empty() {
            console.selected_characters = saved;
        }
    }
    *last_main = Some(main);
    let preset = modes.preset();
    camera.control = preset.control;
    camera.rig = modes.camera_rig();
    camera.mode = preset.camera_mode;
    camera.topdown_follow = preset.topdown_follow;
    camera.selection_locked = preset.selection_locked;
    // View distance and top-down orbit state are the player's view state:
    // preset application keeps them instead of resetting on every switch.
    if camera.selection_locked {
        let protagonist = characters.protagonist().unwrap_or(0);
        console.selected_characters = vec![protagonist];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_mode_parse_and_presets() {
        assert_eq!(MainMode::parse("embodied"), Some(MainMode::Embodied));
        assert_eq!(MainMode::parse("代入"), Some(MainMode::Embodied));
        assert_eq!(MainMode::parse("arpg"), Some(MainMode::Embodied));
        assert_eq!(MainMode::parse("observer"), Some(MainMode::Observer));
        assert_eq!(MainMode::parse("旁观"), Some(MainMode::Observer));
        assert_eq!(MainMode::parse("moba"), Some(MainMode::Observer));
        assert_eq!(MainMode::parse("command"), None);
        assert_eq!(MainMode::parse("build"), None);
        assert_eq!(MainMode::parse("nope"), None);
        let arpg = MainMode::Embodied.preset();
        assert_eq!(arpg.rig, CameraRig::ThirdPerson);
        assert!(arpg.selection_locked);
        let moba = MainMode::Observer.preset();
        assert_eq!(moba.control, ControlMode::Command);
        assert_eq!(moba.rig, CameraRig::TopDown);
        assert!(moba.topdown_follow && moba.selection_locked);
    }

    #[test]
    fn observer_lock_is_a_manual_toggle() {
        let mut modes = LudifexModes::default();
        modes.set_main(MainMode::Observer).unwrap();
        let locked = modes.preset();
        assert_eq!(locked.control, ControlMode::Command);
        assert!(locked.topdown_follow && locked.selection_locked);
        assert!(modes.set_observer_lock(false));
        let unlocked = modes.preset();
        assert_eq!(unlocked.rig, CameraRig::TopDown);
        assert!(!unlocked.topdown_follow && !unlocked.selection_locked);
        assert!(modes.set_observer_lock(true));
        assert!(modes.preset().selection_locked);
    }

    #[test]
    fn default_and_disabled_modes() {
        let mut modes = LudifexModes::default();
        modes.set_default(MainMode::God).unwrap();
        assert_eq!(modes.default, MainMode::God);
        assert!(modes.disable(MainMode::God).is_err());
        modes.set_default(MainMode::Embodied).unwrap();
        modes.disable(MainMode::Observer).unwrap();
        assert!(modes.set_main(MainMode::Observer).is_err());
        modes.enable(MainMode::Observer);
        modes.set_main(MainMode::Observer).unwrap();
        assert_eq!(modes.main, MainMode::Observer);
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
        modes.set_aux(AuxMode::Aim, true).unwrap();
        assert_eq!(modes.camera_rig(), CameraRig::FirstPerson);
        modes.set_aux(AuxMode::Aim, false).unwrap();
        assert_eq!(modes.camera_rig(), CameraRig::ThirdPerson);
    }

    #[test]
    fn auxiliary_modes_follow_main_mode() {
        let mut modes = LudifexModes::default();
        modes.set_aux(AuxMode::Aim, true).unwrap();
        assert!(modes.has_aux(AuxMode::Aim));
        modes.set_main(MainMode::Observer).unwrap();
        assert!(modes.aux.is_empty());
        assert!(modes.set_aux(AuxMode::Melee, true).is_err());
        modes.set_main(MainMode::Embodied).unwrap();
        modes.set_aux(AuxMode::Melee, true).unwrap();
        assert!(modes.has_aux(AuxMode::Melee));
    }

    #[test]
    fn build_is_a_moba_auxiliary_mode_only() {
        let mut modes = LudifexModes::default();
        assert!(modes.set_aux(AuxMode::Build, true).is_err());
        modes.set_main(MainMode::Observer).unwrap();
        assert!(modes.set_aux(AuxMode::Build, true).is_ok());
        assert!(modes.build_active());
        modes.set_main(MainMode::Embodied).unwrap();
        assert!(!modes.build_active());
    }

    #[test]
    fn transitions_go_through_apply_and_report_changes() {
        let mut modes = LudifexModes::default();
        let change = modes.apply(ModeTransition::TogglePlayMode).unwrap();
        assert!(change.main_changed && change.changed);
        assert_eq!(modes.main, MainMode::Observer);
        let revision = modes.revision;
        let change = modes.apply(ModeTransition::TogglePlayMode).unwrap();
        assert!(change.main_changed);
        assert_eq!(modes.main, MainMode::Embodied);
        assert_eq!(modes.revision, revision + 1);
        // Switching main mode clears auxiliary modes and reports them.
        modes.set_aux(AuxMode::Aim, true).unwrap();
        assert!(modes.has_aux(AuxMode::Aim));
        let change = modes.apply(ModeTransition::TogglePlayMode).unwrap();
        assert_eq!(modes.main, MainMode::Observer);
        assert!(modes.aux.is_empty());
        assert_eq!(change.exited_aux, vec![AuxMode::Aim]);
        assert!(change.aux_changed && change.changed);
        // A no-op transition leaves revision untouched.
        let revision = modes.revision;
        let change = modes.apply(ModeTransition::ExitAllAux).unwrap();
        assert!(!change.changed);
        assert_eq!(modes.revision, revision);
    }

    #[test]
    fn auxiliary_and_lock_transitions_keep_their_guards() {
        let mut modes = LudifexModes::default();
        // Embodied allows Aim/Melee, refuses Build.
        assert!(modes.apply(ModeTransition::EnterAux(AuxMode::Build)).is_err());
        let change = modes.apply(ModeTransition::EnterAux(AuxMode::Aim)).unwrap();
        assert!(change.aux_changed && modes.has_aux(AuxMode::Aim));
        let change = modes.apply(ModeTransition::EnterAux(AuxMode::Aim)).unwrap();
        assert!(!change.changed, "entering a loaded aux mode is a no-op");
        let change = modes.apply(ModeTransition::ExitAllAux).unwrap();
        assert_eq!(change.exited_aux, vec![AuxMode::Aim]);
        assert!(modes.aux.is_empty());
        // Observer: Tab clears aux; lock transitions report the change.
        modes.set_main(MainMode::Observer).unwrap();
        let change = modes.apply(ModeTransition::ToggleObserverLock).unwrap();
        assert!(change.observer_lock_changed);
        assert!(!modes.observer_lock);
        let change = modes.apply(ModeTransition::SetObserverLock(false)).unwrap();
        assert!(!change.changed);
        // Disabled main mode is refused by TogglePlayMode.
        modes.set_main(MainMode::Embodied).unwrap();
        modes.set_default(MainMode::Embodied).unwrap();
        modes.disable(MainMode::Observer).unwrap();
        assert!(modes.apply(ModeTransition::TogglePlayMode).is_err());
        assert_eq!(modes.main, MainMode::Embodied);
    }


    #[test]
    fn main_mode_round_trip_restores_aux_and_lock() {
        let mut modes = LudifexModes::default();
        modes.set_main(MainMode::Observer).unwrap();
        modes.set_aux(AuxMode::Build, true).unwrap();
        modes.set_observer_lock(false);
        let snapshot = modes.clone();
        modes.apply(ModeTransition::TogglePlayMode).unwrap();
        assert_eq!(modes.main, MainMode::Embodied);
        assert!(modes.aux.is_empty(), "Build is parked, not active in Embodied");
        modes.apply(ModeTransition::TogglePlayMode).unwrap();
        assert_eq!(modes.main, MainMode::Observer);
        assert!(modes.has_aux(AuxMode::Build));
        assert!(!modes.observer_lock);
        assert_eq!(modes.main, snapshot.main);
        assert_eq!(modes.aux, snapshot.aux);
        assert_eq!(modes.observer_lock, snapshot.observer_lock);
        // Only an explicit exit clears the held aux state; a round trip after
        // Esc keeps it cleared.
        let change = modes.apply(ModeTransition::ExitAllAux).unwrap();
        assert_eq!(change.exited_aux, vec![AuxMode::Build]);
        modes.apply(ModeTransition::TogglePlayMode).unwrap();
        modes.apply(ModeTransition::TogglePlayMode).unwrap();
        assert!(modes.aux.is_empty());
        // Each main mode keeps its own aux memory.
        modes.set_main(MainMode::Embodied).unwrap();
        modes.set_aux(AuxMode::Aim, true).unwrap();
        modes.set_main(MainMode::Observer).unwrap();
        assert!(modes.aux.is_empty());
        modes.set_main(MainMode::Embodied).unwrap();
        assert!(modes.has_aux(AuxMode::Aim));
    }

    #[test]
    fn preset_application_keeps_view_state_and_restores_selection_per_main() {
        let mut app = App::new();
        app.init_resource::<LudifexConsole>()
            .init_resource::<LudifexCamera>()
            .init_resource::<LudifexCharacters>()
            .init_resource::<LudifexModes>()
            .add_systems(Update, apply_mode_preset);
        app.update();
        {
            let mut modes = app.world_mut().resource_mut::<LudifexModes>();
            modes.set_main(MainMode::Observer).unwrap();
            modes.set_observer_lock(false);
        }
        {
            let mut console = app.world_mut().resource_mut::<LudifexConsole>();
            console.selected_characters = vec![0, 2, 5];
        }
        {
            let mut camera = app.world_mut().resource_mut::<LudifexCamera>();
            camera.view_distance = 7.0;
            camera.topdown_focus = [12.0, -4.0];
        }
        app.update();
        assert_eq!(
            app.world()
                .resource::<LudifexConsole>()
                .selected_characters,
            vec![0, 2, 5]
        );
        // Embodied locks selection to the protagonist and keeps its own context.
        app.world_mut()
            .resource_mut::<LudifexModes>()
            .set_main(MainMode::Embodied)
            .unwrap();
        app.update();
        assert_eq!(
            app.world()
                .resource::<LudifexConsole>()
                .selected_characters,
            vec![0]
        );
        // Returning to Observer restores its selection, view distance and pan.
        {
            let mut modes = app.world_mut().resource_mut::<LudifexModes>();
            modes.set_main(MainMode::Observer).unwrap();
            modes.set_observer_lock(false);
        }
        app.update();
        assert_eq!(
            app.world()
                .resource::<LudifexConsole>()
                .selected_characters,
            vec![0, 2, 5]
        );
        let camera = app.world().resource::<LudifexCamera>();
        assert_eq!(camera.view_distance, 7.0);
        assert_eq!(camera.topdown_focus, [12.0, -4.0]);
    }

}
