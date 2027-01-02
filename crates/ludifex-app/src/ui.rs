//! Help overlay (`?`), config tabs, `:` command console and cursor/input
//! routing for the ludifex window app.
//!
//! Bevy UI in 0.20 has no CSS `backdrop-filter`; the overlay uses translucent
//! `BackgroundColor` panels and a dark scrim. True per-panel background blur
//! needs a custom post-process or a UiMaterial sampling the view texture.

use crate::build::{BuildMode, BuildState};
use bevy::ecs::system::SystemParam;
use bevy::input::ButtonState;
use bevy::input::InputSystems;
use bevy::input::keyboard::KeyboardInput;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button};
use bevy::window::{CursorGrabMode, CursorOptions};
use ludifex_bevy::{
    CameraRig, ConsoleContext, HelpTab, LudifexCamera, LudifexCharacters, LudifexConsole,
    LudifexInputCapture, LudifexModes, LudifexPointerMode, LudifexRenderSettings, LudifexWorld,
    MainMode, SculptTool, execute_console_line,
};

#[derive(Component)]
struct HelpRoot;

#[derive(Component)]
struct ConsoleRoot;

#[derive(Component)]
struct ConsoleInputText;

#[derive(Component)]
struct ConsoleOutputText;

pub struct LudifexUiPlugin;

impl Plugin for LudifexUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_console_ui)
            .add_systems(
                PreUpdate,
                (handle_ui_keys.after(InputSystems), sync_input_capture).chain(),
            )
            .add_systems(
                Update,
                (
                    sync_cursor,
                    sync_render_settings,
                    sync_help_overlay,
                    sync_console_ui,
                )
                    .chain(),
            );
    }
}

fn sync_input_capture(
    console: Res<LudifexConsole>,
    build: Res<BuildState>,
    teleport: Res<crate::TeleportState>,
    mut capture: ResMut<LudifexInputCapture>,
) {
    let value =
        console.help_open || console.open || build.mode != BuildMode::Idle || teleport.active();
    if capture.0 != value {
        capture.0 = value;
    }
}

fn sync_cursor(
    console: Res<LudifexConsole>,
    camera_cfg: Res<ludifex_bevy::LudifexCamera>,
    build: Res<BuildState>,
    mut cursor: Single<&mut CursorOptions>,
) {
    let free_pointer = build.mode != BuildMode::Idle
        || matches!(camera_cfg.rig, CameraRig::TopDown | CameraRig::Free);
    if console.help_open || console.open {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    } else if free_pointer {
        // Top-down, editor and build modes draw their own custom pointer, so
        // the system cursor stays hidden while the pointer can still move.
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = false;
    } else {
        // First-person / third-person direct control capture the pointer.
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    }
}

fn sync_render_settings(
    settings: Res<LudifexRenderSettings>,
    mut lights: Query<&mut DirectionalLight>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut cameras: Query<&mut DistanceFog>,
) {
    if !settings.is_changed() {
        return;
    }
    for mut light in &mut lights {
        light.illuminance = settings.sun_illuminance;
    }
    ambient.brightness = settings.ambient_brightness;
    for mut fog in &mut cameras {
        if let FogFalloff::Linear { start, end } = &mut fog.falloff {
            *start = settings.fog_start;
            *end = settings.fog_end;
        }
    }
}

#[derive(SystemParam)]
struct UserDataRegistries<'w> {
    buildings: ResMut<'w, crate::BuildingRegistry>,
    markers: ResMut<'w, crate::MarkerRegistry>,
}

