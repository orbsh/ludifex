//! Top-centre lock HUD: small concentric abstract glyphs drawn as procedural
//! SDF icons in the top bar. From the inside out: crosshair reticle = view
//! lock, square ring = viewport lock, circle ring = character lock, three-bar
//! slanted wings = flight mode.
//!
//! The icons are generated once into RGBA8 textures (anti-aliased signed
//! distance rasterisation with a dark halo for readability over bright sky),
//! tinted ivory, and shown/hidden individually from `LudifexCamera`.

use bevy::asset::RenderAssetUsages;
use bevy::image::Image;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use ludifex_bevy::{CameraMode, LockKind, LudifexCamera};

const SIZE: u32 = 128;
const HALF: f32 = 128.0;
const DISPLAY: f32 = 58.0;

#[derive(Component)]
struct LockLayer(LockKind);

pub struct LudifexLockHudPlugin;

impl Plugin for LudifexLockHudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_lock_hud)
            .add_systems(Update, sync_lock_hud);
    }
}

fn spawn_lock_hud(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let crosshair = images.add(make_image(crosshair_sdf));
    let square = images.add(make_image(square_sdf));
    let circle = images.add(make_image(circle_sdf));
    let wings = images.add(make_image(wings_sdf));
    let layers = [
        (LockKind::Flight, wings),
        (LockKind::Character, circle),
        (LockKind::Viewport, square),
        (LockKind::View, crosshair),
    ];
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                top: px(4),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::FlexStart,
                ..default()
            },
            GlobalZIndex(120),
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: px(DISPLAY),
                height: px(DISPLAY),
                position_type: PositionType::Relative,
                ..default()
            })
            .with_children(|widget| {
                for (kind, handle) in layers {
                    widget.spawn((
                        LockLayer(kind),
                        ImageNode {
                            color: Color::srgba(1.0, 1.0, 1.0, 0.72),
                            ..ImageNode::new(handle)
                        },
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(0),
                            top: px(0),
                            width: px(DISPLAY),
                            height: px(DISPLAY),
                            ..default()
                        },
                        Visibility::Hidden,
                    ));
                }
            });
        });
}

