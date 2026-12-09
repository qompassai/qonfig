//! The TUI: the config's 3D scene in the terminal.
//!
//! One renderer (`crate::render`) feeds every surface:
//! `--dump-frame` prints the ANSI half-block frame to
//! stdout (no TTY needed, so gates can capture it), the
//! PNG writer scales the same pixel grid, and the
//! interactive view drives a ratatui buffer whose cells
//! are the same half-blocks — foreground = top pixel,
//! background = bottom pixel, 24-bit colour throughout.
//! Arrow keys orbit the camera, +/- zoom, q quits.

use std::io::Write;
use std::path::Path;

use crossterm::ExecutableCommand;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::widgets::{Paragraph, Widget};

use crate::error::QfgResult;
use crate::model::Config;
use crate::render::{self, Frame};
use crate::scene::{self, Camera, Scene};

/// Render one frame for a config + camera at a cell size.
pub fn render_frame(
    config: &Config,
    camera: &Camera,
    cols: usize,
    rows: usize,
) -> QfgResult<Frame> {
    let scene = scene::build_scene(config);
    render::render(&scene, camera, cols, rows)
}

/// Print one frame as ANSI text to stdout.
pub fn dump_frame(config: &Config, camera: &Camera, cols: usize, rows: usize) -> QfgResult<()> {
    let frame = render_frame(config, camera, cols, rows)?;
    let mut stdout = std::io::stdout().lock();
    stdout.write_all(frame.to_ansi().as_bytes())?;
    Ok(())
}

/// Write one frame as a PNG file.
pub fn write_png(
    config: &Config,
    camera: &Camera,
    cols: usize,
    rows: usize,
    scale: usize,
    path: &Path,
) -> QfgResult<()> {
    let frame = render_frame(config, camera, cols, rows)?;
    std::fs::write(path, frame.to_png(scale)?)?;
    Ok(())
}

/// Copy a rendered frame into a ratatui buffer as
/// half-block cells.
fn blit(frame: &Frame, buf: &mut Buffer, area: Rect) {
    let cols = (area.width as usize).min(frame.width);
    let cell_rows = (area.height as usize).min(frame.height / 2);
    for cy in 0..cell_rows {
        for cx in 0..cols {
            let top = frame.pixels[cy * 2 * frame.width + cx];
            let bottom = frame.pixels[(cy * 2 + 1) * frame.width + cx];
            let cell = &mut buf[(area.x + cx as u16, area.y + cy as u16)];
            cell.set_symbol("▀");
            cell.set_fg(Color::Rgb(top[0], top[1], top[2]));
            cell.set_bg(Color::Rgb(bottom[0], bottom[1], bottom[2]));
        }
    }
}

/// The interactive view: orbit the config's scene until
/// the user quits.
pub fn interactive(config: &Config, mut camera: Camera) -> QfgResult<()> {
    let scene: Scene = scene::build_scene(config);
    let mut stdout = std::io::stdout();
    terminal::enable_raw_mode()?;
    stdout.execute(EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    let outcome = event_loop(&mut terminal, &scene, &mut camera);
    terminal::disable_raw_mode()?;
    terminal.backend_mut().execute(LeaveAlternateScreen)?;
    outcome
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    scene: &Scene,
    camera: &mut Camera,
) -> QfgResult<()> {
    loop {
        terminal.draw(|frame| {
            let area = frame.area();
            let scene_area = Rect {
                height: area.height.saturating_sub(1),
                ..area
            };
            if scene_area.width > 0
                && scene_area.height > 0
                && let Ok(rendered) = render::render(
                    scene,
                    camera,
                    scene_area.width as usize,
                    scene_area.height as usize,
                )
            {
                blit(&rendered, frame.buffer_mut(), scene_area);
            }
            let status = format!(
                "qonfig 3d — {} nodes, {} edges · azimuth {:.0}° elevation {:.0}° distance {:.0} · ←→ orbit ↑↓ tilt +/- zoom · q quit",
                scene.nodes.len(),
                scene.edges.len(),
                camera.azimuth.to_degrees(),
                camera.elevation.to_degrees(),
                camera.distance
            );
            let bar = Rect {
                y: area.y + area.height.saturating_sub(1),
                height: 1,
                ..area
            };
            Paragraph::new(status).render(bar, frame.buffer_mut());
        })?;
        if let Event::Key(key) = event::read()? {
            if key.kind != KeyEventKind::Press {
                continue;
            }
            match key.code {
                KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                KeyCode::Left => camera.azimuth -= 0.12,
                KeyCode::Right => camera.azimuth += 0.12,
                KeyCode::Up => camera.elevation = (camera.elevation + 0.08).min(1.4),
                KeyCode::Down => camera.elevation = (camera.elevation - 0.08).max(-1.4),
                KeyCode::Char('+') | KeyCode::Char('=') => {
                    camera.distance = (camera.distance - 4.0).max(24.0)
                }
                KeyCode::Char('-') => camera.distance = (camera.distance + 4.0).min(160.0),
                _ => {}
            }
        }
    }
}
