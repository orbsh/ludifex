use ludifex_bevy::{
    CameraMode, CameraRig, CharacterInfo, ConsoleContext, ControlMode, HelpTab, LudifexCamera,
    LudifexCharacters, LudifexConsole, LudifexModes, LudifexPointerMode, LudifexRenderSettings,
    MainMode, SculptTool, Selection, apply_topdown_rotate, apply_zoom, execute_console_line,
    set_flight_mode,
};
use ludifex_world::{HeightMap, World, chunk_from_coords};

fn run(
    world: &mut World,
    camera: &mut LudifexCamera,
    tool: &mut SculptTool,
    render: &mut LudifexRenderSettings,
    console: &mut LudifexConsole,
    line: &str,
) -> String {
    let characters = LudifexCharacters::default();
    let mut modes = LudifexModes::default();
    let mut ctx = ConsoleContext {
        world,
        camera,
        tool,
        render,
        characters: &characters,
        console,
        pointer: &mut LudifexPointerMode::default(),
        modes: &mut modes,
    };
    execute_console_line(&mut ctx, line)
}

fn run_with(
    world: &mut World,
    camera: &mut LudifexCamera,
    tool: &mut SculptTool,
    render: &mut LudifexRenderSettings,
    characters: &LudifexCharacters,
    console: &mut LudifexConsole,
    line: &str,
) -> String {
    let mut modes = LudifexModes::default();
    let mut ctx = ConsoleContext {
        world,
        camera,
        tool,
        render,
        characters,
        console,
        pointer: &mut LudifexPointerMode::default(),
        modes: &mut modes,
    };
    execute_console_line(&mut ctx, line)
}

#[test]
fn select_chunk_inspect_and_outside_map_refusal() {
    let mut world = World::new();
    world.set_heightmap(HeightMap::dev(3));
    let mut camera = LudifexCamera::default();
    let mut tool = SculptTool::default();
    let mut render = LudifexRenderSettings::default();
    let mut console = LudifexConsole::default();

    let reply = run(
        &mut world,
        &mut camera,
        &mut tool,
        &mut render,
        &mut console,
        "select chunk 4 4",
    );
    assert!(reply.contains("selected chunk"));
    assert_eq!(
        console.selected,
        Some(Selection::Chunk(chunk_from_coords(4, 4)))
    );
    let inspect = run(
        &mut world,
        &mut camera,
        &mut tool,
        &mut render,
        &mut console,
        "inspect",
    );
    assert!(inspect.contains("centre-height"), "{inspect}");
    let refused = run(
        &mut world,
        &mut camera,
        &mut tool,
        &mut render,
        &mut console,
        "select chunk 99 0",
    );
    assert!(refused.contains("outside"), "{refused}");
    assert_eq!(
        console.selected,
        Some(Selection::Chunk(chunk_from_coords(4, 4)))
    );
    run(
        &mut world,
        &mut camera,
        &mut tool,
        &mut render,
        &mut console,
        "select clear",
    );
    assert_eq!(console.selected, None);
}

