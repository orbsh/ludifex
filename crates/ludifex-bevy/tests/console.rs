use ludifex_bevy::{
    ConsoleContext, HelpTab, LudifexCamera, LudifexConsole, LudifexRenderSettings, SculptTool,
    Selection, execute_console_line,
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
    let mut ctx = ConsoleContext {
        world,
        camera,
        tool,
        render,
        console,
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
        "camera mode fly",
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
    assert_eq!(camera.mode, ludifex_bevy::CameraMode::Fly);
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
