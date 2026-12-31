//! Bottom-centre virtual keyboard HUD: lists only the keys valid in the
//! current mode/context, with keycap labels and short descriptions.

use bevy::prelude::*;
use ludifex_bevy::{LudifexConsole, LudifexModes, MainMode};

use crate::build::{BuildMode, BuildState, format_length};

#[derive(Component)]
struct KeyHintRoot;

#[derive(Component)]
struct KeyHintHeader;

#[derive(Component)]
struct KeyHintRow;

#[derive(Component)]
struct KeyHintChild;

pub struct LudifexKeyHintPlugin;

impl Plugin for LudifexKeyHintPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_key_hints)
            .add_systems(Update, sync_key_hints);
    }
}

fn spawn_key_hints(mut commands: Commands) {
    commands.spawn((
        KeyHintRoot,
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            right: px(0),
            bottom: px(14),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(5),
            ..default()
        },
        GlobalZIndex(72),
        children![
            (
                KeyHintHeader,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(Color::srgb(0.68, 0.82, 0.96)),
            ),
            (
                KeyHintRow,
                Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    column_gap: px(14),
                    row_gap: px(5),
                    max_width: percent(92),
                    ..default()
                },
            ),
        ],
    ));
}

#[allow(clippy::too_many_arguments)]
fn sync_key_hints(
    modes: Res<LudifexModes>,
    build: Res<BuildState>,
    console: Res<LudifexConsole>,
    mut commands: Commands,
    mut header: Query<&mut Text, With<KeyHintHeader>>,
    mut roots: Query<&mut Visibility, With<KeyHintRoot>>,
    rows: Query<Entity, With<KeyHintRow>>,
    existing: Query<Entity, With<KeyHintChild>>,
    mut last: Local<Option<String>>,
) {
    for mut root_visibility in &mut roots {
        *root_visibility = if console.open || console.help_open {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    let (header_text, hints) = hint_model(&modes, &build);
    let signature = format!(
        "{}|{}|{}|{:?}|{}|{}",
        modes.revision,
        build.revision,
        header_text,
        modes.main,
        modes.aux.len(),
        build.mode as u8
    );
    if last.as_deref() == Some(signature.as_str()) {
        return;
    }
    *last = Some(signature);
    for mut text in &mut header {
        **text = header_text.clone();
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let Some(row) = rows.iter().next() else {
        return;
    };
    for (key, description) in hints {
        commands.entity(row).with_children(|row| {
            row.spawn((
                KeyHintChild,
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(6),
                    ..default()
                },
                children![
                    (
                        Node {
                            padding: UiRect::axes(px(6), px(3)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            border: UiRect::all(px(1)),
                            border_radius: BorderRadius::all(px(4)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.10, 0.16, 0.24, 0.94)),
                        BorderColor::all(Color::srgba(0.55, 0.78, 1.0, 0.9)),
                        children![(
                            Text::new(key),
                            TextFont {
                                font_size: FontSize::Px(11.5),
                                ..default()
                            },
                            TextColor(Color::srgb(0.95, 0.98, 1.0)),
                        )],
                    ),
                    (
                        Text::new(description),
                        TextFont {
                            font_size: FontSize::Px(11.5),
                            ..default()
                        },
                        TextColor(Color::srgb(0.82, 0.89, 0.96)),
                    ),
                ],
            ));
        });
    }
}

fn hint_model(modes: &LudifexModes, build: &BuildState) -> (String, Vec<(&'static str, String)>) {
    let mut header = format!(
        "MODE {}  ·  default {}",
        modes.main.label(),
        modes.default.label()
    );
    if !modes.aux.is_empty() {
        let aux: Vec<&str> = modes.aux.iter().map(|aux| aux.label()).collect();
        header.push_str(&format!("  ·  aux {}", aux.join(" + ")));
    }
    let mut hints: Vec<(&'static str, String)> = Vec::new();
    let esc = if modes.main != modes.default {
        Some(("Esc", format!("Default mode ({})", modes.default.label())))
    } else {
        None
    };
    let tab = ("Tab", "Next mode".to_string());
    match modes.main {
        MainMode::Build => {
            match build.mode {
                BuildMode::Idle | BuildMode::Radial => {
                    hints.push(("1", "City Wall".to_string()));
                    hints.push(("2", "House".to_string()));
                    hints.push(("3", "Select".to_string()));
                }
                BuildMode::Wall => match build.selected_wall.and_then(|i| build.walls.get(i)) {
                    Some(wall) if wall.stage == 0 => {
                        hints.push(("Click", "Add control point".to_string()));
                        hints.push(("Drag", "Pull curve handle".to_string()));
                        hints.push((
                            "C",
                            if wall.closed {
                                "Open curve".to_string()
                            } else {
                                "Close curve".to_string()
                            },
                        ));
                        hints.push(("Enter", "Finish curve".to_string()));
                        hints.push(("Backspace", "Undo point".to_string()));
                    }
                    Some(wall) if wall.stage == 1 => {
                        hints.push((
                            "Wheel",
                            format!("Thickness (up) {}", format_length(wall.thickness)),
                        ));
                        hints.push(("Mouse ↕", format!("Height {}", format_length(wall.height))));
                        hints.push(("Enter", "Confirm frame".to_string()));
                        hints.push(("Del", "Undo stage".to_string()));
                    }
                    Some(wall) if wall.stage == 2 => {
                        hints.push(("Enter", "Fill material".to_string()));
                        hints.push(("Del", "Undo stage".to_string()));
                    }
                    Some(_) => {
                        hints.push(("Del", "Undo fill".to_string()));
                    }
                    None => {
                        hints.push(("Click", "Start / resume wall".to_string()));
                    }
                },
                BuildMode::House => match build.selected_house.and_then(|i| build.houses.get(i)) {
                    Some(house) if house.stage == 0 => {
                        hints.push(("1", "Square".to_string()));
                        hints.push(("2", "Circle".to_string()));
                        hints.push(("3", "Polygon".to_string()));
                        hints.push(("R", "Cycle shape".to_string()));
                        hints.push(("I", "Subdivide".to_string()));
                        hints.push(("X", "Delete partition".to_string()));
                        hints.push(("Enter", "Finish foundation".to_string()));
                    }
                    Some(house) if house.stage == 1 => {
                        hints.push(("Mouse ↕", format!("Height {}", format_length(house.height))));
                        hints.push(("Enter", "Confirm frame".to_string()));
                        hints.push(("Del", "Undo stage".to_string()));
                    }
                    Some(house) if house.stage == 2 => {
                        hints.push(("Enter", "Hollow interior".to_string()));
                        hints.push(("Del", "Undo stage".to_string()));
                    }
                    Some(_) => {
                        hints.push(("Del", "Undo stage".to_string()));
                    }
                    None => {
                        hints.push(("Click", "Start / resume house".to_string()));
                    }
                },
                BuildMode::Select => {
                    hints.push(("Drag", "Draw ground box".to_string()));
                    hints.push(("RMB", "Cancel box".to_string()));
                }
                BuildMode::Terrain => {
                    hints.push(("Click", "Pick terrain vertex".to_string()));
                    hints.push(("Drag ↔", "Influence radius".to_string()));
                    hints.push(("Drag ↕", "Height".to_string()));
                }
            }
            hints.push(tab);
        }
        MainMode::Shoot => {
            hints.push(("WASD", "Move".to_string()));
            hints.push(("Mouse", "Aim".to_string()));
            hints.push(("Space", "Jump".to_string()));
            hints.push(("Shift", "Crouch".to_string()));
            hints.push(("B", "Build mode".to_string()));
            hints.push(("?", "Help".to_string()));
            hints.push((":", "Console".to_string()));
            hints.push(tab);
        }
        MainMode::Rpg => {
            hints.push(("WASD", "Move".to_string()));
            hints.push(("Mouse", "Look".to_string()));
            hints.push(("Space", "Jump".to_string()));
            hints.push(("Shift", "Crouch".to_string()));
            hints.push(("B", "Build mode".to_string()));
            hints.push(("?", "Help".to_string()));
            hints.push((":", "Console".to_string()));
            hints.push(tab);
        }
        MainMode::Rts | MainMode::Moba => {
            hints.push(("LMB", "Select unit".to_string()));
            hints.push(("Shift+LMB", "Add selection".to_string()));
            hints.push(("Drag", "Box select".to_string()));
            hints.push(("B", "Build mode".to_string()));
            hints.push(("?", "Help".to_string()));
            hints.push((":", "Console".to_string()));
            hints.push(tab);
        }
        MainMode::God => {
            hints.push(("WASD", "Fly".to_string()));
            hints.push(("Mouse", "Look".to_string()));
            hints.push(("LMB", "Click UI / focus".to_string()));
            hints.push(("?", "Help".to_string()));
            hints.push((":", "Console".to_string()));
            hints.push(tab);
        }
        MainMode::Assets => {
            hints.push(("LMB", "Place 3D cursor on ground".to_string()));
            hints.push(("Click asset", "Drop at cursor".to_string()));
            hints.push(("?", "Help".to_string()));
            hints.push((":", "Console".to_string()));
            hints.push(tab);
        }
    }
    if let Some(esc) = esc {
        hints.push(esc);
    }
    (header, hints)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ludifex_bevy::AuxMode;

    #[test]
    fn build_radial_lists_only_category_keys() {
        let mut modes = LudifexModes::default();
        modes.set_main(MainMode::Build).unwrap();
        let build = BuildState {
            mode: BuildMode::Radial,
            ..Default::default()
        };
        let (_, hints) = hint_model(&modes, &build);
        let keys: Vec<&str> = hints.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys, vec!["1", "2", "3", "Tab", "Esc"]);
    }

    #[test]
    fn rpg_header_names_aux_modes() {
        let mut modes = LudifexModes::default();
        modes.set_aux(AuxMode::Shoot, true).unwrap();
        let build = BuildState::default();
        let (header, _) = hint_model(&modes, &build);
        assert!(header.contains("aux SHOOT"));
    }
}