#[allow(clippy::too_many_arguments)]
fn handle_ui_keys(
    mut keyboard: MessageReader<KeyboardInput>,
    mut console: ResMut<LudifexConsole>,
    mut camera: ResMut<LudifexCamera>,
    mut tool: ResMut<SculptTool>,
    mut render: ResMut<LudifexRenderSettings>,
    characters: Res<LudifexCharacters>,
    mut world: ResMut<LudifexWorld>,
    mut pointer: ResMut<LudifexPointerMode>,
    mut modes: ResMut<LudifexModes>,
    mut season: ResMut<crate::canopy::CanopySeason>,
    mut weather: ResMut<crate::canopy::Weather>,
    mut trees: ResMut<crate::tree_lifecycle::TreeRequests>,
    anchor: Res<crate::ProtagonistAnchor>,
    mut subspace: ResMut<crate::SubspaceState>,
    mut fog: ResMut<crate::FogState>,
    mut user_data: UserDataRegistries,
) {
    for event in keyboard.read() {
        if event.state != ButtonState::Pressed {
            continue;
        }
        let text = event.text.as_deref();
        if console.open {
            match event.key_code {
                KeyCode::Escape => {
                    console.open = false;
                    console.input.clear();
                }
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    let line = std::mem::take(&mut console.input);
                    if handle_set_season(&line, &mut season, &mut console) {
                        continue;
                    }
                    if handle_weather(&line, &mut weather, &mut console) {
                        continue;
                    }
                    if handle_tree_command(&line, &mut trees, anchor.0, &mut console) {
                        continue;
                    }
                    if crate::handle_subspace_command(&line, &mut subspace, &mut console) {
                        continue;
                    }
                    if crate::handle_fog_command(&line, &mut fog, &mut console) {
                        continue;
                    }
                    if crate::handle_building_command(&line, &mut user_data.buildings, &mut console)
                    {
                        continue;
                    }
                    if crate::handle_marker_command(
                        &line,
                        &mut user_data.markers,
                        &mut user_data.buildings,
                        &mut console,
                    ) {
                        continue;
                    }
                    let mut ctx = ConsoleContext {
                        world: &mut world.0,
                        camera: &mut camera,
                        tool: &mut tool,
                        render: &mut render,
                        characters: &characters,
                        console: &mut console,
                        pointer: &mut pointer,
                        modes: &mut modes,
                    };
                    execute_console_line(&mut ctx, &line);
                }
                KeyCode::Backspace => {
                    console.input.pop();
                }
                _ => {
                    if let Some(text) = text {
                        for character in text.chars() {
                            if !character.is_control() {
                                console.input.push(character);
                            }
                        }
                    }
                }
            }
            continue;
        }
        if console.help_open {
            match event.key_code {
                KeyCode::Escape => console.help_open = false,
                KeyCode::ArrowLeft => {
                    console.tab = console.tab.previous();
                    console.revision = console.revision.wrapping_add(1);
                }
                KeyCode::ArrowRight | KeyCode::Tab => {
                    console.tab = console.tab.next();
                    console.revision = console.revision.wrapping_add(1);
                }
                _ => {
                    if text == Some("?") {
                        console.help_open = false;
                    }
                }
            }
            continue;
        }
        if text == Some("?") {
            console.help_open = true;
            console.tab = HelpTab::Keys;
            console.revision = console.revision.wrapping_add(1);
        } else if text == Some(":") {
            console.open = true;
            console.input.clear();
            console.help_open = false;
            console.revision = console.revision.wrapping_add(1);
        } else if event.key_code == KeyCode::Escape {
            if !modes.aux.is_empty() {
                modes.clear_aux();
                console.log("auxiliary mode cleared");
                console.revision = console.revision.wrapping_add(1);
            }
        } else if event.key_code == KeyCode::Tab {
            // Fast switch between the two play modes (Embodied <-> Observer).
            let target = if modes.main == MainMode::Embodied {
                MainMode::Observer
            } else {
                MainMode::Embodied
            };
            if modes.is_enabled(target) && modes.set_main(target).is_ok() {
                console.log(format!("mode = {}", target.id()));
                console.revision = console.revision.wrapping_add(1);
            }
        } else if event.key_code == KeyCode::KeyV && modes.main == MainMode::Observer {
            let locked = modes.toggle_observer_lock();
            console.log(format!(
                "moba viewport lock = {}",
                if locked { "on" } else { "off" }
            ));
            console.revision = console.revision.wrapping_add(1);
        }
    }
}

fn spawn_console_ui(mut commands: Commands) {
    commands
        .spawn((
            ConsoleRoot,
            Node {
                position_type: PositionType::Absolute,
                left: px(20),
                right: px(20),
                bottom: px(20),
                padding: UiRect::axes(px(12), px(10)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(8)),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.07, 0.11, 0.86)),
            BorderColor::all(Color::srgba(0.35, 0.50, 0.68, 0.55)),
            GlobalZIndex(50),
            Visibility::Hidden,
        ))
        .with_children(|parent| {
            parent.spawn((
                ConsoleOutputText,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::srgb(0.78, 0.86, 0.94)),
            ));
            parent.spawn((
                ConsoleInputText,
                Text::new("> _"),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.93, 0.72)),
            ));
        });
}

