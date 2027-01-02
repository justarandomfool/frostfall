use crate::{noise, world};
use macroquad::prelude::*;
use std::collections::HashSet;

pub const GOAL: u32 = 12;
pub const CAMP_X: f32 = 2.0;
pub const CAMP_Z: f32 = -28.0;
const SECONDS_PER_WOOD: f32 = 20.0;

pub fn camp_position() -> Vec3 {
    vec3(CAMP_X, world::ground_height(CAMP_X, CAMP_Z), CAMP_Z)
}
const GRID: f32 = 6.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ground(i32, i32),
    Tree(u32, u32),
    Campfire,
}

#[derive(Clone, Copy)]
pub struct Target {
    pub kind: Kind,
    pub pos: Vec2,
}

impl Target {
    pub fn duration(self) -> f32 {
        match self.kind {
            Kind::Ground(..) => 0.18,
            Kind::Tree(..) => 1.25,
            Kind::Campfire => 0.45,
        }
    }
}

fn ground_position(ix: i32, iz: i32, seed: u32) -> Option<Vec2> {
    if (ix, iz) == (-1, -5) {
        return Some(vec2(world::SPAWN_X + 1.0, world::SPAWN_Z - 3.0));
    }
    if noise::hash2(ix, iz, seed ^ 0x4271) > 0.48 {
        return None;
    }
    let x = (ix as f32 + 0.15 + 0.7 * noise::hash2(ix, iz, seed ^ 0x913)) * GRID;
    let z = (iz as f32 + 0.15 + 0.7 * noise::hash2(ix, iz, seed ^ 0x654)) * GRID;
    if world::on_ice(x, z) || world::on_mire_water(x, z) {
        return None;
    }
    // Never in the campfire ring, so a pile can't spawn inside the flames.
    let cdx = x - CAMP_X;
    let cdz = z - CAMP_Z;
    if cdx * cdx + cdz * cdz < 3.2 * 3.2 {
        return None;
    }
    // Piles also keep clear of the cabin, trees and boulders (checked against
    // the streamed colliders in `ground_near`).
    Some(vec2(x, z))
}

pub struct State {
    pub count: u32,
    pub delivered: u32,
    pub fuel: f32,
    pub target: Option<Target>,
    pub progress: f32,
    collected: HashSet<(i32, i32)>,
}

impl State {
    pub fn new() -> Self {
        Self {
            count: 0,
            delivered: 0,
            fuel: 0.0,
            target: None,
            progress: 0.0,
            collected: HashSet::new(),
        }
    }

    pub fn burn(&mut self, dt: f32) {
        self.fuel = (self.fuel - dt.max(0.0)).max(0.0);
    }

    pub fn deposit(&mut self) -> u32 {
        let amount = self.count;
        self.count = 0;
        self.delivered = self.delivered.saturating_add(amount);
        self.fuel += amount as f32 * SECONDS_PER_WOOD;
        amount
    }

    pub fn fire_power(&self) -> f32 {
        (self.fuel / 12.0).clamp(0.0, 1.0)
    }

    pub fn ground_near(
        &self,
        p: Vec3,
        seed: u32,
        radius: f32,
        colliders: &[world::Collider],
    ) -> Vec<((i32, i32), Vec2)> {
        let mut result = Vec::new();
        let cx = (p.x / GRID).floor() as i32;
        let cz = (p.z / GRID).floor() as i32;
        let n = (radius / GRID).ceil() as i32 + 1;
        for iz in cz - n..=cz + n {
            for ix in cx - n..=cx + n {
                if self.collected.contains(&(ix, iz)) {
                    continue;
                }
                if let Some(pos) = ground_position(ix, iz, seed)
                    && pos.distance_squared(vec2(p.x, p.z)) <= radius * radius
                {
                    let blocked = colliders.iter().any(|c| {
                        let dx = pos.x - c.x;
                        let dz = pos.y - c.z;
                        let clear = c.r + 0.45;
                        dx * dx + dz * dz < clear * clear
                    });
                    if !blocked {
                        result.push(((ix, iz), pos));
                    }
                }
            }
        }
        result
    }

    pub fn update(
        &mut self,
        w: &world::World,
        p: Vec3,
        forward: Vec3,
        held: bool,
        dt: f32,
    ) -> Option<Target> {
        let origin = vec2(p.x, p.z);
        let dir = vec2(forward.x, forward.z).normalize_or_zero();
        let mut best: Option<Target> = None;
        let mut score = f32::MAX;
        let mut consider = |t: Target, range: f32| {
            let delta = t.pos - origin;
            let dist = delta.length();
            let facing = if dist < 0.5 {
                1.0
            } else {
                delta.dot(dir) / dist
            };
            if dist <= range && facing > 0.50 {
                let s = dist + (1.0 - facing) * 2.0;
                if s < score {
                    score = s;
                    best = Some(t);
                }
            }
        };
        let camp = camp_position();
        consider(
            Target {
                kind: Kind::Campfire,
                pos: vec2(camp.x, camp.z),
            },
            2.4,
        );
        for ((x, z), pos) in self.ground_near(p, w.seed, 2.5, &w.colliders) {
            consider(
                Target {
                    kind: Kind::Ground(x, z),
                    pos,
                },
                2.5,
            );
        }
        for pos in w.nearby_trees(p) {
            consider(
                Target {
                    kind: Kind::Tree(pos.x.to_bits(), pos.y.to_bits()),
                    pos,
                },
                3.3,
            );
        }
        if self.target.map(|t| t.kind) != best.map(|t| t.kind) || !held {
            self.progress = 0.0;
        }
        self.target = best;
        if let Some(t) = best
            && held
        {
            if t.kind == Kind::Campfire && self.count == 0 {
                self.progress = 0.0;
                return None;
            }
            self.progress += dt;
            if self.progress >= t.duration() {
                if let Kind::Ground(x, z) = t.kind {
                    self.collected.insert((x, z));
                }
                self.progress = 0.0;
                self.target = None;
                return Some(t);
            }
        }
        None
    }