#[test]
fn config_commands_edit_camera_tool_and_render_settings() {
    let mut world = World::new();
    let mut camera = LudifexCamera::default();
    let mut tool = SculptTool::default();
    let mut render = LudifexRenderSettings::default();
    let mut console = LudifexConsole::default();

    run(
        &mut world,
        &mut camera,
        &mut tool,
        &mut render,
        &mut console,
        "mode rpg",
    );
    run(
        &mut world,
        &mut camera,
        &mut tool,
        &mut render,
        &mut console,
        "camera eye 3.5",
    );
    run(
        &mut world,
        &mut camera,
        &mut tool,
        &mut render,
        &mut console,
        "tool mode smooth",
    );
    run(
        &mut world,
        &mut camera,
        &mut tool,
        &mut render,
        &mut console,
        "tool radius 6",
    );
    run(
        &mut world,
        &mut camera,
        &mut tool,
        &mut render,
        &mut console,
        "sun 8000",
    );
    run(
        &mut world,
        &mut camera,
        &mut tool,
        &mut render,
        &mut console,
        "ambient 200",
    );
    run(
        &mut world,
        &mut camera,
        &mut tool,
        &mut render,
        &mut console,
        "fog 40 120",
    );
    run(
        &mut world,
        &mut camera,
        &mut tool,
        &mut render,
        &mut console,
        "ui help render",
    );
    assert_eq!(camera.mode, ludifex_bevy::CameraMode::Roam);
    assert!((camera.eye_height - 3.5).abs() < 1e-4);
    assert_eq!(tool.mode, ludifex_world::SculptMode::Smooth);
    assert!((tool.radius - 6.0).abs() < 1e-4);
    assert!((render.sun_illuminance - 8000.0).abs() < 1e-3);
    assert!((render.ambient_brightness - 200.0).abs() < 1e-3);
    assert!((render.fog_start - 40.0).abs() < 1e-3);
    assert!((render.fog_end - 120.0).abs() < 1e-3);
    assert!(console.help_open);
    assert_eq!(console.tab, HelpTab::Render);
    assert!(console.revision >= 8);
    let before = console.output.len();
    run(
        &mut world,
        &mut camera,
        &mut tool,
        &mut render,
        &mut console,
        "bogus-command",
    );
    assert!(console.output.len() > before);
    assert!(console.output.last().unwrap().contains("unknown command"));
}

#[test]
fn sculpt_command_from_console_edits_heightfield_and_journals() {
    let mut world = World::new();
    world.set_heightmap(HeightMap::dev(5));
    let before = world.heightmap().unwrap().height_at(64.0, 64.0);
    let mut camera = LudifexCamera::default();
    let mut tool = SculptTool::default();
    let mut render = LudifexRenderSettings::default();
    let mut console = LudifexConsole::default();

    let reply = run(
        &mut world,
        &mut camera,
        &mut tool,
        &mut render,
        &mut console,
        "sculpt raise 64 64 4 1.5",
    );
    assert!(reply.contains("touched"), "{reply}");
    assert!(world.heightmap().unwrap().height_at(64.0, 64.0) > before + 0.4);
    assert_eq!(world.journal().len(), 1);
    let dirty = run(
        &mut world,
        &mut camera,
        &mut tool,
        &mut render,
        &mut console,
        "dirty",
    );
    assert!(dirty.contains("dirty chunks"), "{dirty}");
    let journal = run(
        &mut world,
        &mut camera,
        &mut tool,
        &mut render,
        &mut console,
        "journal 1",
    );
    assert!(journal.contains("SculptTerrain"), "{journal}");
}