fn sync_console_ui(
    console: Res<LudifexConsole>,
    mut root: Query<&mut Visibility, With<ConsoleRoot>>,
    mut input_text: Query<&mut Text, (With<ConsoleInputText>, Without<ConsoleOutputText>)>,
    mut output_text: Query<&mut Text, (With<ConsoleOutputText>, Without<ConsoleInputText>)>,
) {
    if !console.is_changed() {
        return;
    }
    let want_visibility = if console.open {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut root {
        if *visibility != want_visibility {
            *visibility = want_visibility;
        }
    }
    if !console.open {
        return;
    }
    if let Ok(mut input) = input_text.single_mut() {
        let want = format!("> {}_", console.input);
        if **input != want {
            **input = want;
        }
    }
    if let Ok(mut output) = output_text.single_mut() {
        let want = console.tail(7).join("\n");
        if **output != want {
            **output = want;
        }
    }
}

const KEY_UNIT: f32 = 40.0;
const KEY_HEIGHT: f32 = 38.0;
const KEY_GAP: f32 = 4.0;

const MOVE: Color = Color::srgb(0.20, 0.37, 0.66);
const SCULPT: Color = Color::srgb(0.20, 0.48, 0.28);
const BUILD: Color = Color::srgb(0.52, 0.42, 0.16);
const COMMAND: Color = Color::srgb(0.13, 0.48, 0.52);
const UI: Color = Color::srgb(0.56, 0.28, 0.42);
const NEUTRAL: Color = Color::srgb(0.16, 0.19, 0.23);

#[derive(Clone, Copy)]
struct KeyDef {
    label: &'static str,
    units: f32,
    color: Color,
    hint: &'static str,
}

const fn key(label: &'static str, color: Color, hint: &'static str) -> KeyDef {
    KeyDef {
        label,
        units: 1.0,
        color,
        hint,
    }
}

const fn wide(label: &'static str, units: f32, color: Color, hint: &'static str) -> KeyDef {
    KeyDef {
        label,
        units,
        color,
        hint,
    }
}

fn keyboard_rows() -> Vec<Vec<KeyDef>> {
    vec![
        vec![
            key("Esc", UI, "close / exit aux"),
            key("1", SCULPT, "raise"),
            key("2", SCULPT, "lower"),
            key("3", SCULPT, "smooth"),
            key("4", SCULPT, "flatten"),
            key("5", NEUTRAL, ""),
            key("6", NEUTRAL, ""),
            key("7", NEUTRAL, ""),
            key("8", NEUTRAL, ""),
            key("9", NEUTRAL, ""),
            key("0", NEUTRAL, ""),
            key("-", NEUTRAL, ""),
            key("=", NEUTRAL, ""),
            wide("Backspace", 2.0, NEUTRAL, ""),
        ],
        vec![
            wide("Tab", 1.5, UI, "next tab"),
            key("Q", NEUTRAL, ""),
            key("W", MOVE, "forward"),
            key("E", NEUTRAL, ""),
            key("R", NEUTRAL, ""),
            key("T", NEUTRAL, ""),
            key("Y", NEUTRAL, ""),
            key("U", NEUTRAL, ""),
            key("I", NEUTRAL, ""),
            key("O", NEUTRAL, ""),
            key("P", NEUTRAL, ""),
            key("[", NEUTRAL, ""),
            key("]", NEUTRAL, ""),
            wide("\\", 1.5, NEUTRAL, ""),
        ],
        vec![
            wide("Caps", 1.75, NEUTRAL, ""),
            key("A", MOVE, "left"),
            key("S", MOVE, "back"),
            key("D", MOVE, "right"),
            key("F", NEUTRAL, ""),
            key("G", NEUTRAL, ""),
            key("H", NEUTRAL, ""),
            key("J", NEUTRAL, ""),
            key("K", NEUTRAL, ""),
            key("L", NEUTRAL, ""),
            key(";", COMMAND, "command"),
            key("'", NEUTRAL, ""),
            wide("Enter", 2.25, COMMAND, "run"),
        ],
        vec![
            wide("Shift", 2.25, NEUTRAL, ""),
            key("Z", NEUTRAL, ""),
            key("X", NEUTRAL, ""),
            key("C", NEUTRAL, ""),
            key("V", NEUTRAL, ""),
            key("B", UI, "build"),
            key("N", NEUTRAL, ""),
            key("M", NEUTRAL, ""),
            key(",", NEUTRAL, ""),
            key(".", NEUTRAL, ""),
            key("/", UI, "help"),
            wide("Shift", 2.75, NEUTRAL, ""),
        ],
        vec![
            wide("Ctrl", 1.25, NEUTRAL, ""),
            wide("Alt", 1.25, NEUTRAL, ""),
            wide("Space", 6.25, NEUTRAL, ""),
            wide("Alt", 1.25, NEUTRAL, ""),
            wide("Ctrl", 1.25, NEUTRAL, ""),
        ],
    ]
}

fn spawn_help_overlay(
    commands: &mut Commands,
    console: &LudifexConsole,
    camera: &LudifexCamera,
    tool: &SculptTool,
    render: &LudifexRenderSettings,
) {
    let selected = match console.selected {
        Some(selection) => selection.label(),
        None if !console.selected_characters.is_empty() => {
            format!("characters {:?}", console.selected_characters)
        }
        None => "none".to_string(),
    };
    commands
        .spawn((
            HelpRoot,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                top: px(0),
                bottom: px(0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.01, 0.02, 0.04, 0.42)),
            GlobalZIndex(100),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: px(880),
                    max_height: percent(94),
                    padding: UiRect::axes(px(16), px(12)),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(10)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(10),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.07, 0.10, 0.14, 0.78)),
                BorderColor::all(Color::srgba(0.45, 0.58, 0.74, 0.45)),
            ))
            .with_children(|panel| {
                // Header and tabs.
                panel
                    .spawn(Node {
                        width: percent(100),
                        align_items: AlignItems::Center,
                        column_gap: px(8),
                        ..default()
                    })
                    .with_children(|header| {
                        header.spawn((
                            Text::new("ludifex help"),
                            TextFont {
                                font_size: FontSize::Px(15.0),
                                ..default()
                            },
                            TextColor(Color::srgb(0.92, 0.96, 1.0)),
                        ));
                        for tab in HelpTab::ALL {
                            let active = tab == console.tab;
                            spawn_tab_button(header, tab, active);
                        }
                        header.spawn((
                            Node {
                                flex_grow: 1.0,
                                ..default()
                            },
                            Text::new(""),
                        ));
                        header.spawn((
                            Text::new(format!("selected: {selected}")),
                            TextFont {
                                font_size: FontSize::Px(11.0),
                                ..default()
                            },
                            TextColor(Color::srgb(0.68, 0.76, 0.86)),
                        ));
                    });
                // Active tab body.
                match console.tab {
                    HelpTab::Keys => spawn_keys_tab(panel),
                    HelpTab::Camera => spawn_camera_tab(panel, camera),
                    HelpTab::Render => spawn_render_tab(panel, render),
                    HelpTab::Sculpt => spawn_sculpt_tab(panel, tool),
                    HelpTab::Extensions => spawn_extensions_tab(panel),
                }
                panel.spawn((
                    Text::new("Esc / ? close · ← → or Tab switch tabs · : command console"),
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.58, 0.67, 0.78)),
                ));
            });
        });
}