fn sync_lock_hud(camera: Res<LudifexCamera>, mut layers: Query<(&LockLayer, &mut Visibility)>) {
    for (layer, mut visibility) in &mut layers {
        let active = match layer.0 {
            LockKind::View => camera.view_lock,
            LockKind::Viewport => camera.viewport_lock,
            LockKind::Character => camera.character_lock,
            LockKind::Flight => camera.mode == CameraMode::Fly,
        };
        *visibility = if active {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

/// Signed distance (negative inside) of a small crosshair reticle: four short
/// arms with a centre gap and a centre dot.
fn crosshair_sdf(x: f32, y: f32) -> f32 {
    let arm = 20.0f32;
    let gap = 5.0f32;
    let half_thickness = 2.2f32;
    let center = (gap + arm) * 0.5;
    let half_length = (arm - gap) * 0.5;
    let horizontal = rect_sdf(x.abs() - center, y, half_length, half_thickness);
    let vertical = rect_sdf(x, y.abs() - center, half_thickness, half_length);
    let dot = (x * x + y * y).sqrt() - 2.2;
    horizontal.min(vertical).min(dot)
}

fn rect_sdf(x: f32, y: f32, half_w: f32, half_h: f32) -> f32 {
    let dx = x.abs() - half_w;
    let dy = y.abs() - half_h;
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0)
}

fn square_sdf(x: f32, y: f32) -> f32 {
    let half = 42.0f32;
    let edge = x.abs().max(y.abs()) - half;
    edge.abs() - 2.8
}

fn circle_sdf(x: f32, y: f32) -> f32 {
    ((x * x + y * y).sqrt() - 64.0).abs() - 2.8
}

/// Wings: three horizontal bars per side, widest at the top line and narrowest
/// at the bottom (inverted trapezoid silhouette), each outer tip cut along a
/// diagonal. Only the three bars are drawn; there is no wing membrane.
fn wings_sdf(x: f32, y: f32) -> f32 {
    let ax = x.abs();
    let half_thickness = 3.0f32;
    let inner = 78.0f32;
    let rows = [(-26.0f32, 116.0f32), (0.0, 105.0), (26.0, 94.0)];
    let mut best = f32::MAX;
    for (row_y, outer) in rows {
        let top = row_y - half_thickness;
        let bottom = row_y + half_thickness;
        let quad = [
            (inner, top),
            (outer + 3.8, top),
            (outer - 3.8, bottom),
            (inner, bottom),
        ];
        best = best.min(polygon_sdf(ax, y, &quad));
    }
    best
}

fn polygon_sdf(x: f32, y: f32, points: &[(f32, f32)]) -> f32 {
    let mut positive = false;
    let mut negative = false;
    let mut min_edge = f32::MAX;
    for index in 0..points.len() {
        let a = points[index];
        let b = points[(index + 1) % points.len()];
        let ex = b.0 - a.0;
        let ey = b.1 - a.1;
        let cross = ex * (y - a.1) - ey * (x - a.0);
        if cross > 0.0 {
            positive = true;
        } else if cross < 0.0 {
            negative = true;
        }
        min_edge = min_edge.min(segment_distance(x, y, a, b));
    }
    if positive && negative {
        min_edge
    } else {
        -min_edge
    }
}

fn segment_distance(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let ex = b.0 - a.0;
    let ey = b.1 - a.1;
    let length_sq = ex * ex + ey * ey;
    let t = if length_sq <= f32::EPSILON {
        0.0
    } else {
        (((x - a.0) * ex + (y - a.1) * ey) / length_sq).clamp(0.0, 1.0)
    };
    let px = a.0 + ex * t;
    let py = a.1 + ey * t;
    (x - px).hypot(y - py)
}

fn make_image(shape: impl Fn(f32, f32) -> f32) -> Image {
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    let light = [0.97f32, 0.94, 0.85];
    let dark = [0.01f32, 0.02, 0.04];
    let scale = 2.0 * HALF / SIZE as f32;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = (x as f32 + 0.5) * scale - HALF;
            let py = (y as f32 + 0.5) * scale - HALF;
            let distance = shape(px, py);
            let fill = (0.5 - distance / 2.4).clamp(0.0, 1.0) * 0.94;
            let halo = (0.5 - (distance - 2.2) / 2.4).clamp(0.0, 1.0) * 0.55;
            let halo = halo * (1.0 - fill);
            let alpha = fill + halo;
            if alpha <= 0.004 {
                data.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                let r = (light[0] * fill + dark[0] * halo) / alpha;
                let g = (light[1] * fill + dark[1] * halo) / alpha;
                let b = (light[2] * fill + dark[2] * halo) / alpha;
                data.extend_from_slice(&[
                    (r * 255.0) as u8,
                    (g * 255.0) as u8,
                    (b * 255.0) as u8,
                    (alpha * 255.0) as u8,
                ]);
            }
        }
    }
    Image::new(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyph_sdfs_have_expected_centres_and_edges() {
        assert!(crosshair_sdf(0.0, 0.0) < 0.0);
        assert!(crosshair_sdf(12.0, 0.0) < 0.0);
        assert!(crosshair_sdf(24.0, 0.0) > 0.0);
        assert!(square_sdf(42.0, 0.0) < 0.0);
        assert!(square_sdf(0.0, 0.0) > 0.0);
        assert!(circle_sdf(64.0, 0.0) < 0.0);
        assert!(circle_sdf(0.0, 0.0) > 0.0);
        assert!(wings_sdf(95.0, -26.0) < 0.0);
        assert!(wings_sdf(95.0, 26.0) > 0.0);
    }

    #[test]
    fn lock_hud_spawns_four_generated_image_layers() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_lock_hud);
        app.update();
        let mut query = app.world_mut().query::<&LockLayer>();
        let layers = query.iter(app.world()).count();
        assert_eq!(layers, 4);
    }

    #[test]
    fn lock_layers_show_only_active_states() {
        let mut app = App::new();
        app.init_resource::<LudifexCamera>()
            .add_systems(Update, sync_lock_hud);
        let entity = app
            .world_mut()
            .spawn((LockLayer(LockKind::View), Visibility::Hidden))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(entity),
            Some(&Visibility::Hidden)
        );
        app.world_mut().resource_mut::<LudifexCamera>().view_lock = true;
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(entity),
            Some(&Visibility::Inherited)
        );
    }
}
