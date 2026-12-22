mod arsenal;
mod bot_equipment;
mod bot_movement;
mod bots;
mod build_check;
mod characters;
mod combat;
mod crystals;
mod equipment;
mod history;
mod inventory;
mod loading;
mod lobby;
mod maps;
mod matches;
mod powerups;
mod tuning;

use bevy::{app::ScheduleRunnerPlugin, prelude::*};
use boltrunner_shared::{
    PlayerId, PlayerInput, PlayerState, ProtocolPlugin, SEND_INTERVAL, TICK_DURATION, TICK_HZ,
    arena, movement, protocol::PlayerName, weapon::Projectile,
};
use lightyear::prelude::{input::native::ActionState, server::*, *};
use std::{net::SocketAddr, time::Duration};

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--print-build") {
        println!("{}", boltrunner_shared::SIMULATION_BUILD);
        return;
    }
    let map = std::env::var("BOLTRUNNER_MAP")
        .unwrap_or_else(|_| boltrunner_shared::level::active().id.into());
    if let Err(error) = boltrunner_shared::level::select(&map) {
        eprintln!(
            "{error}. Available maps: {}",
            boltrunner_shared::level::MAPS
                .iter()
                .map(|m| m.id)
                .collect::<Vec<_>>()
                .join(", ")
        );
        std::process::exit(2);
    }
    let address: SocketAddr = std::env::var("BOLTRUNNER_BIND")
        .unwrap_or_else(|_| "0.0.0.0:5000".into())
        .parse()
        .expect("BOLTRUNNER_BIND must be an IP:port");
    App::new()
        .add_plugins((
            MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(Duration::from_millis(2))),
            bevy::state::app::StatesPlugin,
            bevy::log::LogPlugin::default(),
        ))
        .add_plugins(ServerPlugins {
            tick_duration: TICK_DURATION,
        })
        .add_plugins(ProtocolPlugin)
        .insert_resource(ReplicationMetadata::new(SEND_INTERVAL))
        .add_plugins(equipment::EquipmentPlugin)
        .add_plugins(tuning::TuningPlugin)
        .add_plugins(characters::CharactersPlugin)
        .add_plugins(loading::LoadingPlugin)
        .add_plugins(maps::MapsPlugin)
        .add_plugins(bots::BotsPlugin)
        .add_plugins(bot_equipment::BotEquipmentPlugin)
        .insert_resource(BindAddress(address))
        .init_resource::<matches::CurrentMatch>()
        .init_resource::<matches::MatchClock>()
        .init_resource::<history::PlayerHistory>()
        .init_resource::<powerups::PickupDirector>()
        .add_systems(Startup, (start, matches::setup))
        .add_systems(PreUpdate, matches::advance.after(tuning::edit))
        .add_observer(configure_link)
        .add_plugins(lobby::LobbyPlugin)
        .add_observer(log_disconnect)
        .add_systems(
            FixedUpdate,
            (
                history::capture_before,
                inventory::collect,
                simulate,
                history::capture_after,
                powerups::collect,
                powerups::manage,
                crystals::maintain,
                arsenal::resolve_shots,
                arsenal::advance_projectiles,
                arsenal::advance_effects,
                arsenal::advance_fields,
                inventory::settle,
            )
                .chain(),
        )
        .add_systems(
            PostUpdate,
            (matches::publish, arsenal::publish_equipment).before(ReplicationSystems::Send),
        )
        .add_systems(
            PostUpdate,
            combat::publish_projectiles.before(ReplicationSystems::Send),
        )
        .run();
}

#[derive(Resource)]
struct BindAddress(SocketAddr);

fn start(mut commands: Commands, address: Res<BindAddress>) {
    loading::prepare_world(&mut commands);
    let config = lightyear::websocket::server::ServerConfig::builder()
        .with_bind_address(address.0)
        .with_no_encryption()
        .with_handshake_handler(build_check::handshake());
    let entity = commands
        .spawn((
            RawServer,
            LocalAddr(address.0),
            WebSocketServerIo { config },
        ))
        .id();
    info!(
        "Loading game [3/4, 75%]: opening WebSocket listener at {}",
        address.0
    );
    commands.trigger(Start { entity });
    info!(
        "Boltrunner: ws://{} ({TICK_HZ:.0} Hz simulation, {TICK_HZ:.0} Hz snapshots)",
        address.0
    );
    info!("Simulation build: {}", boltrunner_shared::SIMULATION_BUILD);
}

fn configure_link(event: On<Add, LinkOf>, mut commands: Commands) {
    commands.entity(event.entity).insert(ReplicationSender);
}

#[derive(Component)]
struct Joined;

