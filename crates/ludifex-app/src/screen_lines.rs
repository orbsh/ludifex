//! Screen-space 1-pixel line overlay drawn with UI nodes.
//!
//! World-space build/selection wireframes are projected to window coordinates
//! and rendered as thin absolute UI strips above the viewport image, so a
//! 1-pixel stroke stays exactly one final screen pixel (crisp, no upscaling
//! blur from the 1280x720 offscreen 3D viewport).

use bevy::math::Rot2;
use bevy::prelude::*;
use bevy::ui::UiSystems;

/// One screen-space line segment collected for this frame (top-left logical
/// window coordinates).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ScreenLine {
    pub a: Vec2,
    pub b: Vec2,
    pub color: Color,
}

#[derive(Resource)]
pub(crate) struct ScreenLines {
    pub lines: Vec<ScreenLine>,
    pub thickness: f32,
}

impl Default for ScreenLines {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            thickness: 1.0,
        }
    }
}

impl ScreenLines {
    pub fn push(&mut self, a: Vec2, b: Vec2, color: Color) {
        if (b - a).length_squared() > 0.01 {
            self.lines.push(ScreenLine { a, b, color });
        }
    }
}

#[derive(Component)]
struct ScreenLineNode;

#[derive(Resource, Default)]
struct ScreenLinePool {
    entities: Vec<Entity>,
}

pub struct LudifexScreenLinesPlugin;

impl Plugin for LudifexScreenLinesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ScreenLines>()
            .init_resource::<ScreenLinePool>()
            .add_systems(PostUpdate, render_screen_lines.before(UiSystems::Layout));
    }
}

fn render_screen_lines(
    mut commands: Commands,
    mut lines: ResMut<ScreenLines>,
    mut pool: ResMut<ScreenLinePool>,
    mut nodes: Query<
        (
            &mut Node,
            &mut BackgroundColor,
            &mut UiTransform,
            &mut Visibility,
        ),
        With<ScreenLineNode>,
    >,
) {
    let thickness = lines.thickness.max(0.1);
    for (index, line) in lines.lines.iter().enumerate() {
        let delta = line.b - line.a;
        let length = delta.length();
        if length < 0.1 {
            continue;
        }
        let angle = delta.y.atan2(delta.x);
        let mid = (line.a + line.b) * 0.5;
        let left = mid.x - length * 0.5;
        let top = mid.y - thickness * 0.5;
        let rotation = Rot2::radians(angle);
        if index < pool.entities.len() {
            if let Ok((mut node, mut background, mut transform, mut visibility)) =
                nodes.get_mut(pool.entities[index])
            {
                node.left = px(left);
                node.top = px(top);
                node.width = px(length);
                node.height = px(thickness);
                background.0 = line.color;
                *transform = UiTransform::from_rotation(rotation);
                *visibility = Visibility::Inherited;
            }
        } else {
            let entity = commands
                .spawn((
                    ScreenLineNode,
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(left),
                        top: px(top),
                        width: px(length),
                        height: px(thickness),
                        ..default()
                    },
                    BackgroundColor(line.color),
                    UiTransform::from_rotation(rotation),
                    GlobalZIndex(65),
                    Visibility::Inherited,
                ))
                .id();
            pool.entities.push(entity);
        }
    }
    for entity in pool.entities.iter().skip(lines.lines.len()) {
        if let Ok((_, _, _, mut visibility)) = nodes.get_mut(*entity) {
            *visibility = Visibility::Hidden;
        }
    }
    lines.lines.clear();
}
