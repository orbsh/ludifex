//! Bottom-centre virtual keyboard HUD: lists only the keys valid in the
//! current mode/context, with keycap labels and short descriptions.

use bevy::prelude::*;
use ludifex_bevy::{LudifexConsole, LudifexModes, MainMode};

use crate::build::{BuildMode, BuildState};
use crate::teleport_skill::TeleportSkill;
use crate::build_kind::BuildRegistry;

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
    registry: Res<BuildRegistry>,
    console: Res<LudifexConsole>,
    teleport_skill: Res<TeleportSkill>,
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
    let (header_text, hints) = hint_model(&modes, &build, &registry, &teleport_skill);
    let signature = format!(
        "{}|{}|{}|{:?}|{}|{}|{}",
        modes.revision,
        build.revision,
        header_text,
        modes.main,
        modes.aux.len(),
        build.mode as u8,
        teleport_skill.active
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

fn hint_model(
    modes: &LudifexModes,
    build: &BuildState,
    registry: &BuildRegistry,
    teleport_skill: &TeleportSkill,
) -> (String, Vec<(&'static str, String)>) {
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
    let tab = ("Tab", "Switch Embodied / Observer".to_string());
    match modes.main {
        MainMode::Embodied => {
            hints.push(("WASD", "Move".to_string()));
            hints.push(("Mouse", "Look".to_string()));
            hints.push(("Space", "Jump".to_string()));
            hints.push(("Shift", "Crouch".to_string()));
            if modes.has_aux(ludifex_bevy::AuxMode::Aim) {
                hints.push(("LMB", "Aim".to_string()));
            }
            hints.push(("?", "Help".to_string()));
            hints.push((":", "Console".to_string()));
            hints.push(tab);
        }
        MainMode::Observer => {
            if modes.has_aux(ludifex_bevy::AuxMode::Build) {
                const DIGITS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];
                match build.mode {
                    BuildMode::Idle | BuildMode::Radial => {
                        for (index, kind) in registry.ordered().enumerate().take(DIGITS.len()) {
                            hints.push((DIGITS[index], kind.label().to_string()));
                        }
                    }
                    BuildMode::Kind => {
                        let plan_hints = build.selected_hints();
                        if plan_hints.is_empty() {
                            hints.push(("Click", "Start / resume".to_string()));
                        } else {
                            hints.extend(plan_hints);
                        }
                    }
                    BuildMode::Terrain => {
                        hints.push(("Click", "Pick terrain vertex".to_string()));
                        hints.push(("Drag ↔", "Influence radius".to_string()));
                        hints.push(("Drag ↕", "Height".to_string()));
                    }
                }
                hints.push(("Alt+Wheel", "Zoom".to_string()));
                hints.push(("Alt+Mouse", "Rotate".to_string()));
                hints.push(("B", "Exit build".to_string()));
                hints.push(tab);
            } else if modes.observer_lock {
                if teleport_skill.active {
                    hints.push(("LMB", "Teleport here".to_string()));
                    hints.push(("T", "Cancel teleport".to_string()));
                } else {
                    hints.push(("LMB", "Walk to target".to_string()));
                    hints.push(("T", "Teleport".to_string()));
                }
                hints.push(("Alt+Wheel", "Zoom".to_string()));
                hints.push(("Alt+Mouse", "Rotate".to_string()));
                hints.push(("B", "Build mode".to_string()));
                hints.push(("V", "Unlock view".to_string()));
                hints.push(("?", "Help".to_string()));
                hints.push((":", "Console".to_string()));
                hints.push(tab);
            } else {
                if teleport_skill.active {
                    hints.push(("LMB", "Teleport here".to_string()));
                    hints.push(("T", "Cancel teleport".to_string()));
                } else {
                    hints.push(("LMB", "Select unit / walk there".to_string()));
                    hints.push(("T", "Teleport".to_string()));
                }
                hints.push(("Shift+LMB", "Add selection".to_string()));
                hints.push(("Drag", "Box select".to_string()));
                hints.push(("WASD", "Pan camera".to_string()));
                hints.push(("Alt+Wheel", "Zoom".to_string()));
                hints.push(("Alt+Mouse", "Rotate".to_string()));
                hints.push(("B", "Build mode".to_string()));
                hints.push(("V", "Lock view".to_string()));
                hints.push(("?", "Help".to_string()));
                hints.push((":", "Console".to_string()));
                hints.push(tab);
            }
        }
        MainMode::God => {
            hints.push(("WASD", "Fly".to_string()));
            hints.push(("Right-drag", "Look".to_string()));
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
    if !modes.aux.is_empty() {
        hints.push(("Esc", "Exit auxiliary".to_string()));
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
        modes.set_main(MainMode::Observer).unwrap();
        modes.set_aux(ludifex_bevy::AuxMode::Build, true).unwrap();
        let build = BuildState {
            mode: BuildMode::Radial,
            ..Default::default()
        };
        let mut registry = BuildRegistry::default();
        crate::build::register_builtin_kinds(&mut registry);
        let (_, hints) = hint_model(&modes, &build, &registry, &TeleportSkill::default());
        let keys: Vec<&str> = hints.iter().map(|(key, _)| *key).collect();
        assert_eq!(
            keys,
            vec![
                "1",
                "2",
                "3",
                "4",
                "5",
                "Alt+Wheel",
                "Alt+Mouse",
                "B",
                "Tab",
                "Esc"
            ]
        );
    }

    #[test]
    fn rpg_header_names_aux_modes() {
        let mut modes = LudifexModes::default();
        modes.set_aux(AuxMode::Aim, true).unwrap();
        let build = BuildState::default();
        let mut registry = BuildRegistry::default();
        crate::build::register_builtin_kinds(&mut registry);
        let (header, _) = hint_model(&modes, &build, &registry, &TeleportSkill::default());
        assert!(header.contains("aux AIM"));
    }

    #[test]
    fn observer_hints_offer_the_teleport_skill() {
        let mut modes = LudifexModes::default();
        modes.set_main(MainMode::Observer).unwrap();
        let build = BuildState::default();
        let mut registry = BuildRegistry::default();
        crate::build::register_builtin_kinds(&mut registry);
        let (_, hints) = hint_model(&modes, &build, &registry, &TeleportSkill::default());
        assert!(hints.iter().any(|(key, text)| *key == "T" && text == "Teleport"));
        // Unlocked (Command) viewport also lists the skill.
        modes.set_observer_lock(false);
        let (_, hints) = hint_model(&modes, &build, &registry, &TeleportSkill::default());
        assert!(hints.iter().any(|(key, text)| *key == "T" && text == "Teleport"));
        // Armed: LMB teleports to the cursor and T cancels.
        let armed = TeleportSkill {
            active: true,
            cursor_target: None,
        };
        let (_, hints) = hint_model(&modes, &build, &registry, &armed);
        assert!(hints.iter().any(|(key, text)| *key == "LMB" && text == "Teleport here"));
        assert!(hints.iter().any(|(key, text)| *key == "T" && text == "Cancel teleport"));
    }

}