fn tab_button_bg(active: bool) -> BackgroundColor {
    if active {
        BackgroundColor(Color::srgba(0.24, 0.44, 0.64, 0.95))
    } else {
        BackgroundColor(Color::srgba(0.14, 0.18, 0.24, 0.85))
    }
}

fn spawn_tab_button(parent: &mut ChildSpawnerCommands, tab: HelpTab, active: bool) {
    parent
        .spawn((
            Button,
            Hovered::default(),
            Node {
                padding: UiRect::axes(px(10), px(5)),
                border_radius: BorderRadius::all(px(5)),
                border: UiRect::all(px(1)),
                ..default()
            },
            BorderColor::all(Color::srgba(0.40, 0.52, 0.68, 0.5)),
            tab_button_bg(active),
            children![(
                Text::new(tab.label()),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::srgb(0.92, 0.95, 0.99)),
            )],
        ))
        .observe(
            move |_activate: On<Activate>, mut console: ResMut<LudifexConsole>| {
                console.tab = tab;
                console.revision = console.revision.wrapping_add(1);
            },
        );
}

#[allow(clippy::too_many_arguments)]
fn run_command(
    world: &mut LudifexWorld,
    camera: &mut LudifexCamera,
    tool: &mut SculptTool,
    render: &mut LudifexRenderSettings,
    characters: &LudifexCharacters,
    console: &mut LudifexConsole,
    pointer: &mut LudifexPointerMode,
    modes: &mut LudifexModes,
    season: &mut crate::canopy::CanopySeason,
    weather: &mut crate::canopy::Weather,
    trees: &mut crate::tree_lifecycle::TreeRequests,
    anchor: Vec3,
    line: &str,
) {
    if handle_set_season(line, season, console) {
        return;
    }
    if handle_weather(line, weather, console) {
        return;
    }
    if handle_tree_command(line, trees, anchor, console) {
        return;
    }
    let mut ctx = ConsoleContext {
        world: &mut world.0,
        camera,
        tool,
        render,
        characters,
        console,
        pointer,
        modes,
    };
    execute_console_line(&mut ctx, line);
}

