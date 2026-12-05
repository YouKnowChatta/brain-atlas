//! Force-directed layout: pairwise repulsion, link springs, and weak gravity toward one anchor
//! per group so groups read as clusters. Deterministic: starting points come from a hash of the
//! node key, and every step runs in a fixed order. Pure std; positions are world units.

use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;

#[derive(Clone, Debug)]
pub struct LayoutNode {
    /// Stable identity across reloads (the page's rel_path).
    pub key: String,
    pub group: usize,
}

const REPULSION: f32 = 1100.0;
const LINK_DISTANCE: f32 = 60.0;
/// Springs between groups are weaker so each group holds together as a cluster.
const CROSS_GROUP_LINK: f32 = 0.2;
const ANCHOR_PULL: f32 = 0.18;
const VELOCITY_KEEP: f32 = 0.6;
const ALPHA_MIN: f32 = 0.001;
/// Reaches `ALPHA_MIN` from 1.0 in about 300 steps.
const ALPHA_DECAY: f32 = 0.0228;
/// Energy after a change to an already settled graph, and each time a dragged node moves.
const ALPHA_REHEAT: f32 = 0.3;

pub struct Layout {
    keys: Vec<String>,
    edges: Vec<(usize, usize)>,
    pos: Vec<[f32; 2]>,
    vel: Vec<[f32; 2]>,
    anchor: Vec<[f32; 2]>,
    group: Vec<usize>,
    degree: Vec<f32>,
    pinned: Vec<bool>,
    alpha: f32,
    /// Last position of every key ever laid out, so filtered-out pages come back where they were.
    remembered: HashMap<String, [f32; 2]>,
    pinned_keys: HashSet<String>,
}

impl Default for Layout {
    fn default() -> Self {
        Layout::new()
    }
}

impl Layout {
    pub fn new() -> Layout {
        Layout {
            keys: Vec::new(),
            edges: Vec::new(),
            pos: Vec::new(),
            vel: Vec::new(),
            anchor: Vec::new(),
            group: Vec::new(),
            degree: Vec::new(),
            pinned: Vec::new(),
            alpha: 0.0,
            remembered: HashMap::new(),
            pinned_keys: HashSet::new(),
        }
    }

    /// Replace the simulated graph. Keys seen before keep their position; new keys start at a
    /// hashed spot near their group's anchor.
    pub fn set_graph(&mut self, nodes: &[LayoutNode], edges: &[(usize, usize)]) {
        let unchanged = edges == self.edges.as_slice()
            && nodes.len() == self.keys.len()
            && nodes
                .iter()
                .zip(&self.keys)
                .all(|(node, key)| &node.key == key);
        if unchanged {
            return;
        }
        self.remember();

        let anchors = group_anchors(nodes);
        let mut known = 0;
        self.keys = nodes.iter().map(|node| node.key.clone()).collect();
        self.anchor = nodes.iter().map(|node| anchors[&node.group]).collect();
        self.group = nodes.iter().map(|node| node.group).collect();
        self.pos = nodes
            .iter()
            .zip(&self.anchor)
            .map(|(node, anchor)| match self.remembered.get(&node.key) {
                Some(&p) => {
                    known += 1;
                    p
                }
                None => seed_position(&node.key, *anchor),
            })
            .collect();
        self.vel = vec![[0.0, 0.0]; nodes.len()];
        self.pinned = nodes
            .iter()
            .map(|node| self.pinned_keys.contains(&node.key))
            .collect();
        self.edges = edges.to_vec();
        self.degree = vec![0.0; nodes.len()];
        for &(a, b) in edges {
            self.degree[a] += 1.0;
            self.degree[b] += 1.0;
        }
        self.alpha = if known == 0 {
            1.0
        } else {
            self.alpha.max(ALPHA_REHEAT)
        };
    }

