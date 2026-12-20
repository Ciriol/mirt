//! Interactive TUI (ratatui + crossterm) to explore a mirt multitree.
//!
//! The library stays headless: ratatui/crossterm/image are dev-dependencies,
//! this file only lives in `examples/`.
//!
//! Run with:
//! ```text
//! cargo run --example tui                          # interactive TUI (demo: tasks)
//! cargo run --example tui -- --demo genealogy      # family-tree demo
//! cargo run --example tui -- --demo tasks          # task-plan demo (default)
//! cargo run --example tui -- --shot out.png        # headless PNG snapshot (CI)
//! ```

#![allow(clippy::unwrap_used)] // examples are allowed to unwrap

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use mirt_core::model::{Graph, Status};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::{Frame, Terminal};
use std::io;

#[path = "demos/mod.rs"]
mod demos;

/// Build one of the embedded demo graphs.
fn demo_graph(name: &str) -> Graph {
    match name {
        // pierre & marie -> jean ; claire & paul -> luc ; jean & luc -> anna
        "genealogy" => demos::genealogy(),
        "tasks" => {
            // same content as examples/tasks.rs, on a plain Multitree so the
            // TUI's `Graph` type matches (DateRooted is a construction-time rule)
            let src = demos::tasks();
            let mut g: Graph = Graph::new();
            for id in src.all_ids() {
                let n = src.get(id).unwrap();
                let mut copy = mirt_core::model::Node::new(id, n.to_string());
                copy.completed = n.completed;
                g.add_node(copy);
            }
            for &(a, b) in src.weights().keys() {
                g.link(a, b).unwrap();
            }
            g
        }
        other => panic!("unknown demo '{other}' (available: genealogy, tasks)"),
    }
}

/// Application state: the graph plus the visible node order and selection.
struct App {
    g: Graph,
    order: Vec<i64>,
    selected: usize,
}

impl App {
    fn new(g: Graph) -> Self {
        let mut order: Vec<i64> = g.all_ids();
        order.sort_by_key(|&id| (g.depth(id), g.get(id).unwrap().to_string()));
        Self {
            g,
            order,
            selected: 0,
        }
    }

    fn move_selection(&mut self, delta: isize) {
        let n = self.order.len() as isize;
        self.selected = ((self.selected as isize + delta).rem_euclid(n)) as usize;
    }

    fn selected_id(&self) -> i64 {
        self.order[self.selected]
    }
}

fn status_style(s: Status) -> Style {
    match s {
        Status::Completed => Style::default().fg(Color::Green),
        Status::InProgress => Style::default().fg(Color::Yellow),
        _ => Style::default().fg(Color::Gray),
    }
}

/// Draw one frame: tree on the left, node details on the right, footer hints.
fn draw(f: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(3), Constraint::Length(3)])
        .split(f.area());
    let main = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(chunks[0]);

    // left: the multitree, indented by depth
    let lines: Vec<Line> = app
        .order
        .iter()
        .enumerate()
        .map(|(i, &id)| {
            let depth = app.g.depth(id);
            let name = app.g.get(id).unwrap().to_string();
            let selected = i == app.selected;
            let marker = if selected { "▶ " } else { "  " };
            let indent = "  ".repeat(depth);
            let style = if selected {
                Style::default().add_modifier(Modifier::REVERSED)
            } else {
                Style::default()
            };
            Line::from(vec![
                Span::styled(format!("{indent}{marker}└─ "), style),
                Span::styled(name, style),
            ])
        })
        .collect();
    let tree = Paragraph::new(lines).block(
        Block::default()
            .title("mirt multitree")
            .borders(Borders::ALL),
    );
    f.render_widget(tree, main[0]);

    // right: details of the selected node
    let id = app.selected_id();
    let node = app.g.get(id).unwrap();
    let status = app.g.status(id);
    let ancestors = app.g.ancestor_ids(id);
    let ancestor_names: Vec<String> = ancestors
        .iter()
        .map(|&a| app.g.get(a).unwrap().to_string())
        .collect();
    let details = vec![
        Line::from(vec![
            Span::styled("name:      ", Style::default().fg(Color::DarkGray)),
            Span::raw(node.to_string()),
        ]),
        Line::from(vec![
            Span::styled("id:        ", Style::default().fg(Color::DarkGray)),
            Span::raw(id.to_string()),
        ]),
        Line::from(vec![
            Span::styled("status:    ", Style::default().fg(Color::DarkGray)),
            Span::styled(format!("{status:?}"), status_style(status)),
        ]),
        Line::from(vec![
            Span::styled("depth:     ", Style::default().fg(Color::DarkGray)),
            Span::raw(app.g.depth(id).to_string()),
        ]),
        Line::from(vec![
            Span::styled("height:    ", Style::default().fg(Color::DarkGray)),
            Span::raw(app.g.height(id).to_string()),
        ]),
        Line::from(vec![
            Span::styled("subtree:   ", Style::default().fg(Color::DarkGray)),
            Span::raw(app.g.subtree_size(id).to_string()),
        ]),
        Line::from(vec![
            Span::styled("ancestors: ", Style::default().fg(Color::DarkGray)),
            Span::raw(ancestor_names.join(", ")),
        ]),
    ];
    let panel =
        Paragraph::new(details).block(Block::default().title("node details").borders(Borders::ALL));
    f.render_widget(panel, main[1]);

    let footer = Paragraph::new(Line::from(vec![Span::styled(
        "↑/↓ select · q quit · s shot",
        Style::default().fg(Color::DarkGray),
    )]));
    f.render_widget(footer, chunks[1]);
}

