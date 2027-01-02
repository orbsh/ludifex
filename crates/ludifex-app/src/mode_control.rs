//! Unified mode control: the one place that turns keyboard input into mode
//! transitions on the `LudifexModes` state machine (ADR-0040).
//!
//! Mode keys live here, not in UI/build/teleport modules:
//! - Tab: `ModeTransition::TogglePlayMode` (Embodied <-> Observer)
//! - Esc: `ModeTransition::ExitAllAux` (exits Build / Aim / Melee)
//! - V (Observer): `ModeTransition::ToggleObserverLock` (viewport lock)
//! - B / Ctrl+B (Observer): Build auxiliary mode entry/exit with the build
//!   editor hooks (open radial / toggle terrain / exit editor)
//!
//! The build editor's own stages (Radial / Terrain / Kind + per-kind stages)
//! remain inside `BuildState`; `sync_main_mode_with_build` derives them from
//! the auxiliary mode presence. Mode switching stays outside the gameplay
//! stream: modes only classify input (see ADR-0040).

use bevy::prelude::*;
use ludifex_bevy::{AuxMode, LudifexConsole, LudifexModes, MainMode, ModeTransition};

use crate::build::{BuildDrag, BuildMode, BuildState};

pub struct LudifexModeControlPlugin;

impl Plugin for LudifexModeControlPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            drive_mode_transitions.before(crate::build::sync_main_mode_with_build),
        );
    }
}

fn drive_mode_transitions(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut console: ResMut<LudifexConsole>,
    mut modes: ResMut<LudifexModes>,
    mut build: ResMut<BuildState>,
    mut drag: ResMut<BuildDrag>,
) {
    if console.open || console.help_open {
        return;
    }
    let Some(keys) = keys else {
        return;
    };
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);

    // Esc exits every auxiliary mode (Build / Aim / Melee) through the machine.
    if keys.just_pressed(KeyCode::Escape)
        && !modes.aux.is_empty()
        && let Ok(change) = modes.apply(ModeTransition::ExitAllAux)
        && change.aux_changed
    {
        if build.mode != BuildMode::Idle {
            build.exit_mode();
            drag.reset();
        }
        console.log("auxiliary mode cleared");
        console.revision = console.revision.wrapping_add(1);
    }

    // Tab is the only key that switches main play modes.
    if keys.just_pressed(KeyCode::Tab)
        && let Ok(change) = modes.apply(ModeTransition::TogglePlayMode)
        && change.main_changed
    {
        console.log(format!("mode = {}", modes.main.id()));
        console.revision = console.revision.wrapping_add(1);
    }

    // V toggles the Observer viewport/selection lock.
    if keys.just_pressed(KeyCode::KeyV)
        && modes.main == MainMode::Observer
        && let Ok(change) = modes.apply(ModeTransition::ToggleObserverLock)
        && change.observer_lock_changed
    {
        console.log(format!(
            "moba viewport lock = {}",
            if modes.observer_lock { "on" } else { "off" }
        ));
        console.revision = console.revision.wrapping_add(1);
    }

    // B / Ctrl+B own the Build auxiliary mode: the build editor's entry mode is
    // the machine's aux presence plus the build stage it opens.
    if keys.just_pressed(KeyCode::KeyB) && modes.main == MainMode::Observer {
        if ctrl {
            if build.mode == BuildMode::Terrain {
                build.exit_mode();
                let _ = modes.apply(ModeTransition::ExitAux(AuxMode::Build));
            } else {
                build.toggle_terrain();
                let _ = modes.apply(ModeTransition::EnterAux(AuxMode::Build));
            }
        } else if build.mode == BuildMode::Idle {
            build.open_radial();
            let _ = modes.apply(ModeTransition::EnterAux(AuxMode::Build));
        } else {
            build.exit_mode();
            let _ = modes.apply(ModeTransition::ExitAux(AuxMode::Build));
        }
        drag.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::BuildState;
    use ludifex_bevy::{AuxMode, LudifexConsole, LudifexModes, MainMode};

    fn setup() -> App {
        let mut app = App::new();
        app.init_resource::<LudifexModes>()
            .init_resource::<LudifexConsole>()
            .init_resource::<BuildState>()
            .init_resource::<BuildDrag>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, drive_mode_transitions);
        app
    }

    fn press(app: &mut App, key: KeyCode) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
    }

    fn clear(app: &mut App) {
        let mut keys = app
            .world_mut()
            .resource_mut::<ButtonInput<KeyCode>>();
        for key in [
            KeyCode::Tab,
            KeyCode::KeyB,
            KeyCode::Escape,
            KeyCode::KeyV,
            KeyCode::ControlLeft,
        ] {
            keys.release(key);
        }
        keys.clear();
    }

    #[test]
    fn tab_b_esc_and_ctrl_b_go_through_the_mode_machine() {
        let mut app = setup();
        press(&mut app, KeyCode::Tab);
        app.update();
        assert_eq!(
            app.world().resource::<LudifexModes>().main,
            MainMode::Observer
        );
        clear(&mut app);
        // B opens the build radial menu and loads the Build auxiliary mode.
        press(&mut app, KeyCode::KeyB);
        app.update();
        assert!(
            app.world()
                .resource::<LudifexModes>()
                .has_aux(AuxMode::Build)
        );
        assert_eq!(app.world().resource::<BuildState>().mode, BuildMode::Radial);
        clear(&mut app);
        // Esc clears the auxiliary mode and leaves the build editor.
        press(&mut app, KeyCode::Escape);
        app.update();
        assert!(
            !app.world()
                .resource::<LudifexModes>()
                .has_aux(AuxMode::Build)
        );
        assert_eq!(app.world().resource::<BuildState>().mode, BuildMode::Idle);
        clear(&mut app);
        // Ctrl+B enters terrain editing directly with the Build auxiliary.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ControlLeft);
        press(&mut app, KeyCode::KeyB);
        app.update();
        assert!(
            app.world()
                .resource::<LudifexModes>()
                .has_aux(AuxMode::Build)
        );
        assert_eq!(
            app.world().resource::<BuildState>().mode,
            BuildMode::Terrain
        );
        clear(&mut app);
        // Tab parks the Build auxiliary and the editor stage; Tab back restores
        // both exactly (a main-mode round trip changes nothing).
        press(&mut app, KeyCode::Tab);
        app.update();
        clear(&mut app);
        assert_eq!(
            app.world().resource::<LudifexModes>().main,
            MainMode::Embodied
        );
        assert!(app.world().resource::<LudifexModes>().aux.is_empty());
        assert_eq!(
            app.world().resource::<BuildState>().mode,
            BuildMode::Terrain
        );
        press(&mut app, KeyCode::Tab);
        app.update();
        clear(&mut app);
        assert_eq!(
            app.world().resource::<LudifexModes>().main,
            MainMode::Observer
        );
        assert!(
            app.world()
                .resource::<LudifexModes>()
                .has_aux(AuxMode::Build)
        );
        assert_eq!(
            app.world().resource::<BuildState>().mode,
            BuildMode::Terrain
        );
        // An explicit Esc cancel stays cancelled across a Tab round trip.
        press(&mut app, KeyCode::Escape);
        app.update();
        clear(&mut app);
        assert!(
            !app.world()
                .resource::<LudifexModes>()
                .has_aux(AuxMode::Build)
        );
        press(&mut app, KeyCode::Tab);
        app.update();
        clear(&mut app);
        press(&mut app, KeyCode::Tab);
        app.update();
        clear(&mut app);
        assert!(
            !app.world()
                .resource::<LudifexModes>()
                .has_aux(AuxMode::Build)
        );
    }
}

