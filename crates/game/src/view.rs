use crate::player_settings::{Control, PlayerSettings};
use bevy::{
    camera::CameraOutputMode,
    core_pipeline::tonemapping::Tonemapping,
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    window::{CursorOptions, PrimaryWindow},
};
use boltrunner_client::{NetworkPresentation, PresentationPosition, Session};
use boltrunner_shared::{PlayerId, PlayerInput, PlayerState, level, player_color::PlayerColor};
use lightyear::prelude::{client::input::InputSystems, input::native::*, *};

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct CameraUpdated;

pub struct ViewPlugin;

impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Look>()
            .insert_resource(ClearColor(Color::srgb(0.055, 0.07, 0.095)))
            .add_systems(Startup, build_scene)
            .add_systems(
                Update,
                (
                    crate::map::build_map,
                    crate::map::finish_loading,
                    crate::map::tune_lighting,
                )
                    .chain()
                    .after(boltrunner_client::update_session),
            )
            .add_systems(
                PreUpdate,
                look_input
                    .after(bevy::input::InputSystems)
                    .after(crate::debug_menu::MenuInput),
            )
            .add_systems(
                FixedPreUpdate,
                buffer_input.in_set(InputSystems::WriteClientInputs),
            )
            .add_systems(
                Update,
                (
                    attach_visuals,
                    sync_bodies,
                    sync_shapes,
                    follow_camera.in_set(CameraUpdated),
                )
                    .chain()
                    .after(boltrunner_client::update_session)
                    .after(InterpolationSystems::Interpolate)
                    .after(NetworkPresentation),
            );
    }
}

#[derive(Resource, Default)]
pub(crate) struct Look {
    yaw: f32,
    pitch: f32,
    pub(crate) locked: bool,
    dash_press: u16,
    jump_press: u16,
    interact_press: u16,
    fire_press: u16,
    reload_press: u16,
    slot: u8,
    slot_press: u16,
    dev_press_seen: u16,
    player: Option<u64>,
}
#[derive(Component)]
pub(crate) struct PlayerVisual;
#[derive(Component)]
struct BodyShape {
    radius: f32,
    height: f32,
}
#[derive(Component)]
struct Visor;
#[derive(Component)]
pub(crate) struct PlayerCamera;
#[derive(Component)]
pub(crate) struct Crosshair;

fn build_scene(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        // Compose the world before the weapon/UI view. WebGL draws both views
        // directly to the output; native presents their shared intermediate once.
        Camera {
            output_mode: CameraOutputMode::Skip,
            ..default()
        },
        bevy::camera::Exposure::INDOOR,
        // The original lightmap pipeline already produces display-ready lighting.
        Tonemapping::None,
        Projection::Perspective(PerspectiveProjection {
            fov: 90.0_f32.to_radians(),
            ..default()
        }),
        Transform::from_xyz(0.0, 5.0, 0.0),
        PlayerCamera,
        Msaa::Off,
    ));
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: percent(50),
            top: percent(50),
            width: px(4),
            height: px(4),
            ..default()
        },
        BackgroundColor(Color::WHITE),
        Crosshair,
    ));
}

type PlayerWithoutVisual = (With<PlayerId>, Without<PlayerVisual>);

fn attach_visuals(
    mut commands: Commands,
    players: Query<(Entity, Has<Predicted>, &PlayerColor, &PlayerState), PlayerWithoutVisual>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (entity, local, player_color, state) in &players {
        commands.entity(entity).insert((
            PlayerVisual,
            Transform::default(),
            if local {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            },
        ));
        let [r, g, b] = player_color.rgb();
        let color = materials.add(StandardMaterial {
            base_color: Color::srgb(r, g, b),
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        });
        let visor = materials.add(StandardMaterial {
            base_color: Color::srgb(0.03, 0.05, 0.07),
            unlit: true,
            ..default()
        });
        commands.entity(entity).with_children(|parent| {
            parent.spawn((
                crate::characters::FallbackCharacter,
                Mesh3d(meshes.add(Capsule3d::new(
                    state.tuning.player_radius,
                    state.tuning.player_height - 2.0 * state.tuning.player_radius,
                ))),
                BodyShape {
                    radius: state.tuning.player_radius,
                    height: state.tuning.player_height,
                },
                MeshMaterial3d(color),
                Transform::from_xyz(0.0, state.tuning.player_height / 2.0, 0.0),
            ));
            parent.spawn((
                crate::characters::FallbackCharacter,
                Mesh3d(meshes.add(Cuboid::new(0.55, 0.18, 0.16))),
                Visor,
                MeshMaterial3d(visor),
                Transform::from_xyz(0.0, 1.45, -0.34),
            ));
        });
    }
}

