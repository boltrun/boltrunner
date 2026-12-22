use bevy::{light::NotShadowCaster, prelude::*};
use boltrunner_client::Session;
use boltrunner_shared::crystals::Crystal;

pub struct CrystalVisualsPlugin;

impl Plugin for CrystalVisualsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(
            Update,
            (update, animate_pulse)
                .chain()
                .after(boltrunner_client::update_session),
        );
    }
}

#[derive(Resource)]
struct CrystalAssets {
    mesh: Handle<Mesh>,
    shard: Handle<StandardMaterial>,
    pulse: Handle<StandardMaterial>,
}

#[derive(Component)]
struct CrystalVisual {
    was_active: bool,
}

#[derive(Component)]
struct CrystalPulse {
    elapsed: f32,
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(CrystalAssets {
        mesh: meshes.add(Sphere::new(1.0).mesh().ico(0).expect("faceted crystal")),
        shard: materials.add(StandardMaterial {
            base_color: Color::srgb(0.18, 0.94, 0.80),
            emissive: LinearRgba::rgb(0.08, 0.55, 0.48),
            metallic: 0.35,
            perceptual_roughness: 0.22,
            ..default()
        }),
        pulse: materials.add(StandardMaterial {
            base_color: Color::srgba(0.2, 0.9, 0.73, 0.26),
            unlit: true,
            alpha_mode: AlphaMode::Add,
            ..default()
        }),
    });
}

fn update(
    mut commands: Commands,
    assets: Res<CrystalAssets>,
    session: Res<Session>,
    time: Res<Time>,
    mut crystals: Query<(
        Entity,
        &Crystal,
        Option<(&mut CrystalVisual, &mut Transform, &mut Visibility)>,
    )>,
) {
    for (entity, crystal, visual) in &mut crystals {
        let in_match = session.is_playing() && session.map_revision == Some(crystal.map_revision);
        let visible = in_match && crystal.active;
        let visibility = if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        let angle = time.elapsed_secs();
        let transform = Transform::from_translation(crystal.position)
            .with_rotation(Quat::from_rotation_y(angle) * Quat::from_rotation_z(0.24))
            .with_scale(crystal.radius * Vec3::new(0.60, 1.08, 0.60));
        if let Some((mut visual, mut pose, mut shown)) = visual {
            if in_match && visual.was_active && !visible {
                commands.entity(entity).with_child((
                    Mesh3d(assets.mesh.clone()),
                    MeshMaterial3d(assets.pulse.clone()),
                    Transform::default(),
                    // The shard is hidden during respawn.
                    Visibility::Visible,
                    NotShadowCaster,
                    CrystalPulse { elapsed: 0.0 },
                ));
            }
            visual.was_active = visible;
            *pose = transform;
            *shown = visibility;
        } else {
            commands.entity(entity).insert((
                CrystalVisual {
                    was_active: visible,
                },
                Mesh3d(assets.mesh.clone()),
                MeshMaterial3d(assets.shard.clone()),
                transform,
                visibility,
                NotShadowCaster,
            ));
        }
    }
}

fn animate_pulse(
    mut commands: Commands,
    session: Res<Session>,
    time: Res<Time>,
    parents: Query<(&Crystal, &Transform), Without<CrystalPulse>>,
    mut pulses: Query<(Entity, &ChildOf, &mut CrystalPulse, &mut Transform)>,
) {
    for (entity, parent, mut pulse, mut transform) in &mut pulses {
        let Ok((crystal, parent_transform)) = parents.get(parent.parent()) else {
            continue;
        };
        pulse.elapsed += time.delta_secs();
        let progress = pulse.elapsed / 0.35;
        if progress >= 1.0 || session.map_revision != Some(crystal.map_revision) {
            commands.entity(entity).despawn();
        } else {
            transform.scale = Vec3::splat(crystal.blast_radius * (0.12 + 0.88 * progress))
                / parent_transform.scale;
        }
    }
}
