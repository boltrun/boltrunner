use bevy::prelude::*;
use boltrunner_shared::{
    PlayerId, level,
    match_state::MatchState,
    powerups::Pickup,
    protocol::{ChangeMap, LobbyChannel, MapChangeReply},
    weapon::Projectile,
};
use lightyear::prelude::{server::ClientOf, *};

pub struct MapsPlugin;
impl Plugin for MapsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PreUpdate,
            change
                .after(MessageSystems::Receive)
                .before(crate::matches::advance),
        );
    }
}

type MapConnections = (
    Entity,
    Option<&'static mut MessageReceiver<ChangeMap>>,
    &'static mut MessageSender<MapChangeReply>,
    Has<crate::Joined>,
    Option<&'static mut crate::lobby::Member>,
);
type MapEntities = Or<(
    With<PlayerId>,
    With<Projectile>,
    With<Pickup>,
    With<boltrunner_shared::inventory::GroundWeapon>,
    With<boltrunner_shared::weapon::ShockField>,
)>;

fn change(
    mut commands: Commands,
    mut clients: Query<MapConnections, (With<ClientOf>, With<Connected>)>,
    entities: Query<Entity, MapEntities>,
    mut round: ResMut<crate::matches::CurrentMatch>,
    settings: Res<crate::tuning::ServerSettings>,
    mut clock: ResMut<crate::matches::MatchClock>,
    mut history: ResMut<crate::history::PlayerHistory>,
    mut pickups: ResMut<crate::powerups::PickupDirector>,
) {
    let mut selected = None;
    let waiting = round.waiting;
    let host = clients
        .iter()
        .filter_map(|(_, _, _, _, member)| member.map(|m| m.player.id))
        .min();
    for (_, requests, mut replies, joined, member) in &mut clients {
        let Some(mut requests) = requests else {
            continue;
        };
        for request in requests.receive() {
            let error = if waiting && !member.as_ref().is_some_and(|m| Some(m.player.id) == host) {
                Some("Only the lobby host can change the map.".into())
            } else if !waiting && !joined {
                Some("Join the match before changing maps.".into())
            } else if request.revision != round.map_revision || selected.is_some() {
                Some("The map has already changed. Try again after loading.".into())
            } else if request.map == round.map {
                Some("This map is already active.".into())
            } else if !level::MAPS.iter().any(|map| map.id == request.map) {
                Some("Unknown map.".into())
            } else {
                selected = Some(request.map);
                None
            };
            replies.send::<LobbyChannel>(MapChangeReply { error });
        }
    }
    let Some(map) = selected else { return };
    level::select(&map).expect("validated map");
    for entity in &entities {
        commands.entity(entity).despawn();
    }
    for (entity, _, _, _, member) in &mut clients {
        if waiting {
            if let Some(mut member) = member {
                member.player.ready = false;
            }
        } else {
            commands
                .entity(entity)
                .remove::<(crate::Joined, crate::lobby::Member)>();
        }
    }
    *history = default();
    *pickups = default();
    clock.restart(settings.values.rules.match_duration);
    let mode = if waiting && round.mode.available_on(&map) {
        round.mode
    } else {
        default()
    };
    let mut lobby = if waiting {
        std::mem::take(&mut round.lobby)
    } else {
        Vec::new()
    };
    for member in &mut lobby {
        member.ready = false;
    }
    round.0 = MatchState {
        map,
        mode,
        lobby,
        map_revision: round.map_revision + 1,
        number: round.number + u64::from(!waiting),
        remaining_seconds: settings.values.rules.match_duration.ceil() as u32,
        ..default()
    };
    info!(
        "Switched to {} (revision {})",
        round.map, round.map_revision
    );
}