    pub fn reset_interaction(&mut self) {
        self.target = None;
        self.progress = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fire_consumes_fuel_and_can_be_relit() {
        let mut state = State::new();
        assert_eq!(state.fire_power(), 0.0);
        state.count = 2;
        assert_eq!(state.deposit(), 2);
        assert_eq!(state.delivered, 2);
        state.burn(41.0);
        assert_eq!(state.fire_power(), 0.0);
        state.count = 1;
        state.deposit();
        assert!(state.fire_power() > 0.0);
        assert_eq!(state.delivered, 3);
    }
    #[test]
    fn ground_is_deterministic_and_spawn_has_wood() {
        assert_eq!(ground_position(-1, -5, 42), ground_position(-1, -5, 17));
        assert_eq!(ground_position(4, -7, 42), ground_position(4, -7, 42));
        let mut state = State::new();
        let p = vec3(world::SPAWN_X, 0.0, world::SPAWN_Z);
        assert!(
            state
                .ground_near(p, 42, 5.0, &[])
                .iter()
                .any(|(key, _)| *key == (-1, -5))
        );
        state.collected.insert((-1, -5));
        assert!(
            !state
                .ground_near(p, 42, 5.0, &[])
                .iter()
                .any(|(key, _)| *key == (-1, -5))
        );
    }
    #[test]
    fn collect_deposit_and_chop_loop() {
        let mut w = world::World::build(20_261_230);
        let mut state = State::new();
        let dt = 1.0 / 60.0;
        let hold = |state: &mut State, w: &world::World, p: Vec3, fwd: Vec3| -> Option<Target> {
            for _ in 0..90 {
                if let Some(t) = state.update(w, p, fwd, true, dt) {
                    return Some(t);
                }
            }
            None
        };

        // 1. Collect the pile laid just ahead of the spawn.
        let spawn = vec3(world::SPAWN_X, 0.0, world::SPAWN_Z);
        let pile = vec2(world::SPAWN_X + 1.0, world::SPAWN_Z - 3.0);
        let to_spawn = (vec2(spawn.x, spawn.z) - pile).normalize();
        let stand = pile + to_spawn * 1.5;
        let p = vec3(stand.x, world::ground_height(stand.x, stand.y), stand.y);
        let to = -to_spawn;
        let t = hold(&mut state, &w, p, vec3(to.x, 0.0, to.y)).expect("spawn pile is collectable");
        assert!(matches!(t.kind, Kind::Ground(-1, -5)));
        state.count += 1;
        // It cannot be collected twice.
        assert!(hold(&mut state, &w, p, vec3(to.x, 0.0, to.y)).is_none());

        // 2. Deposit at the campfire from the nearest walkable ring outside
        //    the stones (collider radius 1.02 + player radius 0.36).
        let out = (vec2(stand.x, stand.y) - vec2(CAMP_X, CAMP_Z)).normalize();
        let stand = vec2(CAMP_X, CAMP_Z) + out * 1.55;
        let sp = vec3(stand.x, world::ground_height(stand.x, stand.y), stand.y);
        let t = hold(&mut state, &w, sp, vec3(-out.x, 0.0, -out.y)).expect("campfire reachable");
        assert!(matches!(t.kind, Kind::Campfire));
        assert_eq!(state.deposit(), 1);
        assert!(state.fire_power() > 0.9);

        // 3. Chop a tree: stand 2.4 m from its trunk, facing it.
        let (tx, tz) = w
            .tiles
            .values()
            .flat_map(|tile| tile.regions.iter())
            .find_map(|r| r.trees.first().map(|t| (t.x, t.z)))
            .expect("some tree exists");
        let tree = vec2(tx, tz);
        let from = vec2(0.0, 1.0);
        let sp = vec3(tx + from.x * 2.4, 0.0, tz + from.y * 2.4);
        // Clear competing ground piles around this tree.
        for ((ix, iz), _) in state.ground_near(sp, w.seed, 3.0, &w.colliders) {
            state.collected.insert((ix, iz));
        }
        let t = hold(&mut state, &w, sp, vec3(-from.x, 0.0, -from.y)).expect("tree is choppable");
        assert!(matches!(t.kind, Kind::Tree(..)));
        assert_eq!(t.pos, tree);
        assert!(w.harvest_tree(t.pos).is_some());
        assert!(hold(&mut state, &w, sp, vec3(-from.x, 0.0, -from.y)).is_none());
    }

    #[test]
    fn piles_keep_clear_of_camp_and_colliders() {
        let state = State::new();
        let camp = vec3(CAMP_X, 0.0, CAMP_Z);
        let near_camp = state.ground_near(camp, 42, 30.0, &[]);
        assert!(!near_camp.is_empty());
        for (_, pos) in near_camp {
            assert!(pos.distance(vec2(CAMP_X, CAMP_Z)) >= 3.2);
        }
        let p = vec3(world::SPAWN_X, 0.0, world::SPAWN_Z);
        let before = state.ground_near(p, 42, 5.0, &[]).len();
        // A collider sitting on the forced spawn pile hides it from both the
        // collectable list and the rendered piles.
        let blocker = [world::Collider {
            x: world::SPAWN_X + 1.0,
            z: world::SPAWN_Z - 3.0,
            r: 0.2,
        }];
        let after = state.ground_near(p, 42, 5.0, &blocker);
        assert!(after.len() < before);
        assert!(after.iter().all(|(key, _)| *key != (-1, -5)));
    }
}
