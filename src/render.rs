//! Rendering: scene → pixel grid → terminal half-blocks
//! or PNG.
//!
//! The pixel grid is the one rendering surface. The TUI
//! prints it as half-block cells (`▀`, foreground = top
//! pixel, background = bottom pixel) in 24-bit colour;
//! the PNG writer scales the same grid up. Painter's
//! algorithm throughout: edges first, then nodes from
//! farthest to nearest, so nearer discs occlude farther
//! ones — a real 3D read, not a wireframe.

use crate::error::{QfgError, QfgResult, code};
use crate::scene::{Camera, Scene};

/// Frame size caps: a terminal view, not a canvas.
pub const COLS_MAX: usize = 220;
pub const CELL_ROWS_MAX: usize = 90;

const BACKGROUND: [u8; 3] = [10, 10, 18];

/// A rendered frame: `width × height` RGB pixels.
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 3]>,
}

impl Frame {
    fn new(width: usize, height: usize) -> Frame {
        Frame {
            width,
            height,
            pixels: vec![BACKGROUND; width * height],
        }
    }

    fn set(&mut self, x: i32, y: i32, colour: [u8; 3]) {
        if x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height {
            self.pixels[y as usize * self.width + x as usize] = colour;
        }
    }

    /// The frame as ANSI truecolour half-block text: one
    /// terminal row per two pixel rows.
    pub fn to_ansi(&self) -> String {
        let mut out = String::new();
        let mut y = 0;
        while y < self.height {
            let mut last: Option<([u8; 3], [u8; 3])> = None;
            for x in 0..self.width {
                let top = self.pixels[y * self.width + x];
                let bottom = if y + 1 < self.height {
                    self.pixels[(y + 1) * self.width + x]
                } else {
                    BACKGROUND
                };
                if last != Some((top, bottom)) {
                    out.push_str(&format!(
                        "\x1b[38;2;{};{};{};48;2;{};{};{}m",
                        top[0], top[1], top[2], bottom[0], bottom[1], bottom[2]
                    ));
                    last = Some((top, bottom));
                }
                out.push('▀');
            }
            out.push_str("\x1b[0m\n");
            y += 2;
        }
        out
    }

    /// The frame as a PNG (nearest-neighbour upscale by
    /// `scale`). Encoding is a hand-rolled stored-block
    /// zlib stream: no compression, but a fully valid PNG
    /// any viewer opens.
    pub fn to_png(&self, scale: usize) -> QfgResult<Vec<u8>> {
        let scale = scale.clamp(1, 16);
        let width = self.width * scale;
        let height = self.height * scale;
        let mut raw: Vec<u8> = Vec::with_capacity((width * 3 + 1) * height);
        for py in 0..self.height {
            // Build one scaled row, then repeat it `scale`
            // times vertically (nearest-neighbour).
            let mut row: Vec<u8> = Vec::with_capacity(width * 3 + 1);
            row.push(0); // filter: none
            for px in 0..self.width {
                let c = self.pixels[py * self.width + px];
                row.extend(std::iter::repeat_n(c, scale).flatten());
            }
            for _ in 0..scale {
                raw.extend_from_slice(&row);
            }
        }
        let mut png = Vec::new();
        png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&(width as u32).to_be_bytes());
        ihdr.extend_from_slice(&(height as u32).to_be_bytes());
        ihdr.push(8); // bit depth
        ihdr.push(2); // colour type: RGB
        ihdr.extend_from_slice(&[0, 0, 0]);
        write_chunk(&mut png, b"IHDR", &ihdr);
        write_chunk(&mut png, b"IDAT", &zlib_stored(&raw));
        write_chunk(&mut png, b"IEND", &[]);
        Ok(png)
    }
}

fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_data = Vec::with_capacity(4 + data.len());
    crc_data.extend_from_slice(kind);
    crc_data.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_data).to_be_bytes());
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

/// Wrap `data` in a zlib stream of stored (uncompressed)
/// DEFLATE blocks.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 65535 * 5 + 6);
    out.extend_from_slice(&[0x78, 0x01]);
    let mut chunks = data.chunks(65535).peekable();
    if chunks.peek().is_none() {
        out.push(1);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(!0u16).to_le_bytes());
    }
    while let Some(chunk) = chunks.next() {
        let last = chunks.peek().is_none();
        out.push(if last { 1 } else { 0 });
        let len = chunk.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(chunk);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn dim(colour: [u8; 3], factor: f64) -> [u8; 3] {
    [
        (colour[0] as f64 * factor) as u8,
        (colour[1] as f64 * factor) as u8,
        (colour[2] as f64 * factor) as u8,
    ]
}

/// Render the scene at `cols × cell_rows` terminal cells.
pub fn render(scene: &Scene, camera: &Camera, cols: usize, cell_rows: usize) -> QfgResult<Frame> {
    if cols == 0 || cols > COLS_MAX || cell_rows == 0 || cell_rows > CELL_ROWS_MAX {
        return Err(QfgError::new(
            code::ARG,
            format!("frame must be within {COLS_MAX}x{CELL_ROWS_MAX} cells"),
        ));
    }
    let width = cols;
    let height = cell_rows * 2;
    let mut frame = Frame::new(width, height);
    // Project every node once.
    let projected: Vec<Option<(f64, f64, f64)>> = scene
        .nodes
        .iter()
        .map(|n| camera.project(n.position, width as f64, height as f64))
        .collect();
    // Edges first, dimmed.
    for edge in &scene.edges {
        if let (Some(a), Some(b)) = (projected[edge.from], projected[edge.to]) {
            let colour = dim(scene.nodes[edge.from].colour, 0.45);
            draw_line(&mut frame, a, b, colour);
        }
    }
    // Nodes far → near (painter).
    let mut order: Vec<usize> = (0..scene.nodes.len()).collect();
    order.sort_by(|&i, &j| {
        let di = projected[i].map(|p| p.2).unwrap_or(f64::NEG_INFINITY);
        let dj = projected[j].map(|p| p.2).unwrap_or(f64::NEG_INFINITY);
        dj.partial_cmp(&di).unwrap_or(std::cmp::Ordering::Equal)
    });
    for i in order {
        let Some((x, y, depth)) = projected[i] else {
            continue;
        };
        let node = &scene.nodes[i];
        let radius = node.radius * camera.distance / depth;
        draw_disc(&mut frame, x, y, radius, node.colour);
    }
    Ok(frame)
}

fn draw_line(frame: &mut Frame, a: (f64, f64, f64), b: (f64, f64, f64), colour: [u8; 3]) {
    let steps = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) as i32).max(1);
    for s in 0..=steps {
        let t = s as f64 / steps as f64;
        let x = a.0 + (b.0 - a.0) * t;
        let y = a.1 + (b.1 - a.1) * t;
        frame.set(x as i32, y as i32, colour);
    }
}

fn draw_disc(frame: &mut Frame, cx: f64, cy: f64, radius: f64, colour: [u8; 3]) {
    let r = radius.max(0.8);
    let x0 = (cx - r).floor() as i32;
    let x1 = (cx + r).ceil() as i32;
    let y0 = (cy - r).floor() as i32;
    let y1 = (cy + r).ceil() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let dx = x as f64 - cx;
            let dy = y as f64 - cy;
            let d2 = dx * dx + dy * dy;
            if d2 <= r * r {
                // Cheap sphere shading: brighter core.
                let shade = 1.0 - 0.35 * (d2 / (r * r));
                frame.set(x, y, dim(colour, shade));
            }
        }
    }
}
