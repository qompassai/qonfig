//! The 3D scene: a config projected into a small graph in
//! space, so the TUI can draw *the shape of a dotfile
//! setup* — sources in the base directory on one layer,
//! destinations in the home tree on another, shell steps
//! on their own — with a real orbit camera.
//!
//! Layout is deterministic: directive layers sit at fixed
//! depths, nodes spread on a grid inside their layer, and
//! link edges join source to destination. Same config +
//! same camera = same frame, byte for byte.

use crate::model::{Config, Task};

/// One node in the scene graph.
#[derive(Debug, Clone)]
pub struct Node {
    pub label: String,
    pub position: [f64; 3],
    /// 24-bit RGB.
    pub colour: [u8; 3],
    /// Disc radius in pixels at reference depth.
    pub radius: f64,
}

/// One edge (a link, source → destination).
#[derive(Debug, Clone, Copy)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
}

/// The whole scene.
#[derive(Debug, Default)]
pub struct Scene {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

// Layer depths (z) per directive family.
const Z_CREATE: f64 = -18.0;
const Z_CLEAN: f64 = -9.0;
const Z_SOURCE: f64 = 0.0;
const Z_DEST: f64 = 9.0;
const Z_SHELL: f64 = 18.0;

const COLOUR_CREATE: [u8; 3] = [46, 204, 113];
const COLOUR_CLEAN: [u8; 3] = [241, 196, 15];
const COLOUR_SOURCE: [u8; 3] = [52, 211, 235];
const COLOUR_DEST: [u8; 3] = [66, 135, 245];
const COLOUR_SHELL: [u8; 3] = [235, 52, 211];

/// Grid position for the `index`-th node of a layer.
fn grid(index: usize) -> [f64; 2] {
    let per_row: usize = 6;
    let x = (index % per_row) as f64 * 7.0 - 17.5;
    let y = (index / per_row) as f64 * 6.0 - 9.0;
    [x, y]
}

fn short_label(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    if name.is_empty() {
        path.to_string()
    } else {
        name.to_string()
    }
}

/// Build the scene for a config.
pub fn build_scene(config: &Config) -> Scene {
    let mut scene = Scene::default();
    let mut counters: [usize; 5] = [0; 5]; // create, clean, source, dest, shell
    for task in &config.tasks {
        match task {
            Task::Create { dirs } => {
                for dir in dirs {
                    let [x, y] = grid(counters[0]);
                    counters[0] += 1;
                    scene.nodes.push(Node {
                        label: short_label(dir),
                        position: [x, y, Z_CREATE],
                        colour: COLOUR_CREATE,
                        radius: 2.2,
                    });
                }
            }
            Task::Clean { dirs } => {
                for dir in dirs {
                    let [x, y] = grid(counters[1]);
                    counters[1] += 1;
                    scene.nodes.push(Node {
                        label: short_label(dir),
                        position: [x, y, Z_CLEAN],
                        colour: COLOUR_CLEAN,
                        radius: 2.2,
                    });
                }
            }
            Task::Link { entries } => {
                for entry in entries {
                    let Some(source) = &entry.source else {
                        continue; // null entries have no geometry
                    };
                    let [sx, sy] = grid(counters[2]);
                    counters[2] += 1;
                    let from = scene.nodes.len();
                    scene.nodes.push(Node {
                        label: short_label(source),
                        position: [sx, sy, Z_SOURCE],
                        colour: COLOUR_SOURCE,
                        radius: 2.4,
                    });
                    let [dx, dy] = grid(counters[3]);
                    counters[3] += 1;
                    let to = scene.nodes.len();
                    scene.nodes.push(Node {
                        label: short_label(&entry.dest),
                        position: [dx, dy, Z_DEST],
                        colour: COLOUR_DEST,
                        radius: 2.4,
                    });
                    scene.edges.push(Edge { from, to });
                }
            }
            Task::Shell { entries } => {
                for entry in entries {
                    let [x, y] = grid(counters[4]);
                    counters[4] += 1;
                    let label = entry
                        .description
                        .clone()
                        .unwrap_or_else(|| short_label(&entry.command));
                    scene.nodes.push(Node {
                        label,
                        position: [x, y, Z_SHELL],
                        colour: COLOUR_SHELL,
                        radius: 2.2,
                    });
                }
            }
        }
    }
    scene
}

/// An orbit camera: azimuth/elevation in radians, distance
/// in scene units.
#[derive(Debug, Clone, Copy)]
pub struct Camera {
    pub azimuth: f64,
    pub elevation: f64,
    pub distance: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            azimuth: 0.6,
            elevation: 0.45,
            distance: 62.0,
        }
    }
}

impl Camera {
    /// Project one point to screen space. Returns
    /// (x, y, depth) with depth growing *away* from the
    /// viewer (larger = farther), or None when the point
    /// sits behind the camera.
    pub fn project(&self, point: [f64; 3], width: f64, height: f64) -> Option<(f64, f64, f64)> {
        let (sa, ca) = self.azimuth.sin_cos();
        let (se, ce) = self.elevation.sin_cos();
        // Rotate around Y (azimuth), then around X (elevation).
        let x1 = point[0] * ca - point[2] * sa;
        let z1 = point[0] * sa + point[2] * ca;
        let y2 = point[1] * ce - z1 * se;
        let z2 = point[1] * se + z1 * ce;
        let depth = z2 + self.distance;
        if depth <= 1.0 {
            return None;
        }
        let focal = self.distance;
        let scale = focal / depth;
        let sx = width / 2.0 + x1 * scale * 1.6;
        let sy = height / 2.0 - y2 * scale * 1.6;
        Some((sx, sy, depth))
    }
}
