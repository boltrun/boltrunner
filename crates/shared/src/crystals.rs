use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Clone, Copy)]
pub struct CrystalSpawn {
    pub position: Vec3,
    pub radius: f32,
    pub blast_radius: f32,
    pub damage: f32,
    pub respawn_seconds: f32,
}

#[derive(Component, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Crystal {
    pub slot: u16,
    pub position: Vec3,
    pub radius: f32,
    pub blast_radius: f32,
    pub active: bool,
    pub map_revision: u64,
}
