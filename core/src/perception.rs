//! Sensory model: FOV cone over the spatial hash, light-modulated range.
//!
//! Perception is read-only; discovered information is committed to memory by
//! the decision stage (world::step).

use crate::organism::Organism;
use crate::world::{ResKind, Resource, SpatialHash};

#[derive(Clone, Copy, Debug)]
pub struct OrgCue {
    pub id: u64,
    pub idx: usize,
    pub dist: f32,
    /// Relative bearing in radians (-PI..PI), 0 = straight ahead.
    pub bearing: f32,
    /// Perceived energy fraction [0,1] (cues apparent vitality).
    pub energy_frac: f32,
    /// Social tag from memory (>0 friendly, <0 hostile).
    pub tag: f32,
    pub apparent_size: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct ResCue {
    pub idx: usize,
    pub kind: ResKind,
    pub dist: f32,
    pub bearing: f32,
    pub amount_frac: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Observation {
    pub orgs: Vec<OrgCue>,
    pub res: Vec<ResCue>,
    pub light: f32,
}

impl Observation {
    pub fn nearest_org(&self) -> Option<&OrgCue> {
        self.orgs.first()
    }
    pub fn nearest_res(&self) -> Option<&ResCue> {
        self.res.first()
    }
    /// Normalized nearest distances for features (1.0 = nothing perceived).
    pub fn nearest_org_dist_norm(&self) -> f32 {
        self.orgs
            .first()
            .map(|c| (c.dist / 220.0).min(1.0))
            .unwrap_or(1.0)
    }
    pub fn nearest_res_dist_norm(&self) -> f32 {
        self.res
            .first()
            .map(|c| (c.dist / 260.0).min(1.0))
            .unwrap_or(1.0)
    }
}

const MAX_ORG_CUES: usize = 8;
const MAX_RES_CUES: usize = 6;

fn wrap_angle(a: f32) -> f32 {
    let mut x = a;
    while x > std::f32::consts::PI {
        x -= std::f32::consts::TAU;
    }
    while x < -std::f32::consts::PI {
        x += std::f32::consts::TAU;
    }
    x
}

/// Build the observation for `org` from world state.
pub fn observe(
    org: &Organism,
    organisms: &[Organism],
    resources: &[Resource],
    spatial: &SpatialHash,
    light: f32,
) -> Observation {
    let g = &org.genome;
    let eff_range = g.vision_range() * (0.55 + 0.45 * light);
    let half_angle = g.vision_angle() * 0.5;
    let touch_radius = 22.0; // close-range sense beyond the cone

    let mut obs = Observation {
        orgs: Vec::new(),
        res: Vec::new(),
        light,
    };

    // ---- organisms ----
    let candidates = spatial.query_radius(org.x, org.y, eff_range);
    for id in candidates {
        if id == org.id {
            continue;
        }
        let Some(idx) = organisms.iter().position(|o| o.id == id) else {
            continue;
        };
        let other = &organisms[idx];
        let dx = other.x - org.x;
        let dy = other.y - org.y;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist > eff_range {
            continue;
        }
        let abs_bearing = wrap_angle(dy.atan2(dx) - org.heading);
        if dist > touch_radius && abs_bearing.abs() > half_angle {
            continue;
        }
        obs.orgs.push(OrgCue {
            id: other.id,
            idx,
            dist,
            bearing: abs_bearing,
            energy_frac: other.vitals.energy / 100.0,
            tag: org.memory.tag_value(other.id),
            apparent_size: other.body.height * other.body.build,
        });
    }
    obs.orgs.sort_by(|a, b| {
        a.dist
            .partial_cmp(&b.dist)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    obs.orgs.truncate(MAX_ORG_CUES);

    // ---- resources (small set: linear scan) ----
    for (idx, r) in resources.iter().enumerate() {
        let dx = r.x - org.x;
        let dy = r.y - org.y;
        let dist = (dx * dx + dy * dy).sqrt();
        let eff = eff_range * 1.15;
        if dist > eff {
            continue;
        }
        let abs_bearing = wrap_angle(dy.atan2(dx) - org.heading);
        if dist > touch_radius && abs_bearing.abs() > half_angle {
            continue;
        }
        obs.res.push(ResCue {
            idx,
            kind: r.kind,
            dist,
            bearing: abs_bearing,
            amount_frac: r.amount / r.max_amount,
        });
    }
    obs.res
        .sort_by(|a, b| a.dist.partial_cmp(&b.dist).unwrap_or(std::cmp::Ordering::Equal));
    obs.res.truncate(MAX_RES_CUES);

    obs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SimConfig;
    use crate::genes::Genome;
    use crate::rng::Rng;
    use crate::world::World;

    #[test]
    fn sees_forward_within_range() {
        let cfg = SimConfig::default();
        let mut world = World::new(cfg);
        world.spawn_initial();
        // Place one organism directly ahead of another (both real instances).
        world.organisms[0].x = 100.0;
        world.organisms[0].y = 100.0;
        world.organisms[0].heading = 0.0; // facing +x
        world.organisms[1].x = 160.0;
        world.organisms[1].y = 100.0; // dead ahead, 60 units
        world.spatial.rebuild(&world.organisms);
        let ahead_id = world.organisms[1].id;
        let obs = observe(
            &world.organisms[0],
            &world.organisms,
            &world.resources,
            &world.spatial,
            1.0,
        );
        assert!(
            obs.orgs.iter().any(|c| c.id == ahead_id),
            "expected to see organism ahead"
        );
        // Move it directly behind: outside the FOV cone, beyond touch range.
        world.organisms[1].x = 40.0;
        world.spatial.rebuild(&world.organisms);
        let obs2 = observe(
            &world.organisms[0],
            &world.organisms,
            &world.resources,
            &world.spatial,
            1.0,
        );
        assert!(!obs2.orgs.iter().any(|c| c.id == ahead_id));
    }

    #[test]
    fn night_narrows_range() {
        let cfg = SimConfig::default();
        let mut world = World::new(cfg);
        world.spawn_initial();
        // Deterministic geometry: organism near a far node, looking at it.
        {
            let org = &mut world.organisms[0];
            org.x = 150.0;
            org.y = 150.0;
            org.genome.set_by_name("vision_range", 1.0); // 220 units max
            org.heading = (-150.0f32).atan2(-150.0); // face (0,0)
        }
        let day = observe(&world.organisms[0], &world.organisms, &resources_far(), &world.spatial, 1.0);
        let night = observe(&world.organisms[0], &world.organisms, &resources_far(), &world.spatial, 0.1);
        assert!(
            day.res.iter().any(|c| c.dist > 150.0),
            "day should see far resource"
        );
        assert!(
            !night.res.iter().any(|c| c.dist > 150.0),
            "night should not see far resource"
        );
    }

    fn resources_far() -> Vec<Resource> {
        vec![Resource {
            id: 1,
            kind: ResKind::Food,
            x: 0.0,
            y: 0.0,
            amount: 100.0,
            max_amount: 100.0,
        }]
    }
}