#[test]
fn embodied_locks_selection_and_observer_lock_frees_it() {
    let characters = rules_characters();
    let mut world = World::new();
    let mut camera = LudifexCamera::default();
    let mut tool = SculptTool::default();
    let mut render = LudifexRenderSettings::default();
    let mut console = LudifexConsole::default();
    let mut pointer = LudifexPointerMode::default();
    let mut modes = LudifexModes::default();
    macro_rules! run {
        ($line:expr) => {{
            let mut ctx = ConsoleContext {
                world: &mut world,
                camera: &mut camera,
                tool: &mut tool,
                render: &mut render,
                characters: &characters,
                console: &mut console,
                pointer: &mut pointer,
                modes: &mut modes,
            };
            execute_console_line(&mut ctx, $line)
        }};
    }
    assert_eq!(camera.control, ControlMode::Embodied);
    assert!(camera.selection_locked);
    let reply = run!("select character 1 2");
    assert!(
        reply.contains("locks selection to protagonist 0"),
        "{reply}"
    );
    assert_eq!(console.selected_characters, vec![0]);
    let reply = run!("inspect");
    assert!(reply.contains("protagonist 0 (Hero)"), "{reply}");

    // Observer defaults to the locked viewport; `mode lock off` frees it (Command controls).
    let reply = run!("mode observer");
    assert!(reply.contains("mode = observer"), "{reply}");
    assert_eq!(camera.rig, CameraRig::TopDown);
    assert!(camera.topdown_follow && camera.selection_locked);
    let reply = run!("mode lock off");
    assert!(reply.contains("viewport lock = off"), "{reply}");
    assert!(!camera.selection_locked && !camera.topdown_follow);
    let reply = run!("select character 2 1 2");
    assert!(reply.contains("selected characters"), "{reply}");
    assert_eq!(console.selected_characters, vec![2, 1]);
    let reply = run!("inspect");
    assert!(reply.contains("2 (Bran)"), "{reply}");
    assert!(reply.contains("1 (Mira)"), "{reply}");
    let reply = run!("select all");
    assert!(reply.contains("selected characters"), "{reply}");
    assert_eq!(console.selected_characters, vec![0, 1, 2]);
    let reply = run!("select character 9");
    assert!(reply.contains("does not exist"), "{reply}");
    run!("select clear");
    assert!(console.selected_characters.is_empty());

    // Lock again: selection snaps back to the protagonist.
    let reply = run!("mode lock on");
    assert!(reply.contains("viewport lock = on"), "{reply}");
    assert!(camera.selection_locked);
    assert_eq!(console.selected_characters, vec![0]);
    assert_eq!(camera.rig, CameraRig::TopDown);

    let reply = run!("mode embodied");
    assert!(reply.contains("mode = embodied"), "{reply}");
    assert!(camera.selection_locked);
    assert_eq!(camera.rig, CameraRig::ThirdPerson);
    assert_eq!(console.selected_characters, vec![0]);
}

#[test]
fn camera_topdown_and_distance_commands_are_configurable() {
    let mut world = World::new();
    let mut camera = LudifexCamera::default();
    let mut tool = SculptTool::default();
    let mut render = LudifexRenderSettings::default();
    let mut console = LudifexConsole::default();
    let characters = LudifexCharacters::default();
    macro_rules! run {
        ($line:expr) => {
            run_with(
                &mut world,
                &mut camera,
                &mut tool,
                &mut render,
                &characters,
                &mut console,
                $line,
            )
        };
    }
    run!("camera distance 7.5");
    assert!((camera.view_distance - 7.5).abs() < 1e-4);
    run!("camera orbit 30");
    assert!((camera.topdown_distance - 30.0).abs() < 1e-4);
    run!("camera pitch 60");
    assert!((camera.topdown_pitch.to_degrees() - 60.0).abs() < 1e-2);
    run!("camera pitch 5");
    assert!((camera.topdown_pitch - ludifex_bevy::MIN_TOPDOWN_PITCH).abs() < 1e-4);
    assert!((camera.topdown_pitch.to_degrees() - 45.0).abs() < 1e-3);
    let summary = run!("camera");
    assert!(summary.contains("camera rig"), "{summary}");
    assert!(!summary.contains("viewport_lock"), "{summary}");
}

fn rules_characters() -> LudifexCharacters {
    LudifexCharacters {
        characters: vec![
            CharacterInfo {
                id: 0,
                name: "Hero".to_string(),
                protagonist: true,
                can_fly: true,
            },
            CharacterInfo {
                id: 1,
                name: "Mira".to_string(),
                protagonist: false,
                can_fly: false,
            },
            CharacterInfo {
                id: 2,
                name: "Bran".to_string(),
                protagonist: false,
                can_fly: false,
            },
        ],
    }
}