fn handle_tree_command(
    line: &str,
    requests: &mut crate::tree_lifecycle::TreeRequests,
    anchor: Vec3,
    console: &mut LudifexConsole,
) -> bool {
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.first() != Some(&"tree") {
        return false;
    }
    let origin = [anchor.x, anchor.z];
    let reply = match parts.get(1).copied() {
        Some("chop") => {
            let range = parts
                .get(2)
                .and_then(|value| value.parse::<f32>().ok())
                .unwrap_or(4.0)
                .clamp(0.5, 30.0);
            requests.chop(origin, [0.0, 0.0], range);
            format!("chop queued: nearest tree within {range:.1} m")
        }
        Some("shockwave") => {
            let radius = parts
                .get(2)
                .and_then(|value| value.parse::<f32>().ok())
                .unwrap_or(8.0)
                .clamp(0.5, 60.0);
            requests.shockwave(origin, radius);
            format!("shockwave queued: radius {radius:.1} m")
        }
        _ => "usage: tree chop [range] | tree shockwave [radius]".to_string(),
    };
    console.output.push(format!("> {}", line.trim()));
    console.output.push(reply);
    if console.output.len() > 120 {
        let drop = console.output.len() - 120;
        console.output.drain(0..drop);
    }
    console.revision = console.revision.wrapping_add(1);
    true
}

fn handle_set_season(
    line: &str,
    season: &mut crate::canopy::CanopySeason,
    console: &mut LudifexConsole,
) -> bool {
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.first() != Some(&"set") || parts.get(1) != Some(&"season") {
        return false;
    }
    let choice = parts.get(2).and_then(|value| value.parse::<u8>().ok());
    let mapped = match choice {
        Some(1) => Some((crate::canopy::CanopySeason::Spring, "spring")),
        Some(2) => Some((crate::canopy::CanopySeason::Summer, "summer")),
        Some(3) => Some((crate::canopy::CanopySeason::Autumn, "autumn")),
        Some(4) => Some((crate::canopy::CanopySeason::Winter, "winter")),
        _ => None,
    };
    let reply = if let Some((value, name)) = mapped {
        *season = value;
        format!("season = {} ({name})", choice.unwrap_or_default())
    } else {
        "usage: set season 1|2|3|4 (1 spring, 2 summer, 3 autumn, 4 winter)".to_string()
    };
    console.output.push(format!("> {}", line.trim()));
    console.output.push(reply);
    if console.output.len() > 120 {
        let drop = console.output.len() - 120;
        console.output.drain(0..drop);
    }
    console.revision = console.revision.wrapping_add(1);
    true
}

fn handle_weather(
    line: &str,
    weather: &mut crate::canopy::Weather,
    console: &mut LudifexConsole,
) -> bool {
    let parts: Vec<&str> = line.split_whitespace().collect();
    let token = if parts.first() == Some(&"weather") {
        parts.get(1).copied()
    } else if parts.first() == Some(&"set") && parts.get(1) == Some(&"weather") {
        parts.get(2).copied()
    } else {
        return false;
    };
    let reply = if let Some(value) = token.and_then(crate::canopy::Weather::parse) {
        *weather = value;
        format!("weather = {} ({})", value.name(), value.name())
    } else {
        "usage: weather clear|rain|snow (or set weather clear|rain|snow)".to_string()
    };
    console.output.push(format!("> {}", line.trim()));
    console.output.push(reply);
    if console.output.len() > 120 {
        let drop = console.output.len() - 120;
        console.output.drain(0..drop);
    }
    console.revision = console.revision.wrapping_add(1);
    true
}

