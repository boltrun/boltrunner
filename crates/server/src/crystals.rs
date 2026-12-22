use bevy::prelude::*;
use boltrunner_shared::{crystals::Crystal, level, match_state::MatchMode};
use lightyear::prelude::*;

use crate::matches::CurrentMatch;

#[derive(Component, Default, Deref, DerefMut)]
pub struct RespawnTicks(pub u16);

pub fn maintain(
    mut commands: Commands,
    round: Res<CurrentMatch>,
    mut crystals: Query<(Entity, &mut Crystal, &mut RespawnTicks)>,
    mut active_map: Local<Option<(u64, u64)>>,
) {
    let identity = (!round.waiting && !round.results && round.mode == MatchMode::Deathmatch)
        .then_some((round.map_revision, round.number));
    if *active_map != identity {
        for (entity, ..) in &mut crystals {
            commands.entity(entity).despawn();
        }
        if identity.is_some() {
            for (slot, spawn) in level::data().crystals.iter().enumerate() {
                commands.spawn((
                    Crystal {
                        slot: slot as u16,
                        position: spawn.position,
                        radius: spawn.radius,
                        blast_radius: spawn.blast_radius,
                        active: true,
                        map_revision: round.map_revision,
                    },
                    RespawnTicks::default(),
                    Replicate::to_clients(NetworkTarget::All),
                ));
            }
        }
        *active_map = identity;
        return;
    }
    for (_, mut crystal, mut ticks) in &mut crystals {
        if !crystal.active {
            **ticks = ticks.saturating_sub(1);
            if **ticks == 0 {
                crystal.active = true;
            }
        }
    }
}