#[test]
fn flight_rules_follow_selection_and_mode() {
    let characters = rules_characters();
    let mut camera = LudifexCamera::default();
    let mut console = LudifexConsole::default();

    // Selection locked (default RPG): an empty selection falls back to the
    // protagonist, who can fly.
    assert!(set_flight_mode(&mut camera, &characters, &console, CameraMode::Fly).is_ok());
    assert_eq!(camera.mode, CameraMode::Fly);
    assert!(set_flight_mode(&mut camera, &characters, &console, CameraMode::Roam).is_ok());

    // Command with free selection: ground-only Mira cannot fly.
    camera.control = ControlMode::Command;
    camera.selection_locked = false;
    console.selected_characters = vec![1];
    let refused = set_flight_mode(&mut camera, &characters, &console, CameraMode::Fly)
        .expect_err("ground-only unit cannot fly");
    assert!(refused.contains("cannot fly"), "{refused}");
    assert_eq!(camera.mode, CameraMode::Roam);
    console.selected_characters = vec![0];
    assert!(set_flight_mode(&mut camera, &characters, &console, CameraMode::Fly).is_ok());
    assert!(set_flight_mode(&mut camera, &characters, &console, CameraMode::Roam).is_ok());

    // God mode ignores unit abilities.
    camera.control = ControlMode::God;
    console.selected_characters = vec![1];
    assert!(set_flight_mode(&mut camera, &characters, &console, CameraMode::Fly).is_ok());
}

#[test]
fn console_mode_build_aux_and_assets_rules() {
    let mut world = World::new();
    let mut camera = LudifexCamera::default();
    let mut tool = SculptTool::default();
    let mut render = LudifexRenderSettings::default();
    let mut console = LudifexConsole::default();
    let characters = rules_characters();
    let mut pointer = LudifexPointerMode::default();
    let mut modes = LudifexModes::default();
    macro_rules! run {
        ($line:expr) => {{
            let mut ctx = ConsoleContext {
                world: &mut world,
                camera: &mut camera,
                tool: &mut tool,
                render: &mut render,
                characters: &characters,
                console: &mut console,
                pointer: &mut pointer,
                modes: &mut modes,
            };
            execute_console_line(&mut ctx, $line)
        }};
    }
    assert!(run!("select character 2 1").contains("locks selection"));

    // Observer unlocked via `mode command` alias: free selection and camera.
    let reply = run!("mode command");
    assert!(reply.contains("mode = observer"), "{reply}");
    assert_eq!(modes.main, MainMode::Observer);
    assert!(!modes.observer_lock);
    assert!(!camera.selection_locked && !camera.topdown_follow);
    assert_eq!(camera.control, ControlMode::Command);
    assert!(run!("select character 1").contains("selected characters"));
    let reply = run!("camera flight fly");
    assert!(reply.contains("cannot fly"), "{reply}");
    assert_eq!(camera.mode, CameraMode::Roam);
    run!("select character 0");
    assert!(run!("camera flight fly").contains("camera mode = fly"));
    assert_eq!(camera.mode, CameraMode::Fly);

    // Embodied: third-person rig; the ranged auxiliary pulls the camera forward.
    let reply = run!("mode embodied");
    assert!(reply.contains("mode = embodied"), "{reply}");
    assert_eq!(camera.rig, CameraRig::ThirdPerson);
    assert!(camera.selection_locked);
    let reply = run!("mode aux aim");
    assert!(reply.contains("loaded"), "{reply}");
    assert_eq!(camera.rig, CameraRig::FirstPerson);
    assert_eq!(modes.camera_rig(), CameraRig::FirstPerson);
    let reply = run!("mode aux aim");
    assert!(reply.contains("unloaded"), "{reply}");
    assert_eq!(camera.rig, CameraRig::ThirdPerson);

    // Build is the Observer auxiliary mode; `mode build` is shorthand.
    let reply = run!("mode build");
    assert!(reply.contains("mode = observer + aux build"), "{reply}");
    assert_eq!(modes.main, MainMode::Observer);
    assert!(modes.has_aux(ludifex_bevy::AuxMode::Build));
    assert_eq!(camera.rig, CameraRig::TopDown);
    let reply = run!("mode aux build");
    assert!(reply.contains("unloaded"), "{reply}");
    let reply = run!("mode aux melee");
    assert!(reply.contains("no auxiliary mode"), "{reply}");

    run!("mode lock off");
    assert!(!modes.observer_lock);
    run!("mode lock on");
    assert!(modes.observer_lock);

    run!("mode default arpg");
    let reply = run!("mode disable arpg");
    assert!(reply.contains("default mode"), "{reply}");
    run!("mode disable observer");
    let reply = run!("mode observer");
    assert!(reply.contains("disabled"), "{reply}");
    run!("mode enable observer");
    let reply = run!("mode observer");
    assert!(reply.contains("mode = observer"), "{reply}");

    run!("mode embodied");
    let reply = run!("mode assets");
    assert!(reply.contains("only available in god mode"), "{reply}");
    run!("mode god");
    let reply = run!("mode assets");
    assert!(reply.contains("mode = assets"), "{reply}");
    assert_eq!(camera.rig, CameraRig::Free);
    assert_eq!(camera.control, ControlMode::God);
}

