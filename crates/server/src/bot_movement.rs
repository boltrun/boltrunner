use bevy::prelude::*;
use boltrunner_shared::{PlayerInput, PlayerState, TICK_DURATION, level, tuning::SimulationTuning};

pub(crate) struct Footing {
    position: Vec3,
    relocation: u16,
    trigger_cooldown: u16,
}

pub(crate) enum FootingResult {
    Released,
    Tracking,
    Stopped,
}

impl Footing {
    pub(crate) fn capture(state: &PlayerState, input: &PlayerInput) -> Option<Self> {
        (state.grounded
            && !state.match_paused
            && state.death.is_none()
            && state.dash.remaining_ticks == 0
            && input.dash_press == state.dash.last_press
            && input.jump_press == state.jump.last_press
            && state.zipline.ride.is_none())
        .then_some(Self {
            position: state.position,
            relocation: state.relocation,
            trigger_cooldown: state.trigger_cooldown,
        })
    }

    pub(crate) fn observe(&mut self, state: &mut PlayerState) -> FootingResult {
        if state.grounded
            || state.death.is_some()
            || state.vertical_velocity > 0.0
            || state.relocation != self.relocation
            || state.trigger_cooldown > self.trigger_cooldown.saturating_sub(1)
            || state.zipline.ride.is_some()
        {
            return FootingResult::Released;
        }
        let world = level::world().character(state.tuning);
        let probe = state.position + Vec3::Y * 0.08;
        if world
            .ground(probe, 0.08 + state.tuning.step_height.max(0.65))
            .is_some_and(|floor| safe_floor(floor, state.tuning))
        {
            self.trigger_cooldown = state.trigger_cooldown;
            return FootingResult::Tracking;
        }
        // Reject the unsupported part of this walking step before replication.
        state.position = self.position;
        state.velocity = Vec2::ZERO;
        state.vertical_velocity = 0.0;
        state.grounded = true;
        FootingResult::Stopped
    }
}

pub(crate) fn limit_evasion(state: &PlayerState, input: &mut PlayerInput) -> bool {
    let jump = input.jump_press != state.jump.last_press;
    let dash = input.dash_press != state.dash.last_press;
    if !jump && !dash {
        return false;
    }
    let tuning = state.tuning;
    let (sin, cos) = (input.yaw_radians() + state.view_yaw_offset).sin_cos();
    let axes = Vec2::new(
        (i32::from(input.right) - i32::from(input.left)) as f32,
        (i32::from(input.forward) - i32::from(input.backward)) as f32,
    );
    let mut direction =
        (Vec2::new(cos, -sin) * axes.x + Vec2::new(-sin, -cos) * axes.y).normalize_or_zero();
    if direction == Vec2::ZERO {
        direction = if dash {
            Vec2::new(-sin, -cos)
        } else {
            state.velocity.normalize_or_zero()
        };
    }
    let speed_multiplier = if state.speed_ticks > 0 {
        tuning.speed_multiplier
    } else {
        1.0
    };
    let speed = state
        .velocity
        .length()
        .max(tuning.walk_speed * speed_multiplier);
    let flight = if dash {
        tuning.dash_speed * tuning.dash_time
            + tuning.dash_speed.powi(2) / (2.0 * tuning.braking.max(0.01))
    } else {
        speed * (2.0 * tuning.jump_speed / tuning.gravity.max(0.01) + TICK_DURATION.as_secs_f32())
    };
    let distance = flight + tuning.player_radius;
    let coast = state.velocity.length_squared() / (2.0 * tuning.braking.max(0.01));
    if !state.grounded
        || !supported_evasion(state, direction, distance)
        || (jump
            && coast > 0.1
            && !supported_evasion(
                state,
                state.velocity.normalize_or_zero(),
                coast + tuning.player_radius,
            ))
    {
        input.jump_press = state.jump.last_press;
        input.dash_press = state.dash.last_press;
        return false;
    }
    true
}

fn supported_evasion(state: &PlayerState, direction: Vec2, distance: f32) -> bool {
    if direction == Vec2::ZERO {
        return true;
    }
    // Sample the whole takeoff and landing corridor. Extreme tuning values
    // skip evasion rather than turning a single bot decision into a long sweep.
    let samples = (distance / 0.5).ceil() as usize;
    if samples == 0 || samples > 40 {
        return false;
    }
    let world = level::world().character(state.tuning);
    let delta = Vec3::new(direction.x, 0.0, direction.y) * distance;
    let rise = state.tuning.step_height.max(0.3);
    let mut height = state.position.y;
    for sample in 1..=samples {
        let mut probe = state.position + delta * (sample as f32 / samples as f32);
        probe.y = height + rise + 0.06;
        let Some(floor) = world.ground(probe, 2.0 * rise + 0.12) else {
            return false;
        };
        if !safe_floor(floor, state.tuning) {
            return false;
        }
        height = floor.y;
    }
    true
}

pub(crate) fn safe_floor(floor: Vec3, tuning: SimulationTuning) -> bool {
    floor.y > tuning.kill_plane_height + 1.0
        && !level::data().triggers.iter().any(|trigger| {
            trigger.kind == level::TriggerKind::Hurt && trigger.touches(floor, &tuning)
        })
}