fn spawn_command_button(
    parent: &mut ChildSpawnerCommands,
    label: &'static str,
    command: &'static str,
) {
    parent
        .spawn((
            Button,
            Hovered::default(),
            Node {
                padding: UiRect::axes(px(10), px(6)),
                border_radius: BorderRadius::all(px(5)),
                border: UiRect::all(px(1)),
                ..default()
            },
            BorderColor::all(Color::srgba(0.40, 0.52, 0.68, 0.55)),
            BackgroundColor(Color::srgba(0.15, 0.21, 0.29, 0.92)),
            children![(
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(12.5),
                    ..default()
                },
                TextColor(Color::srgb(0.92, 0.95, 0.99)),
            )],
        ))
        .observe(
            move |_activate: On<Activate>,
                  mut world: ResMut<LudifexWorld>,
                  mut camera: ResMut<LudifexCamera>,
                  mut tool: ResMut<SculptTool>,
                  mut render: ResMut<LudifexRenderSettings>,
                  characters: Res<LudifexCharacters>,
                  mut console: ResMut<LudifexConsole>,
                  mut pointer: ResMut<LudifexPointerMode>,
                  mut modes: ResMut<LudifexModes>,
                  mut season: ResMut<crate::canopy::CanopySeason>,
                  mut weather: ResMut<crate::canopy::Weather>,
                  mut trees: ResMut<crate::tree_lifecycle::TreeRequests>,
                  anchor: Res<crate::ProtagonistAnchor>| {
                run_command(
                    &mut world,
                    &mut camera,
                    &mut tool,
                    &mut render,
                    &characters,
                    &mut console,
                    &mut pointer,
                    &mut modes,
                    &mut season,
                    &mut weather,
                    &mut trees,
                    anchor.0,
                    command,
                );
            },
        );
}

fn spawn_keys_tab(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(6),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|body| {
            body.spawn(Node {
                column_gap: px(10),
                margin: UiRect::bottom(px(2)),
                ..default()
            })
            .with_children(|mice| {
                spawn_mouse_cap(mice, "LMB", "click", BUILD);
                spawn_mouse_cap(mice, "RMB", "cancel", BUILD);
                spawn_mouse_cap(mice, "WASD", "walk", MOVE);
            });
            for row in keyboard_rows() {
                body.spawn(Node {
                    column_gap: px(KEY_GAP),
                    ..default()
                })
                .with_children(|row_node| {
                    for key in row {
                        let width = key.units * KEY_UNIT + (key.units - 1.0) * KEY_GAP;
                        let srgba = key.color.to_srgba();
                        let background = if key.hint.is_empty() {
                            Color::srgba(srgba.red, srgba.green, srgba.blue, 0.55)
                        } else {
                            Color::srgba(srgba.red, srgba.green, srgba.blue, 0.95)
                        };
                        let text_color = if key.hint.is_empty() {
                            Color::srgb(0.62, 0.68, 0.75)
                        } else {
                            Color::srgb(0.96, 0.98, 1.0)
                        };
                        let label = if key.hint.is_empty() {
                            key.label.to_string()
                        } else {
                            format!("{}\n{}", key.label, key.hint)
                        };
                        row_node
                            .spawn((
                                Node {
                                    width: px(width),
                                    height: px(KEY_HEIGHT),
                                    align_items: AlignItems::Center,
                                    justify_content: JustifyContent::Center,
                                    border_radius: BorderRadius::all(px(5)),
                                    border: UiRect::all(px(1)),
                                    ..default()
                                },
                                BackgroundColor(background),
                                BorderColor::all(Color::srgba(0.55, 0.65, 0.78, 0.25)),
                                children![(
                                    Text::new(label),
                                    TextFont {
                                        font_size: FontSize::Px(if key.hint.is_empty() { 11.0 } else { 9.5 }),
                                        ..default()
                                    },
                                    TextColor(text_color),
                                )],
                            ));
                    }
                });
            }
            body.spawn((
                Text::new("Two play modes: Embodied (代入; camera behind-above the head; a ranged weapon enters the Aim (瞄准) state and pulls it forward to first person) and Observer (旁观; 45° top-down; V toggles the viewport lock: locked follows the hero, unlocked is the Command (指挥) state with free pan and multi-select). Tab switches Embodied <-> Observer\nWheel is the leg action (NOT camera zoom); Observer camera: Alt+wheel = zoom (also in Build mode), Alt+mouse = orbit rotate\nWASD walk (double-tap W dash, hold = run; double-tap A/D side-step) · Space jump (running jump = long jump, one air jump) · Shift crouch (double-tap = crawl; crouch while running = slide) · hold W into a wall to climb · 1-4 sculpt\nObserver locked: LMB click target / ground to walk there · Observer unlocked (Command): click character / drag box (Shift adds), click ground to walk there · T (Observer): teleport skill (ground cursor appears; LMB teleports there, T/Esc/right-click cancels) · B (Observer): Build (建造) sub-mode · ? help · : command · Esc exits the auxiliary mode (modes switch only with Tab)"),
                TextFont {
                    font_size: FontSize::Px(11.5),
                    ..default()
                },
                TextColor(Color::srgb(0.72, 0.80, 0.90)),
            ));
        });
}

