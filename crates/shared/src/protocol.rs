use bevy::{ecs::entity::MapEntities, math::Curve, prelude::*};
use lightyear::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Component, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PlayerId(pub u64);

#[derive(Component, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PlayerName(pub String);

/// Colors held by server bots remain available to incoming human players.
#[derive(Component, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BotPlayer;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct JoinRequest {
    pub map: String,
    pub map_revision: u64,
    pub nickname: String,
    pub color: u8,
    pub character: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct JoinRejected {
    pub reason: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LobbyAdmitted {
    pub member: u64,
    pub character: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyAction {
    Ready(bool),
    SetMode(crate::match_state::MatchMode),
    Start,
    Leave,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LobbyCommand {
    pub member: u64,
    pub map_revision: u64,
    pub action: LobbyAction,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ChangeMap {
    pub map: String,
    pub revision: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MapChangeReply {
    pub error: Option<String>,
}

pub struct LobbyChannel;

/// Feet position, planar/vertical velocity and body yaw. Presentation never writes this state.
#[derive(Component, Serialize, Deserialize, Clone, Debug, PartialEq, Reflect, Default)]
pub struct PlayerState {
    pub mode: crate::match_state::MatchMode,
    pub tuning: crate::tuning::SimulationTuning,
    pub position: Vec3,
    pub velocity: Vec2,
    pub vertical_velocity: f32,
    pub yaw: f32,
    pub dash: DashState,
    pub jump: JumpState,
    pub zipline: crate::zipline::ZiplineState,
    pub weapon: crate::weapon::WeaponState,
    pub health: crate::health::Health,
    pub speed_ticks: u16,
    pub rapid_fire_ticks: u16,
    pub drone: Option<crate::arsenal::DroneState>,
    pub damage_fraction: f32,
    pub burn_ticks: u16,
    pub burn_dps: f32,
    pub burn_owner: Option<u64>,
    pub grounded: bool,
    pub match_paused: bool,
    pub death: Option<DeathState>,
    /// Map-authored spawn heading and portal rotations relative to raw mouse aim.
    pub view_yaw_offset: f32,
    pub trigger_cooldown: u16,
    pub spawn_index: u8,
    /// Do not interpolate across a teleport or respawn.
    pub relocation: u16,
}

/// Death timing and captured aim rewind together with movement prediction.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct DeathState {
    pub remaining_ticks: u16,
    pub total_ticks: u16,
    pub pitch: f32,
}

/// The extra air jump and consumed press history must rewind with prediction.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct JumpState {
    pub air_jumps_remaining: u8,
    pub last_press: u16,
}

impl Default for JumpState {
    fn default() -> Self {
        Self {
            air_jumps_remaining: crate::tuning::SimulationTuning::default().air_jumps as u8,
            last_press: 0,
        }
    }
}

/// Dash charges, recharge, duration, direction and press history rewind with prediction.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct DashState {
    pub remaining_ticks: u16,
    pub direction: Vec3,
    pub last_press: u16,
    pub charges: u8,
    pub recharge_ticks: u16,
}

impl DashState {
    pub fn new(tuning: crate::tuning::SimulationTuning) -> Self {
        Self {
            charges: tuning.dash_charges as u8,
            remaining_ticks: 0,
            recharge_ticks: 0,
            direction: Vec3::ZERO,
            last_press: 0,
        }
    }
}
impl Default for DashState {
    fn default() -> Self {
        Self::new(crate::tuning::SimulationTuning::default())
    }
}

impl Ease for PlayerState {
    fn interpolating_curve_unbounded(start: Self, end: Self) -> impl Curve<Self> {
        FunctionCurve::new(Interval::UNIT, move |t: f32| {
            let t = t.clamp(0.0, 1.0);
            if start.relocation != end.relocation {
                return end.clone();
            }
            let angle = (end.yaw - start.yaw + std::f32::consts::PI)
                .rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            Self {
                mode: if t >= 1.0 { end.mode } else { start.mode },
                tuning: if t >= 1.0 { end.tuning } else { start.tuning },
                position: start.position.lerp(end.position, t),
                velocity: start.velocity.lerp(end.velocity, t),
                vertical_velocity: start.vertical_velocity
                    + (end.vertical_velocity - start.vertical_velocity) * t,
                yaw: start.yaw + angle * t,
                weapon: if t >= 1.0 { end.weapon } else { start.weapon },
                health: if t >= 1.0 { end.health } else { start.health },
                speed_ticks: if t >= 1.0 {
                    end.speed_ticks
                } else {
                    start.speed_ticks
                },
                rapid_fire_ticks: if t >= 1.0 {
                    end.rapid_fire_ticks
                } else {
                    start.rapid_fire_ticks
                },
                drone: match (start.drone, end.drone) {
                    (Some(a), Some(mut b)) => {
                        b.position = a.position.lerp(b.position, t);
                        Some(b)
                    }
                    _ => {
                        if t >= 1.0 {
                            end.drone
                        } else {
                            start.drone
                        }
                    }
                },
                damage_fraction: end.damage_fraction,
                burn_ticks: end.burn_ticks,
                burn_dps: end.burn_dps,
                burn_owner: end.burn_owner,
                // Discrete resource/timer state must not be blended between snapshots.
                dash: if t >= 1.0 { end.dash } else { start.dash },
                jump: if t >= 1.0 { end.jump } else { start.jump },
                zipline: if t >= 1.0 { end.zipline } else { start.zipline },
                death: if t >= 1.0 { end.death } else { start.death },
                match_paused: if t >= 1.0 {
                    end.match_paused
                } else {
                    start.match_paused
                },
                grounded: if t >= 1.0 {
                    end.grounded
                } else {
                    start.grounded
                },
                view_yaw_offset: if t >= 1.0 {
                    end.view_yaw_offset
                } else {
                    start.view_yaw_offset
                },
                trigger_cooldown: if t >= 1.0 {
                    end.trigger_cooldown
                } else {
                    start.trigger_cooldown
                },
                spawn_index: if t >= 1.0 {
                    end.spawn_index
                } else {
                    start.spawn_index
                },
                relocation: start.relocation,
            }
        })
    }
}

/// Only intent crosses the client-to-server boundary. Quantized aim cannot contain NaN.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, Reflect)]
pub struct PlayerInput {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    /// One jump attempt per physical press; holding or repeating a packet cannot jump again.
    pub jump_press: u16,
    /// One endpoint interaction per physical E press.
    pub interact_press: u16,
    /// Wrapping press counter, sampled each render frame and carried across fixed ticks.
    /// Repeating an input packet must not trigger another dash.
    pub dash_press: u16,
    /// Held left button; fire cadence is enforced by shared simulation.
    pub fire: bool,
    pub fire_press: u16,
    pub reload_press: u16,
    pub alt: bool,
    pub up: bool,
    pub down: bool,
    pub slot: u8,
    pub slot_press: u16,
    pub dev_weapon: crate::arsenal::WeaponKind,
    pub dev_weapon_press: u16,
    pub yaw: u16,
    pub pitch: i16,
}

impl MapEntities for PlayerInput {
    fn map_entities<M: EntityMapper>(&mut self, _mapper: &mut M) {}
}

impl PlayerInput {
    pub const MAX_PITCH: f32 = 1.5;

    pub fn encode_yaw(yaw: f32) -> u16 {
        (yaw.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU * 65536.0) as u16
    }

    pub fn yaw_radians(&self) -> f32 {
        self.yaw as f32 / 65536.0 * std::f32::consts::TAU
    }

    pub fn encode_pitch(pitch: f32) -> i16 {
        (pitch.clamp(-Self::MAX_PITCH, Self::MAX_PITCH) / Self::MAX_PITCH * i16::MAX as f32).round()
            as i16
    }

    pub fn pitch_radians(&self) -> f32 {
        (self.pitch as f32 / i16::MAX as f32).clamp(-1.0, 1.0) * Self::MAX_PITCH
    }
}

pub struct ProtocolPlugin;

impl Plugin for ProtocolPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(input::native::InputPlugin::<PlayerInput> {
            config: input::InputConfig {
                send_interval: crate::TICK_DURATION,
                lag_compensation: true,
                ..default()
            },
        });
        app.add_channel::<LobbyChannel>(ChannelSettings {
            mode: ChannelMode::OrderedReliable(ReliableSettings::default()),
            ..default()
        })
        .add_direction(NetworkDirection::Bidirectional);
        app.register_message::<crate::weapon::ShotImpact>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<ChangeMap>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<MapChangeReply>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<JoinRequest>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<JoinRejected>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<LobbyAdmitted>()
            .add_direction(NetworkDirection::ServerToClient);
        app.register_message::<LobbyCommand>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<crate::characters::ChangeCharacter>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<crate::characters::CharacterReply>()
            .add_direction(NetworkDirection::ServerToClient);
        app.component::<crate::characters::CharacterCatalog>()
            .replicate();
        app.component::<crate::characters::PlayerCharacter>()
            .replicate();
        app.register_message::<crate::tuning::EditRequest>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<crate::tuning::EditReply>()
            .add_direction(NetworkDirection::ServerToClient);
        app.component::<crate::tuning::FeatureSettings>()
            .replicate();
        app.component::<crate::match_state::MatchState>()
            .replicate();
        app.component::<PlayerName>().replicate();
        app.component::<BotPlayer>().replicate();
        app.component::<crate::player_color::PlayerColor>()
            .replicate();
        app.component::<crate::equipment::PlayerEquipment>()
            .replicate();
        app.component::<PlayerId>().replicate();
        app.component::<crate::weapon::Projectile>()
            .replicate()
            .add_linear_interpolation();
        app.component::<crate::powerups::Pickup>().replicate();
        app.component::<crate::inventory::GroundWeapon>()
            .replicate();
        app.component::<crate::weapon::ShockField>().replicate();
        app.component::<crate::crystals::Crystal>().replicate();
        app.component::<PlayerState>()
            .replicate()
            .predict()
            .with_rollback_condition(PlayerState::should_rollback)
            .add_linear_interpolation();
    }
}

impl PlayerState {
    pub fn should_rollback(a: &Self, b: &Self) -> bool {
        if a.position.distance_squared(b.position) > 0.002_f32.powi(2)
            || a.velocity.distance_squared(b.velocity) > 0.01_f32.powi(2)
            || (a.vertical_velocity - b.vertical_velocity).abs() > 0.01
            || (a.yaw - b.yaw).abs() > 0.0001
            || (a.view_yaw_offset - b.view_yaw_offset).abs() > 0.0001
            || a.dash.direction.distance_squared(b.dash.direction) > 0.0001_f32.powi(2)
        {
            return true;
        }
        let mut a = a.clone();
        a.position = b.position;
        a.velocity = b.velocity;
        a.vertical_velocity = b.vertical_velocity;
        a.yaw = b.yaw;
        a.view_yaw_offset = b.view_yaw_offset;
        a.dash.direction = b.dash.direction;
        a != *b
    }
}
