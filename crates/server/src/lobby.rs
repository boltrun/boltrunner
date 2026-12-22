use bevy::prelude::*;
use boltrunner_shared::{
    PlayerId,
    inventory::GroundWeapon,
    match_state::{LobbyPlayer, MatchMode},
    player_color::{PALETTE, PlayerColor},
    powerups::Pickup,
    protocol::{JoinRejected, JoinRequest, LobbyAction, LobbyAdmitted, LobbyChannel, LobbyCommand},
    weapon::{Projectile, ShockField},
};
use lightyear::prelude::{server::ClientOf, *};
use rand::seq::IndexedRandom;

use crate::{
    Joined,
    matches::{CurrentMatch, MatchClock},
    tuning::ServerSettings,
};

#[derive(Component)]
pub(crate) struct Member {
    pub player: LobbyPlayer,
    pub character: String,
    pub in_match: bool,
}

#[derive(Resource, Default)]
struct RoundRequests {
    start: Vec<u64>,
    mode: Vec<(u64, MatchMode)>,
}

pub(crate) struct LobbyPlugin;
impl Plugin for LobbyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RoundRequests>()
            .add_systems(PreUpdate, return_to_lobby.after(crate::matches::advance))
            .add_systems(
                Update,
                (receive, admit, start, crate::spawn_players).chain(),
            )
            .add_systems(PostUpdate, publish.before(crate::matches::publish));
    }
}

type ConnectedClient = (With<ClientOf>, With<Connected>);

fn admit(
    mut clients: Query<
        (
            Entity,
            &mut MessageReceiver<JoinRequest>,
            &mut MessageSender<JoinRejected>,
            &mut MessageSender<LobbyAdmitted>,
            Has<Member>,
        ),
        ConnectedClient,
    >,
    members: Query<&Member, ConnectedClient>,
    round: Res<CurrentMatch>,
    catalog: Res<crate::characters::ServerCatalog>,
    mut sequence: Local<u64>,
    mut commands: Commands,
) {
    let mut occupied = [false; PALETTE.len()];
    for member in &members {
        occupied[member.player.color.0 as usize] = true;
    }
    for (entity, mut requests, mut rejected, mut admitted, already_joined) in &mut clients {
        let mut joined = already_joined;
        for request in requests.receive() {
            if joined {
                continue;
            }
            match validate(&request, &round, &catalog, &occupied) {
                Ok((nickname, color)) => {
                    let id = *sequence;
                    *sequence += 1;
                    occupied[color.0 as usize] = true;
                    let character = request.character.unwrap_or_else(|| {
                        catalog
                            .characters
                            .choose(&mut rand::rng())
                            .map(|entry| entry.id.clone())
                            .unwrap_or_default()
                    });
                    commands.entity(entity).insert(Member {
                        player: LobbyPlayer {
                            id,
                            nickname,
                            color,
                            ready: false,
                        },
                        character: character.clone(),
                        in_match: false,
                    });
                    admitted.send::<LobbyChannel>(LobbyAdmitted {
                        member: id,
                        character,
                    });
                    joined = true;
                }
                Err(reason) => {
                    rejected.send::<LobbyChannel>(JoinRejected {
                        reason: reason.into(),
                    });
                }
            }
        }
    }
}

fn validate(
    request: &JoinRequest,
    round: &CurrentMatch,
    catalog: &crate::characters::ServerCatalog,
    occupied: &[bool; PALETTE.len()],
) -> Result<(String, PlayerColor), &'static str> {
    if request.map != round.map || request.map_revision != round.map_revision {
        return Err("The map changed. Try joining again.");
    }
    if request
        .character
        .as_deref()
        .is_some_and(|id| !catalog.accepts(id))
    {
        return Err("Choose an available character.");
    }
    let nickname = boltrunner_shared::nickname::validate(&request.nickname)?;
    let color = PlayerColor::new(request.color).ok_or("Choose a valid color.")?;
    if occupied.iter().all(|used| *used) {
        return Err("The lobby is full.");
    }
    if occupied[color.0 as usize] {
        return Err("This color is taken. Choose another.");
    }
    Ok((nickname, color))
}