fn spawn_mouse_cap(
    parent: &mut ChildSpawnerCommands,
    key: &'static str,
    action: &'static str,
    color: Color,
) {
    let srgba = color.to_srgba();
    parent.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            padding: UiRect::axes(px(10), px(4)),
            border_radius: BorderRadius::all(px(6)),
            border: UiRect::all(px(1)),
            row_gap: px(1),
            ..default()
        },
        BackgroundColor(Color::srgba(srgba.red, srgba.green, srgba.blue, 0.85)),
        BorderColor::all(Color::srgba(0.7, 0.8, 0.9, 0.3)),
        children![
            (
                Text::new(key),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::srgb(0.96, 0.98, 1.0)),
            ),
            (
                Text::new(action),
                TextFont {
                    font_size: FontSize::Px(9.5),
                    ..default()
                },
                TextColor(Color::srgb(0.88, 0.93, 0.98)),
            )
        ],
    ));
}

fn spawn_config_row(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    value: String,
    commands: &[(&'static str, &'static str)],
) {
    parent
        .spawn(Node {
            width: percent(100),
            align_items: AlignItems::Center,
            column_gap: px(8),
            padding: UiRect::axes(px(8), px(6)),
            border_radius: BorderRadius::all(px(5)),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Node {
                    width: px(170),
                    ..default()
                },
                Text::new(label.to_string()),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(Color::srgb(0.86, 0.92, 0.99)),
            ));
            row.spawn((
                Node {
                    width: px(210),
                    ..default()
                },
                Text::new(value),
                TextFont {
                    font_size: FontSize::Px(12.5),
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.86, 0.55)),
            ));
            for (label, command) in commands {
                spawn_command_button(row, label, command);
            }
        });
}

fn spawn_tab_heading(parent: &mut ChildSpawnerCommands, text: &str, hint: &str) {
    parent.spawn((
        Text::new(format!("{text} — {hint}")),
        TextFont {
            font_size: FontSize::Px(12.0),
            ..default()
        },
        TextColor(Color::srgb(0.64, 0.74, 0.86)),
    ));
}

fn spawn_camera_tab(parent: &mut ChildSpawnerCommands, camera: &LudifexCamera) {
    spawn_tab_heading(
        parent,
        "Camera",
        "Cameras are per mode: Embodied behind-above head (ranged weapon Aim pulls forward), Observer top-down with adjustable distance and pitch (45–85°); V toggles the Observer viewport lock (unlocked = Command).",
    );
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
            width: percent(100),
            ..default()
        })
        .with_children(|body| {
            spawn_config_row(
                body,
                "control scheme",
                format!("{:?} / {:?}", camera.control, camera.rig),
                &[
                    ("Embodied", "mode embodied"),
                    ("Observer lock", "mode observer"),
                    ("Command", "mode command"),
                ],
            );
            spawn_config_row(
                body,
                "invert Y axis",
                format!("{}", camera.invert_y),
                &[("On", "camera invert_y on"), ("Off", "camera invert_y off")],
            );
            spawn_config_row(
                body,
                "view distance (Embodied)",
                format!("{:.1}", camera.view_distance),
                &[
                    ("Near", "camera distance 3"),
                    ("Default", "camera distance 4.5"),
                    ("Far", "camera distance 8"),
                ],
            );
            spawn_config_row(
                body,
                "top-down distance",
                format!("{:.1}", camera.topdown_distance),
                &[
                    ("Near", "camera orbit 16"),
                    ("Default", "camera orbit 34"),
                    ("Far", "camera orbit 48"),
                ],
            );
            spawn_config_row(
                body,
                "top-down pitch",
                format!("{:.0}°", camera.topdown_pitch.to_degrees()),
                &[
                    ("45°", "camera pitch 45"),
                    ("60°", "camera pitch 60"),
                    ("75°", "camera pitch 75"),
                ],
            );
            spawn_config_row(
                body,
                "flight / ground",
                format!("{:?}", camera.mode),
                &[
                    ("Ground", "camera flight ground"),
                    ("Fly", "camera flight fly"),
                ],
            );
            spawn_config_row(body, "eye height", format!("{:.2}", camera.eye_height), &[]);
        });
}