#[test]
fn wheel_zoom_only_moves_the_topdown_distance() {
    use bevy::math::Vec2;
    let mut camera = LudifexCamera::default();
    assert_eq!(camera.rig, CameraRig::ThirdPerson);
    let initial = camera.view_distance;
    // The wheel is the leg action input; Embodied does not zoom with it.
    assert!(!apply_zoom(&mut camera, 1.0));
    assert_eq!(camera.view_distance, initial);
    camera.rig = CameraRig::FirstPerson;
    assert!(!apply_zoom(&mut camera, 1.0));
    camera.rig = CameraRig::Free;
    assert!(!apply_zoom(&mut camera, 1.0));
    camera.rig = CameraRig::TopDown;
    let distance = camera.topdown_distance;
    assert!(apply_zoom(&mut camera, 1.0));
    assert!(camera.topdown_distance < distance);
    assert!(apply_zoom(&mut camera, 100.0));
    assert_eq!(camera.topdown_distance, ludifex_bevy::MIN_TOPDOWN_DISTANCE);
    assert!(apply_zoom(&mut camera, -100.0));
    assert_eq!(camera.topdown_distance, ludifex_bevy::MAX_TOPDOWN_DISTANCE);

    // Alt+mouse rotates only the top-down rig: horizontal motion orbits yaw,
    // vertical motion adjusts pitch within limits (45–85°); the orbit
    // distance stays the same so the camera never moves closer.
    camera.topdown_yaw = 0.0;
    camera.topdown_pitch = std::f32::consts::FRAC_PI_4;
    let rotated_distance = camera.topdown_distance;
    assert!(apply_topdown_rotate(&mut camera, Vec2::new(100.0, 0.0)));
    assert!(camera.topdown_yaw < 0.0);
    assert_eq!(camera.topdown_pitch, std::f32::consts::FRAC_PI_4);
    assert_eq!(camera.topdown_distance, rotated_distance);
    assert!(apply_topdown_rotate(&mut camera, Vec2::new(0.0, 100_000.0)));
    assert_eq!(camera.topdown_pitch, ludifex_bevy::MAX_TOPDOWN_PITCH);
    assert_eq!(camera.topdown_distance, rotated_distance);
    assert!(apply_topdown_rotate(
        &mut camera,
        Vec2::new(0.0, -100_000.0)
    ));
    assert_eq!(camera.topdown_pitch, ludifex_bevy::MIN_TOPDOWN_PITCH);
    assert!(
        (camera.topdown_pitch.to_degrees() - 45.0).abs() < 1e-3,
        "top-down pitch never drops below 45 degrees"
    );
    assert_eq!(camera.topdown_distance, rotated_distance);
    camera.rig = CameraRig::ThirdPerson;
    let yaw = camera.topdown_yaw;
    assert!(!apply_topdown_rotate(&mut camera, Vec2::new(10.0, 10.0)));
    assert_eq!(camera.topdown_yaw, yaw);
}
