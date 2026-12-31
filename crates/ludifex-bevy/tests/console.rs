use ludifex_bevy::{
    CharacterInfo, ConsoleContext, ControlMode, HelpTab, LockKind, LudifexCamera,
    LudifexCharacters, LudifexConsole, LudifexModes, LudifexPointerMode, LudifexRenderSettings,
    SculptTool, Selection, apply_zoom, execute_console_line, set_character_lock, toggle_lock,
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
fn rpg_fixes_the_protagonist_and_rts_selects_any_subset() {
    let characters = LudifexCharacters {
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
    };
    let mut world = World::new();
    let mut camera = LudifexCamera::default();
    let mut tool = SculptTool::default();
    let mut render = LudifexRenderSettings::default();
    let mut console = LudifexConsole::default();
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
    assert_eq!(camera.control, ControlMode::Rpg);
    assert!(camera.viewport_lock);
    let reply = run!("select character 1 2");
    assert!(reply.contains("rpg fixes"), "{reply}");
    assert_eq!(console.selected_characters, vec![0]);
    let reply = run!("inspect");
    assert!(reply.contains("protagonist 0 (Hero)"), "{reply}");

    let reply = run!("mode rts");
    assert!(reply.contains("mode = rts"), "{reply}");
    assert!(!camera.viewport_lock);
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
    let reply = run!("mode rpg");
    assert!(reply.contains("mode = rpg"), "{reply}");
    assert!(camera.viewport_lock);
    assert_eq!(console.selected_characters, vec![0]);
}

#[test]
fn viewport_lock_and_view_lock_are_configurable() {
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
    run!("camera viewport_lock off");
    assert!(!camera.viewport_lock);
    run!("camera view_lock on");
    assert!(camera.view_lock);
    run!("camera lock yaw 45");
    assert!((camera.locked_yaw.to_degrees() - 45.0).abs() < 1e-3);
    run!("camera lock pitch -30");
    assert!((camera.locked_pitch.to_degrees() + 30.0).abs() < 1e-3);
    run!("camera distance 7.5");
    assert!((camera.view_distance - 7.5).abs() < 1e-4);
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
fn lock_toggles_follow_god_rts_and_unit_flight_rules() {
    let characters = rules_characters();
    let mut camera = LudifexCamera::default();
    let mut console = LudifexConsole {
        selected_characters: vec![1, 2],
        ..Default::default()
    };

    // RPG: character lock toggles; enabling it snaps selection to protagonist.
    assert!(toggle_lock(LockKind::Character, &mut camera, &characters, &mut console).is_ok());
    assert!(!camera.character_lock);
    assert!(toggle_lock(LockKind::Character, &mut camera, &characters, &mut console).is_ok());
    assert!(camera.character_lock);
    assert_eq!(console.selected_characters, vec![0]);

    assert!(toggle_lock(LockKind::View, &mut camera, &characters, &mut console).is_ok());
    assert!(camera.view_lock);
    assert!(toggle_lock(LockKind::Viewport, &mut camera, &characters, &mut console).is_ok());
    assert!(!camera.viewport_lock);

    // RPG flight follows the protagonist's ability (Hero can fly).
    assert!(toggle_lock(LockKind::Flight, &mut camera, &characters, &mut console).is_ok());
    assert_eq!(camera.mode, ludifex_bevy::CameraMode::Fly);
    assert!(toggle_lock(LockKind::Flight, &mut camera, &characters, &mut console).is_ok());
    assert_eq!(camera.mode, ludifex_bevy::CameraMode::Roam);

    // Unlocked RPG selection: ground-only Mira cannot toggle flight.
    camera.character_lock = false;
    console.selected_characters = vec![1];
    let refused = toggle_lock(LockKind::Flight, &mut camera, &characters, &mut console)
        .expect_err("ground-only unit cannot fly");
    assert!(refused.contains("cannot fly"), "{refused}");
    assert_eq!(camera.mode, ludifex_bevy::CameraMode::Roam);

    // RTS: character-lock toggles are refused; flight uses selected units.
    camera.control = ControlMode::Rts;
    camera.character_lock = false;
    let refused = toggle_lock(LockKind::Character, &mut camera, &characters, &mut console)
        .expect_err("rts refuses character lock");
    assert!(refused.contains("rts does not allow"), "{refused}");
    assert!(set_character_lock(&mut camera, &characters, &mut console, true).is_err());
    assert!(!camera.character_lock);
    let refused = toggle_lock(LockKind::Flight, &mut camera, &characters, &mut console)
        .expect_err("Mira is ground-only");
    assert!(refused.contains("cannot fly"), "{refused}");
    console.selected_characters = vec![0];
    assert!(toggle_lock(LockKind::Flight, &mut camera, &characters, &mut console).is_ok());
    assert_eq!(camera.mode, ludifex_bevy::CameraMode::Fly);
    assert!(toggle_lock(LockKind::Flight, &mut camera, &characters, &mut console).is_ok());
    assert_eq!(camera.mode, ludifex_bevy::CameraMode::Roam);

    // God: everything toggles regardless of selection/ability.
    camera.control = ControlMode::God;
    console.selected_characters = vec![1];
    assert!(toggle_lock(LockKind::Character, &mut camera, &characters, &mut console).is_ok());
    assert!(camera.character_lock);
    assert_eq!(console.selected_characters, vec![0]);
    console.selected_characters = vec![1];
    assert!(toggle_lock(LockKind::Flight, &mut camera, &characters, &mut console).is_ok());
    assert_eq!(camera.mode, ludifex_bevy::CameraMode::Fly);
}

#[test]
fn console_mode_god_and_lock_commands_follow_rules() {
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
    assert!(run!("camera character_lock off").contains("character_lock"));
    assert!(!camera.character_lock);
    assert!(run!("select character 2 1").contains("selected characters"));
    assert_eq!(console.selected_characters, vec![2, 1]);
    assert!(run!("camera character_lock on").contains("character_lock"));
    assert_eq!(console.selected_characters, vec![0]);
    let reply = run!("mode rts");
    assert!(reply.contains("mode = rts"), "{reply}");
    assert!(!camera.character_lock);
    let reply = run!("camera character_lock on");
    assert!(reply.contains("rts does not allow"), "{reply}");
    assert!(run!("select character 1").contains("selected characters"));
    let reply = run!("camera flight fly");
    assert!(reply.contains("cannot fly"), "{reply}");
    assert_eq!(camera.mode, ludifex_bevy::CameraMode::Roam);
    assert!(run!("select character 0").contains("selected characters"));
    assert!(run!("camera flight fly").contains("camera mode = fly"));
    assert_eq!(camera.mode, ludifex_bevy::CameraMode::Fly);
    let reply = run!("mode shoot");
    assert!(reply.contains("mode = shoot"), "{reply}");
    assert!((camera.view_distance - 0.0).abs() < 1e-4);
    assert!(camera.character_lock && camera.viewport_lock);
    run!("mode default shoot");
    let reply = run!("mode disable shoot");
    assert!(reply.contains("default mode"), "{reply}");
    run!("mode disable moba");
    let reply = run!("mode moba");
    assert!(reply.contains("disabled"), "{reply}");
    run!("mode enable moba");
    let reply = run!("mode moba");
    assert!(reply.contains("mode = moba"), "{reply}");
    assert_eq!(camera.control, ControlMode::Rts);
    let reply = run!("mode aux melee");
    assert!(reply.contains("no auxiliary mode"), "{reply}");
    run!("mode rpg");
    let reply = run!("mode aux shoot");
    assert!(reply.contains("loaded"), "{reply}");
    assert!(modes.has_aux(ludifex_bevy::AuxMode::Shoot));
    let reply = run!("mode aux shoot");
    assert!(reply.contains("unloaded"), "{reply}");
    run!("mode rpg");
    let reply = run!("mode assets");
    assert!(reply.contains("only available in god mode"), "{reply}");
    run!("mode god");
    let reply = run!("mode assets");
    assert!(reply.contains("mode = assets"), "{reply}");
    assert!(camera.view_lock && camera.viewport_lock && !camera.character_lock);
}

#[test]
fn wheel_zoom_respects_view_lock_and_clamps_distance() {
    let mut camera = LudifexCamera::default();
    let initial = camera.view_distance;
    camera.view_lock = true;
    assert!(!apply_zoom(&mut camera, 1.0));
    assert_eq!(camera.view_distance, initial);
    camera.view_lock = false;
    assert!(apply_zoom(&mut camera, 1.0));
    assert!(camera.view_distance < initial);
    assert!(apply_zoom(&mut camera, 100.0));
    assert_eq!(camera.view_distance, ludifex_bevy::MIN_VIEW_DISTANCE);
    assert!(apply_zoom(&mut camera, -100.0));
    assert_eq!(camera.view_distance, ludifex_bevy::MAX_VIEW_DISTANCE);
}