fn spawn_render_tab(parent: &mut ChildSpawnerCommands, render: &LudifexRenderSettings) {
    spawn_tab_heading(
        parent,
        "Render",
        "commands also work from `:` (sun / ambient / fog)",
    );
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
            width: percent(100),
            ..default()
        })
        .with_children(|body| {
            spawn_config_row(
                body,
                "sun illuminance",
                format!("{:.0}", render.sun_illuminance),
                &[("-500", "sun 2100"), ("+500", "sun 3100")],
            );
            spawn_config_row(
                body,
                "ambient brightness",
                format!("{:.0}", render.ambient_brightness),
                &[("-200", "ambient 2000"), ("+200", "ambient 2400")],
            );
            spawn_config_row(
                body,
                "fog range",
                format!("{:.0}..{:.0}", render.fog_start, render.fog_end),
                &[("closer", "fog 48 130"), ("farther", "fog 80 200")],
            );
        });
}

fn spawn_sculpt_tab(parent: &mut ChildSpawnerCommands, tool: &SculptTool) {
    spawn_tab_heading(
        parent,
        "Sculpt",
        "terrain-only tool set; voxel chunks keep dig/place and do not take brushes",
    );
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
            width: percent(100),
            ..default()
        })
        .with_children(|body| {
            spawn_config_row(
                body,
                "brush mode",
                format!("{:?}", tool.mode),
                &[
                    ("Raise", "tool mode raise"),
                    ("Lower", "tool mode lower"),
                    ("Smooth", "tool mode smooth"),
                    ("Flatten", "tool mode flatten"),
                ],
            );
            spawn_config_row(
                body,
                "radius",
                format!("{:.1}", tool.radius),
                &[("-1", "tool radius 2"), ("+1", "tool radius 4")],
            );
            spawn_config_row(
                body,
                "strength",
                format!("{:.2}", tool.strength),
                &[
                    ("-0.1", "tool strength 0.25"),
                    ("+0.1", "tool strength 0.45"),
                ],
            );
            spawn_tab_heading(
                body,
                "Modes",
                "1 Raise · 2 Lower · 3 Smooth · 4 Flatten · LMB apply · RMB lower",
            );
        });
}

fn spawn_extensions_tab(parent: &mut ChildSpawnerCommands) {
    spawn_tab_heading(
        parent,
        "Extensions",
        "three kinds stay separate: content packs, logic extensions, kernel extensions",
    );
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(8),
            width: percent(100),
            ..default()
        })
        .with_children(|body| {
            for line in [
                "wasm — built-in sandboxed logic host (wasmtime; snapshot in, one command-envelope batch out per tick; fuel budget).",
                "induction-style child — resident stdio child process (JSON-line initialize/hello + call/result; snapshot and command envelopes); same contract as skiff, guest keeps its own state.",
                "kernel extensions — compiled-in geometry ops / physics primitives / render backends with declared capabilities.",
                "content packs — schema-bound data (reaction tables, skills, levels); same identity/version/recall contract.",
            ] {
                body.spawn((
                    Text::new(line),
                    TextFont {
                        font_size: FontSize::Px(12.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.82, 0.89, 0.96)),
                ));
            }
            spawn_tab_heading(
                body,
                "Command",
                "`ext` prints this list in the console; `help` lists every command",
            );
        });
}

fn sync_help_overlay(
    mut commands: Commands,
    console: Res<LudifexConsole>,
    camera: Res<LudifexCamera>,
    tool: Res<SculptTool>,
    render: Res<LudifexRenderSettings>,
    existing: Query<Entity, With<HelpRoot>>,
    mut last: Local<Option<(bool, HelpTab, u64)>>,
) {
    let key = (console.help_open, console.tab, console.revision);
    if *last == Some(key) {
        return;
    }
    *last = Some(key);
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    if !console.help_open {
        return;
    }
    spawn_help_overlay(&mut commands, &console, &camera, &tool, &render);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn console_ui_systems_have_no_query_conflicts() {
        let mut app = App::new();
        app.init_resource::<LudifexConsole>();
        app.add_systems(Startup, spawn_console_ui);
        app.add_systems(Update, sync_console_ui);
        app.update();
        app.update();
    }
}