/// Map a ratatui color to RGB for the PNG snapshot background.
fn rgb_bg(c: Color) -> (u8, u8, u8) {
    match c {
        Color::Reset => (255, 255, 255), // default terminal bg → white for PNG
        other => rgb_fg(other),
    }
}

/// Map a ratatui color to RGB for the PNG snapshot foreground (glyphs).
/// `Reset` maps to near-black so text is visible on the white PNG background
/// (in a real terminal, Reset = terminal default which is typically light-on-dark).
fn rgb_fg(c: Color) -> (u8, u8, u8) {
    match c {
        Color::Rgb(r, g, b) => (r, g, b),
        Color::Black => (0, 0, 0),
        Color::Red => (205, 49, 49),
        Color::Green => (13, 188, 121),
        Color::Yellow => (229, 229, 16),
        Color::Blue => (36, 114, 200),
        Color::Magenta => (188, 63, 188),
        Color::Cyan => (17, 168, 205),
        Color::Gray => (229, 229, 229),
        Color::DarkGray => (127, 127, 127),
        Color::White => (255, 255, 255),
        Color::Reset => (30, 30, 30), // near-black for visibility on white bg
        other => {
            let _ = other;
            (180, 180, 180)
        }
    }
}

/// Render one frame on a TestBackend and save it as a PNG (headless, CI-friendly).
fn shot(app: &App, path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let backend = ratatui::backend::TestBackend::new(100, 30);
    let mut terminal = Terminal::new(backend)?;
    terminal.draw(|f| draw(f, app))?;

    let buf = terminal.backend().buffer();
    let (w, h) = (buf.area.width, buf.area.height);
    let cw = 8u32; // cell width in px
    let ch = 16u32; // cell height in px
    let mut img = image::ImageBuffer::<image::Rgba<u8>, Vec<u8>>::new(w as u32 * cw, h as u32 * ch);
    // white background
    for p in img.pixels_mut() {
        *p = image::Rgba([255, 255, 255, 255]);
    }
    // terminal cells painted with their bg color
    for y in 0..h {
        for x in 0..w {
            let cell = &buf[(x, y)];
            let (r, g, b) = rgb_bg(cell.bg);
            for dy in 0..ch {
                for dx in 0..cw {
                    img.put_pixel(
                        x as u32 * cw + dx,
                        y as u32 * ch + dy,
                        image::Rgba([r, g, b, 255]),
                    );
                }
            }
        }
    }
    // glyphs on top, if a monospace font is available (readable snapshot);
    // otherwise the PNG stays color-only (CI without fonts)
    let candidates = [
        "/usr/share/fonts/TTF/NotoMonoNerdFont-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
    ];
    let font_data = candidates.iter().find_map(|p| std::fs::read(p).ok());
    if let Some(data) = font_data {
        use ab_glyph::{Font, FontRef, PxScale, point};
        let font = FontRef::try_from_slice(&data).map_err(|_| "bad font")?;
        for y in 0..h {
            for x in 0..w {
                let cell = &buf[(x, y)];
                let ch_ = cell.symbol().chars().next().unwrap_or(' ');
                if ch_ == ' ' {
                    continue;
                }
                let (fr, fg, fb) = rgb_fg(cell.fg);
                let glyph = font.glyph_id(ch_).with_scale_and_position(
                    PxScale::from(13.0),
                    point(x as f32 * cw as f32, y as f32 * ch as f32 + 13.0),
                );
                if let Some(outlined) = font.outline_glyph(glyph) {
                    let bounds = outlined.px_bounds();
                    outlined.draw(|gx, gy, v| {
                        let px = bounds.min.x as i32 + gx as i32;
                        let py = bounds.min.y as i32 + gy as i32;
                        if v > 0.0
                            && px >= 0
                            && py >= 0
                            && (px as u32) < img.width()
                            && (py as u32) < img.height()
                        {
                            let a = (v * 255.0) as u8;
                            let p = img.get_pixel_mut(px as u32, py as u32);
                            let inv = 255 - a;
                            p.0[0] =
                                ((fr as u32 * a as u32 + p.0[0] as u32 * inv as u32) / 255) as u8;
                            p.0[1] =
                                ((fg as u32 * a as u32 + p.0[1] as u32 * inv as u32) / 255) as u8;
                            p.0[2] =
                                ((fb as u32 * a as u32 + p.0[2] as u32 * inv as u32) / 255) as u8;
                        }
                    });
                }
            }
        }
    }
    img.save(path)?;
    println!("PNG snapshot written to {path}");
    Ok(())
}

fn run(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    crossterm::execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = (|| -> Result<(), Box<dyn std::error::Error>> {
        loop {
            terminal.draw(|f| draw(f, app))?;
            if event::poll(std::time::Duration::from_millis(100))?
                && let Event::Key(KeyEvent { code, kind, .. }) = event::read()?
                && kind == KeyEventKind::Press
            {
                match code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                    KeyCode::Up => app.move_selection(-1),
                    KeyCode::Down => app.move_selection(1),
                    _ => {}
                }
            }
        }
    })();

    disable_raw_mode()?;
    crossterm::execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    res
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut demo = "tasks".to_string();
    let mut shot_path: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo" => demo = args.next().expect("--demo needs a value"),
            "--shot" => shot_path = Some(args.next().expect("--shot needs a path")),
            other => eprintln!("ignoring unknown arg: {other}"),
        }
    }

    let app = App::new(demo_graph(&demo));
    match shot_path {
        Some(path) => shot(&app, &path),
        None => {
            let mut app = app;
            run(&mut app)
        }
    }
}