pub(crate) fn look_input(
    mut look: ResMut<Look>,
    settings: Res<PlayerSettings>,
    menu: Res<crate::debug_menu::DebugMenu>,
    maps: Res<crate::map_menu::MapMenu>,
    weapons: Res<crate::weapon_menu::WeaponMenu>,
    characters: Res<crate::character_menu::CharacterMenu>,
    session: Res<Session>,
    motion: Res<AccumulatedMouseMotion>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<(&Window, &CursorOptions), With<PrimaryWindow>>,
    local: Query<&PlayerState, With<Predicted>>,
    player_ids: Query<&PlayerId, With<Predicted>>,
    blast_view: Res<crate::arsenal::DroneBlastView>,
) {
    let player = player_ids.iter().next().map(|id| id.0);
    if look.player != player {
        look.player = player;
        look.slot = 0;
        look.slot_press = 0;
    }
    let developer_changed = look.dev_press_seen != weapons.request_press;
    look.dev_press_seen = weapons.request_press;
    look.locked = session.is_playing()
        && blast_view.remaining <= 0.0
        && !menu.open
        && !maps.open
        && !weapons.open
        && !characters.open
        && !local.iter().any(|p| p.match_paused)
        && window.0.focused
        && crate::platform::pointer_locked(window.1);
    if look.locked {
        if !developer_changed {
            for (slot, key) in [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3]
                .into_iter()
                .enumerate()
            {
                if keys.just_pressed(key) {
                    look.slot = slot as u8;
                    look.slot_press = look.slot_press.wrapping_add(1);
                }
            }
        }
        if mouse.just_pressed(MouseButton::Left) {
            look.fire_press = look.fire_press.wrapping_add(1);
        }
        if !developer_changed && settings.just_pressed(&keys, Control::Interact) {
            look.interact_press = look.interact_press.wrapping_add(1);
        }
        if settings.just_pressed(&keys, Control::Reload) {
            look.reload_press = look.reload_press.wrapping_add(1);
        }
        if settings.just_pressed(&keys, Control::Jump) {
            look.jump_press = look.jump_press.wrapping_add(1);
        }
        if settings.just_pressed(&keys, Control::Dash) {
            look.dash_press = look.dash_press.wrapping_add(1);
        }
        if !local.iter().any(|state| state.death.is_some()) {
            let scoped = mouse.pressed(MouseButton::Right)
                && local.iter().any(|state| {
                    state.weapon.selected == boltrunner_shared::arsenal::WeaponKind::Sniper
                        && state.weapon.reload_ticks == 0
                });
            let sensitivity = settings.sensitivity()
                * if scoped {
                    local
                        .iter()
                        .next()
                        .unwrap()
                        .tuning
                        .scoped_fov_degrees(settings.fov())
                        / settings.fov()
                } else {
                    1.0
                };
            look.yaw = (look.yaw - motion.delta.x * sensitivity).rem_euclid(std::f32::consts::TAU);
            look.pitch = (look.pitch
                - motion.delta.y * sensitivity * if settings.invert_y { -1.0 } else { 1.0 })
            .clamp(-PlayerInput::MAX_PITCH, PlayerInput::MAX_PITCH);
        }
    }
}