fn receive(
    mut clients: Query<(Entity, &mut Member, &mut MessageReceiver<LobbyCommand>), ConnectedClient>,
    round: Res<CurrentMatch>,
    mut requests: ResMut<RoundRequests>,
    mut commands: Commands,
) {
    for (entity, mut member, mut messages) in &mut clients {
        for message in messages.receive() {
            if message.member != member.player.id || member.in_match {
                continue;
            }
            if message.map_revision != round.map_revision && message.action != LobbyAction::Leave {
                continue;
            }
            match message.action {
                LobbyAction::Ready(ready) if round.waiting => member.player.ready = ready,
                LobbyAction::Start if round.waiting => requests.start.push(member.player.id),
                LobbyAction::SetMode(mode) if round.waiting => {
                    requests.mode.push((member.player.id, mode))
                }
                LobbyAction::Ready(_) | LobbyAction::Start | LobbyAction::SetMode(_) => (),
                LobbyAction::Leave => {
                    commands.entity(entity).remove::<Member>();
                    break;
                }
            }
        }
    }
}

fn start(
    mut requests: ResMut<RoundRequests>,
    mut members: Query<&mut Member, ConnectedClient>,
    mut round: ResMut<CurrentMatch>,
    mut clock: ResMut<MatchClock>,
    settings: Res<ServerSettings>,
) {
    if requests.start.is_empty() && requests.mode.is_empty() {
        return;
    }
    let host = members.iter().map(|member| member.player.id).min();
    let host_requested = host.is_some_and(|id| requests.start.contains(&id));
    let mode = requests
        .mode
        .iter()
        .rev()
        .find(|(member, mode)| Some(*member) == host && mode.available_on(&round.map))
        .map(|(_, mode)| *mode);
    requests.start.clear();
    requests.mode.clear();
    if round.waiting
        && let Some(mode) = mode
        && mode != round.mode
    {
        round.mode = mode;
        for mut member in &mut members {
            member.player.ready = false;
        }
        return;
    }
    if !round.waiting || !host_requested || members.iter().any(|member| !member.player.ready) {
        return;
    }
    for mut member in &mut members {
        member.in_match = true;
    }
    let duration = settings.values.rules.match_duration;
    clock.restart(duration);
    round.waiting = false;
    round.remaining_seconds = duration.ceil() as u32;
    info!("Match {} started ({})", round.number, round.mode.name());
}

type MatchEntities = Or<(
    With<PlayerId>,
    With<Projectile>,
    With<ShockField>,
    With<Pickup>,
    With<GroundWeapon>,
)>;

fn return_to_lobby(
    mut commands: Commands,
    mut round: ResMut<CurrentMatch>,
    mut members: Query<(Entity, &mut Member), ConnectedClient>,
    entities: Query<Entity, MatchEntities>,
    mut history: ResMut<crate::history::PlayerHistory>,
    mut pickups: ResMut<crate::powerups::PickupDirector>,
    mut was_running: Local<bool>,
) {
    let has_participants = members.iter().any(|(_, member)| member.in_match);
    let abandoned = !round.waiting && !has_participants;
    let returned = round.waiting && *was_running;
    *was_running = !round.waiting && !abandoned;
    if !abandoned && !returned {
        return;
    }
    if abandoned {
        round.waiting = true;
        round.results = false;
        round.number += 1;
        round.rows.clear();
        round.kill_feed.clear();
    }
    for entity in &entities {
        commands.entity(entity).try_despawn();
    }
    for (entity, mut member) in &mut members {
        member.in_match = false;
        member.player.ready = false;
        commands.entity(entity).remove::<Joined>();
    }
    *history = default();
    *pickups = default();
}

fn publish(members: Query<&Member, ConnectedClient>, mut round: ResMut<CurrentMatch>) {
    let mut lobby: Vec<_> = members.iter().map(|member| member.player.clone()).collect();
    lobby.sort_unstable_by_key(|member| member.id);
    if round.lobby != lobby {
        round.lobby = lobby;
    }
}
