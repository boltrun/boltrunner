use bevy::prelude::*;
use boltrunner_shared::{
    PlayerId, PlayerState,
    match_state::{MatchState, ScoreRow},
    player_color::PlayerColor,
    protocol::PlayerName,
    weapon::Projectile,
};
use lightyear::prelude::*;
use std::time::Duration;

#[derive(Resource, Default, Deref, DerefMut)]
pub struct CurrentMatch(pub MatchState);

#[derive(Resource)]
pub struct MatchClock {
    pub remaining: Duration,
    feed_fraction: Duration,
    phase_duration: Duration,
}
impl MatchClock {
    pub fn restart(&mut self, seconds: f32) {
        self.remaining = Duration::from_secs_f32(seconds);
        self.phase_duration = self.remaining;
        self.feed_fraction = Duration::ZERO;
    }
}
impl Default for MatchClock {
    fn default() -> Self {
        Self {
            remaining: Duration::from_secs_f32(
                boltrunner_shared::tuning::MatchTuning::default().match_duration,
            ),
            feed_fraction: Duration::ZERO,
            phase_duration: Duration::from_secs_f32(
                boltrunner_shared::tuning::MatchTuning::default().match_duration,
            ),
        }
    }
}

pub fn setup(mut commands: Commands) {
    commands.spawn((
        MatchState::default(),
        Replicate::to_clients(NetworkTarget::All),
    ));
}

// This runs before fixed simulation, so shots at/after the deadline cannot score.
pub fn advance(
    time: Res<Time<Real>>,
    mut clock: ResMut<MatchClock>,
    mut round: ResMut<CurrentMatch>,
    settings: Res<crate::tuning::ServerSettings>,
    mut players: Query<(&PlayerId, &PlayerName, &PlayerColor, &mut PlayerState)>,
    bolts: Query<Entity, With<Projectile>>,
    mut commands: Commands,
) {
    let rules = settings.values.rules;
    let active_duration = Duration::from_secs_f32(rules.match_duration);
    if round.waiting {
        let seconds = active_duration.as_secs_f64().ceil() as u32;
        if round.remaining_seconds != seconds {
            round.remaining_seconds = seconds;
        }
        return;
    }
    let results_duration = Duration::from_secs_f32(rules.results_duration);
    let desired = if round.results {
        results_duration
    } else {
        active_duration
    };
    if desired != clock.phase_duration {
        let elapsed = clock.phase_duration.saturating_sub(clock.remaining);
        clock.remaining = desired.saturating_sub(elapsed);
        clock.phase_duration = desired;
    }
    round.trim_feed(rules);
    // Expire transient events on server time, including during results/empty sessions.
    clock.feed_fraction += time.delta();
    let seconds = clock.feed_fraction.as_secs();
    clock.feed_fraction -= Duration::from_secs(seconds);
    if seconds > 0 && !round.kill_feed.is_empty() {
        for entry in &mut round.kill_feed {
            entry.remaining_seconds = entry
                .remaining_seconds
                .saturating_sub(seconds.min(u32::MAX as u64) as u32);
        }
        round.kill_feed.retain(|entry| entry.remaining_seconds > 0);
    }
    if time.delta() >= clock.remaining {
        if round.results {
            round.number += 1;
            round.waiting = true;
            round.results = false;
            round.rows.clear();
            round.kill_feed.clear();
            round.remaining_seconds = active_duration.as_secs_f64().ceil() as u32;
            return;
        }
        round.results = true;
        clock.restart(rules.results_duration);
        for entity in &bolts {
            commands.entity(entity).despawn();
        }
        info!("Match {} finished", round.number);
    } else {
        clock.remaining -= time.delta();
    }
    let seconds = clock.remaining.as_secs_f64().ceil() as u32;
    if round.remaining_seconds != seconds {
        round.remaining_seconds = seconds;
    }
    let tuning = round.mode.simulation(settings.values.simulation);
    for (id, name, color, mut player) in &mut players {
        player.tuning = tuning;
        if player.match_paused != round.results {
            player.match_paused = round.results;
        }
        if !round.results && !round.rows.iter().any(|r| r.id == id.0) {
            round.rows.push(ScoreRow {
                id: id.0,
                nickname: name.0.clone(),
                color: *color,
                kills: 0,
                deaths: 0,
                connected: true,
            });
        }
    }
    // Keep departed participants' scores until the round ends.
    let changed = round
        .rows
        .iter()
        .any(|row| row.connected != players.iter().any(|(id, _, _, _)| id.0 == row.id));
    if changed {
        for row in &mut round.rows {
            row.connected = players.iter().any(|(id, _, _, _)| id.0 == row.id);
        }
    }
}

pub fn publish(round: Res<CurrentMatch>, mut snapshot: Single<&mut MatchState>) {
    if **snapshot != round.0 {
        **snapshot = round.0.clone();
    }
}