fn buffer_input(
    look: Res<Look>,
    settings: Res<PlayerSettings>,
    weapons: Res<crate::weapon_menu::WeaponMenu>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut players: Query<&mut ActionState<PlayerInput>, With<InputMarker<PlayerInput>>>,
) {
    for mut action in &mut players {
        action.0 = PlayerInput {
            forward: look.locked && settings.pressed(&keys, Control::Forward),
            backward: look.locked && settings.pressed(&keys, Control::Backward),
            left: look.locked && settings.pressed(&keys, Control::Left),
            right: look.locked && settings.pressed(&keys, Control::Right),
            jump_press: look.jump_press,
            interact_press: look.interact_press,
            dash_press: look.dash_press,
            fire: look.locked && mouse.pressed(MouseButton::Left),
            fire_press: look.fire_press,
            reload_press: look.reload_press,
            alt: look.locked && mouse.pressed(MouseButton::Right),
            up: look.locked && settings.pressed(&keys, Control::Jump),
            down: look.locked && settings.pressed(&keys, Control::Dash),
            slot: look.slot,
            slot_press: look.slot_press,
            dev_weapon: weapons.selected,
            dev_weapon_press: weapons.request_press,
            yaw: PlayerInput::encode_yaw(look.yaw),
            pitch: PlayerInput::encode_pitch(look.pitch),
        };
    }
}

fn sync_bodies(mut players: Query<(&PlayerState, &mut Transform), With<PlayerVisual>>) {
    for (state, mut transform) in &mut players {
        transform.translation = state.position;
        transform.rotation = Quat::from_rotation_y(state.yaw);
    }
}

fn sync_shapes(
    players: Query<&PlayerState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut bodies: Query<(&ChildOf, &mut BodyShape, &mut Mesh3d, &mut Transform)>,
    mut visors: Query<(&ChildOf, &mut Transform), (With<Visor>, Without<BodyShape>)>,
) {
    for (parent, mut shape, mut mesh, mut transform) in &mut bodies {
        let Ok(state) = players.get(parent.parent()) else {
            continue;
        };
        let radius = state.tuning.player_radius;
        let height = state.tuning.player_height;
        if shape.radius != radius || shape.height != height {
            mesh.0 = meshes.add(Capsule3d::new(radius, height - 2.0 * radius));
            transform.translation.y = height / 2.0;
            shape.radius = radius;
            shape.height = height;
        }
    }
    for (parent, mut transform) in &mut visors {
        let Ok(state) = players.get(parent.parent()) else {
            continue;
        };
        transform.scale = Vec3::new(
            state.tuning.player_radius / 0.4,
            state.tuning.player_height / 1.8,
            state.tuning.player_radius / 0.4,
        );
        transform.translation = Vec3::new(0.0, 1.45 * transform.scale.y, -0.34 * transform.scale.z);
    }
}