fn spawn_players(
    links: Query<
        (Entity, &RemoteId, &lobby::Member),
        (With<ClientOf>, With<Connected>, Without<Joined>),
    >,
    players: Query<&PlayerState>,
    round: Res<crate::matches::CurrentMatch>,
    settings: Res<crate::tuning::ServerSettings>,
    mut commands: Commands,
) {
    if round.waiting {
        return;
    }
    let tuning = round.mode.simulation(settings.values.simulation);
    let mut occupied: Vec<_> = players.iter().map(|state| state.position).collect();
    for (entity, remote, member) in &links {
        if !member.in_match {
            continue;
        }
        let color = member.player.color;
        let name = &member.player.nickname;
        let spawn_index = arena::choose_spawn(
            rand::random::<u32>() as usize,
            &occupied,
            tuning.spawn_separation,
        );
        let spawn = arena::spawn(spawn_index, tuning);
        let position = spawn.position;
        occupied.push(position);
        let id = rand::random::<u64>();
        commands.spawn((
            PlayerId(id),
            PlayerName(name.clone()),
            boltrunner_shared::equipment::PlayerEquipment::default(),
            boltrunner_shared::characters::PlayerCharacter(member.character.clone()),
            color,
            PlayerState {
                mode: round.mode,
                tuning,
                health: boltrunner_shared::health::Health(tuning.max_health as u16),
                jump: boltrunner_shared::protocol::JumpState {
                    air_jumps_remaining: tuning.air_jumps as u8,
                    ..default()
                },
                dash: boltrunner_shared::protocol::DashState::new(tuning),
                weapon: boltrunner_shared::weapon::WeaponState::new(tuning),
                position,
                yaw: spawn.yaw,
                view_yaw_offset: spawn.yaw,
                spawn_index: spawn_index as u8,
                grounded: true,
                match_paused: round.results,
                ..default()
            },
            Replicate::to_clients(NetworkTarget::All),
            PredictionTarget::to_clients(NetworkTarget::Single(remote.0)),
            InterpolationTarget::to_clients(NetworkTarget::AllExceptSingle(remote.0)),
            ControlledBy {
                owner: entity,
                lifetime: Default::default(),
            },
        ));
        commands.entity(entity).insert(Joined);
        info!(
            "Player {id:016x} ({name}) joined at {position} ({:?})",
            remote.0
        );
    }
}

fn simulate(
    mut commands: Commands,
    mut round: ResMut<crate::matches::CurrentMatch>,
    settings: Res<crate::tuning::ServerSettings>,
    mut players: Query<(
        &PlayerId,
        &mut PlayerState,
        &ActionState<PlayerInput>,
        Option<&ControlledBy>,
        Option<&mut bots::Brain>,
    )>,
    links: Query<(
        &PingManager,
        Option<&lightyear::interpolation::plugin::InterpolationDelay>,
    )>,
) {
    let tuning = round.mode.simulation(settings.values.simulation);
    for (id, mut state, input, control, bot) in &mut players {
        // The settings snapshot rewinds with PlayerState on predicted clients.
        state.tuning = tuning;
        let was_alive = state.death.is_none();
        let previous_shot = state.weapon.shot;
        if let Some(mut brain) = bot {
            brain.advance(&mut state, &input.0);
        } else {
            movement::step(&mut state, &input.0);
        }
        if was_alive && state.death.is_some() {
            round.record_death(id.0, None, settings.values.rules);
        }
        if state.weapon.shot != previous_shot {
            let lag = links
                .get(control.map_or(Entity::PLACEHOLDER, |c| c.owner))
                .ok()
                .map_or(0.0, |(ping, delay)| history::validated_delay(ping, delay));
            let mut shot_state = state.clone();
            shot_state.weapon.selected = state.weapon.last_shot_kind;
            shot_state.weapon.charge_ticks = state.weapon.last_shot_charge;
            if shot_state.weapon.selected.is_projectile() {
                for bolt in Projectile::volley(id.0, &shot_state, &input.0) {
                    commands.spawn((bolt, history::ProjectileLag(lag)));
                }
            } else if shot_state.weapon.selected != boltrunner_shared::arsenal::WeaponKind::Drone {
                commands.spawn(arsenal::ShotRequest {
                    bolt: Projectile::from_shot(id.0, &shot_state, &input.0),
                    tuning: state.tuning,
                    lag,
                });
            }
        }
    }
}

fn log_disconnect(event: On<Add, Disconnected>, links: Query<&RemoteId, With<ClientOf>>) {
    if let Ok(remote) = links.get(event.entity) {
        info!("Player disconnected: {:?}", remote.0);
    }
}