    /// Advance one tick. Returns true once the simulation has cooled and nothing holds it warm.
    pub fn step(&mut self) -> bool {
        if self.is_settled() {
            return true;
        }
        self.alpha -= self.alpha * ALPHA_DECAY;
        let alpha = self.alpha;
        let n = self.pos.len();

        for i in 0..n {
            for j in i + 1..n {
                let mut dx = self.pos[j][0] - self.pos[i][0];
                let mut dy = self.pos[j][1] - self.pos[i][1];
                if dx == 0.0 && dy == 0.0 {
                    // Coincident nodes: separate them along a fixed, index-derived direction.
                    let angle = (i * 7 + j * 13) as f32;
                    dx = angle.cos() * 0.01;
                    dy = angle.sin() * 0.01;
                }
                let dist2 = (dx * dx + dy * dy).max(1.0);
                let push = REPULSION * alpha / dist2;
                self.vel[i][0] -= dx * push;
                self.vel[i][1] -= dy * push;
                self.vel[j][0] += dx * push;
                self.vel[j][1] += dy * push;
            }
        }

        for &(a, b) in &self.edges {
            let dx = self.pos[b][0] + self.vel[b][0] - self.pos[a][0] - self.vel[a][0];
            let dy = self.pos[b][1] + self.vel[b][1] - self.pos[a][1] - self.vel[a][1];
            let len = (dx * dx + dy * dy).sqrt().max(0.01);
            let cross = if self.group[a] == self.group[b] {
                1.0
            } else {
                CROSS_GROUP_LINK
            };
            let strength = cross / self.degree[a].min(self.degree[b]);
            let pull = (len - LINK_DISTANCE) / len * alpha * strength;
            let bias = self.degree[a] / (self.degree[a] + self.degree[b]);
            self.vel[b][0] -= dx * pull * bias;
            self.vel[b][1] -= dy * pull * bias;
            self.vel[a][0] += dx * pull * (1.0 - bias);
            self.vel[a][1] += dy * pull * (1.0 - bias);
        }

        for i in 0..n {
            if self.pinned[i] {
                self.vel[i] = [0.0, 0.0];
                continue;
            }
            for axis in 0..2 {
                self.vel[i][axis] +=
                    (self.anchor[i][axis] - self.pos[i][axis]) * ANCHOR_PULL * alpha;
                self.vel[i][axis] *= VELOCITY_KEEP;
                self.pos[i][axis] += self.vel[i][axis];
            }
        }
        self.is_settled()
    }

    pub fn is_settled(&self) -> bool {
        self.alpha < ALPHA_MIN
    }

    pub fn len(&self) -> usize {
        self.pos.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pos.is_empty()
    }

    pub fn position(&self, i: usize) -> [f32; 2] {
        self.pos[i]
    }

    /// Hold node `i` at `pos`; it stays there. Each move reheats the graph so the rest follows,
    /// and a node held still lets it cool, so a held button costs no frames once nothing moves.
    pub fn drag(&mut self, i: usize, pos: [f32; 2]) {
        self.pinned[i] = true;
        self.pinned_keys.insert(self.keys[i].clone());
        if self.pos[i] != pos {
            self.pos[i] = pos;
            self.vel[i] = [0.0, 0.0];
            self.alpha = self.alpha.max(ALPHA_REHEAT);
        }
    }

    fn remember(&mut self) {
        for (key, pos) in self.keys.iter().zip(&self.pos) {
            self.remembered.insert(key.clone(), *pos);
        }
    }
}

/// One anchor per distinct group, spaced on a circle whose radius grows with the graph.
fn group_anchors(nodes: &[LayoutNode]) -> HashMap<usize, [f32; 2]> {
    let mut groups: Vec<usize> = nodes.iter().map(|node| node.group).collect();
    groups.sort_unstable();
    groups.dedup();
    let radius = if groups.len() > 1 {
        40.0 * (nodes.len() as f32).sqrt()
    } else {
        0.0
    };
    groups
        .iter()
        .enumerate()
        .map(|(k, &group)| {
            let angle = TAU * k as f32 / groups.len() as f32 - TAU / 4.0;
            (group, [angle.cos() * radius, angle.sin() * radius])
        })
        .collect()
}

fn seed_position(key: &str, anchor: [f32; 2]) -> [f32; 2] {
    let hash = fnv1a(key.as_bytes());
    let angle = (hash & 0xffff_ffff) as f32 / u32::MAX as f32 * TAU;
    let radius = 20.0 + (hash >> 32) as f32 / u32::MAX as f32 * 120.0;
    [
        anchor[0] + angle.cos() * radius,
        anchor[1] + angle.sin() * radius,
    ]
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &b| {
        (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}