fn follow_camera(
    player_settings: Res<PlayerSettings>,
    settings: Res<boltrunner_client::tuning::TuningClient>,
    look: Res<Look>,
    menu: Res<crate::debug_menu::DebugMenu>,
    weapons: Res<crate::weapon_menu::WeaponMenu>,
    mouse: Res<ButtonInput<MouseButton>>,
    time: Res<Time>,
    real_time: Res<Time<Real>>,
    mut blast_view: ResMut<crate::arsenal::DroneBlastView>,
    characters: Res<crate::character_menu::CharacterMenu>,
    mut local: Query<
        (&PlayerState, Option<&PresentationPosition>, &mut Visibility),
        With<Predicted>,
    >,
    mut camera: Single<
        (&mut Transform, &mut Projection),
        (With<PlayerCamera>, Without<PlayerState>),
    >,
    mut crosshair: Single<&mut Node, With<Crosshair>>,
) {
    let tuning = settings.values().presentation;
    let (camera, projection) = &mut *camera;
    if let Projection::Perspective(projection) = &mut **projection {
        let scoped = local.iter().next().is_some_and(|(state, _, _)| {
            state.weapon.selected == boltrunner_shared::arsenal::WeaponKind::Sniper
                && state.weapon.reload_ticks == 0
                && state.death.is_none()
                && state.drone.is_none_or(|d| !d.controlling)
        }) && look.locked
            && mouse.pressed(MouseButton::Right);
        let target = if scoped {
            local
                .iter()
                .next()
                .unwrap()
                .0
                .tuning
                .scoped_fov_degrees(player_settings.fov())
        } else {
            player_settings.fov()
        };
        projection.fov +=
            (target.to_radians() - projection.fov) * (1.0 - (-16.0 * time.delta_secs()).exp());
    }
    crosshair.width = px(tuning.crosshair_size);
    crosshair.height = px(tuning.crosshair_size);
    blast_view.remaining = (blast_view.remaining - real_time.delta_secs()).max(0.0);
    if let Ok((state, presentation, mut body)) = local.single_mut() {
        let canonical_eye = state.position + Vec3::Y * state.tuning.eye_height;
        let eye = level::world().clip_camera(
            canonical_eye,
            presentation.map_or(state.position, |position| position.0)
                + Vec3::Y * state.tuning.eye_height,
            tuning.camera_collision_radius,
        );
        if blast_view.remaining > 0.0 {
            let progress = 1.0 - blast_view.remaining / blast_view.duration.max(f32::EPSILON);
            let rotation =
                Quat::from_rotation_y(look.yaw + state.view_yaw_offset + progress * 0.12);
            let desired = blast_view.center + rotation * Vec3::new(2.3, 2.0, 4.0 + progress * 0.8);
            camera.translation = level::world().clip_camera(
                blast_view.center,
                desired,
                tuning.camera_collision_radius,
            );
            camera.look_at(blast_view.center, Vec3::Y);
            let mut probe = boltrunner_shared::weapon::Projectile::from_shot(0, state, &default());
            probe.position = camera.translation;
            probe.radius = 0.01;
            probe.can_hit_owner = true;
            let obscures_blast = matches!(
                boltrunner_shared::weapon::trace_moving(
                    level::world(),
                    &probe,
                    blast_view.center - camera.translation,
                    [(
                        0,
                        state.position,
                        Vec3::ZERO,
                        state.tuning.player_radius,
                        state.tuning.player_height
                    )],
                ),
                Some((_, boltrunner_shared::weapon::Impact::Player(_)))
            );
            *body = if !obscures_blast
                && camera.translation.distance(eye) > state.tuning.player_radius + 0.2
            {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            crosshair.display = Display::None;
            return;
        }
        if let Some(death) = state.death {
            // Quadratic ease-out, then hold until respawn.
            let progress = if tuning.death_camera_time == 0.0 {
                1.0
            } else {
                (death.total_ticks.saturating_sub(death.remaining_ticks) as f32
                    / (tuning.death_camera_time.max(f32::EPSILON)
                        * boltrunner_shared::TICK_HZ as f32))
                    .clamp(0.0, 1.0)
            };
            let eased = 1.0 - (1.0 - progress).powi(2);
            let end = eye
                + Quat::from_rotation_y(state.yaw)
                    * Vec3::new(
                        0.0,
                        tuning.death_camera_height,
                        tuning.death_camera_distance,
                    );
            camera.translation = level::world().clip_camera(
                eye,
                eye.lerp(end, eased),
                tuning.camera_collision_radius,
            );
            let start_rotation = Quat::from_euler(EulerRot::YXZ, state.yaw, death.pitch, 0.0);
            let target = state.position + Vec3::Y * (state.tuning.player_height / 2.0);
            let end_rotation = if end.distance_squared(target) > 1e-8 {
                Transform::from_translation(end)
                    .looking_at(target, Vec3::Y)
                    .rotation
            } else {
                start_rotation
            };
            camera.rotation = start_rotation.slerp(end_rotation, eased);
            // Reveal the body after the camera has cleared its head/near plane.
            *body = if camera.translation.distance(eye) > state.tuning.player_radius + 0.2 {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            crosshair.display = Display::None;
            return;
        }
        *body = if state.drone.is_some_and(|d| d.controlling) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        crosshair.display = if menu.open || weapons.open || characters.open {
            Display::None
        } else {
            Display::Flex
        };
        camera.translation = state
            .drone
            .filter(|d| d.controlling)
            .map_or(eye, |d| d.position);
        camera.rotation = Quat::from_euler(
            EulerRot::YXZ,
            look.yaw + state.view_yaw_offset,
            look.pitch,
            0.0,
        );
    }
}
