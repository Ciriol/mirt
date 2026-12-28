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
#![allow(clippy::expect_used)] // dev code (benches/examples): expect allowed — F7, MR-4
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
/// Glyph outline collector for skrifa: receives path commands and flattens
/// quadratic/cubic beziers into polylines. Coordinates are font coords
/// (y-up, pixels at the requested ppem, origin at the glyph baseline).
struct FlattenPen {
    contours: Vec<Vec<(f32, f32)>>,
    current: Vec<(f32, f32)>,
    pos: (f32, f32),
}

impl FlattenPen {
    fn new() -> Self {
        FlattenPen {
            contours: Vec::new(),
            current: Vec::new(),
            pos: (0.0, 0.0),
        }
    }

    fn flush(&mut self) {
        if self.current.len() >= 2 {
            self.contours.push(std::mem::take(&mut self.current));
        } else {
            self.current.clear();
        }
    }

    fn flatten_quad(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (x0, y0) = self.pos;
        let approx_len = (x0 - cx).hypot(y0 - cy) + (cx - x).hypot(cy - y);
        let n = (approx_len.ceil() as usize).clamp(2, 32);
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let mt = 1.0 - t;
            self.current.push((
                mt * mt * x0 + 2.0 * mt * t * cx + t * t * x,
                mt * mt * y0 + 2.0 * mt * t * cy + t * t * y,
            ));
        }
        self.pos = (x, y);
    }

    fn flatten_cubic(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let (x0, y0) = self.pos;
        let approx_len =
            (x0 - cx0).hypot(y0 - cy0) + (cx0 - cx1).hypot(cy0 - cy1) + (cx1 - x).hypot(cy1 - y);
        let n = (approx_len.ceil() as usize).clamp(2, 32);
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let mt = 1.0 - t;
            let (a, b, c, d) = (mt * mt * mt, 3.0 * mt * mt * t, 3.0 * mt * t * t, t * t * t);
            self.current.push((
                a * x0 + b * cx0 + c * cx1 + d * x,
                a * y0 + b * cy0 + c * cy1 + d * y,
            ));
        }
        self.pos = (x, y);
    }
}

impl skrifa::outline::OutlinePen for FlattenPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.flush();
        self.pos = (x, y);
        self.current.push((x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.pos = (x, y);
        self.current.push((x, y));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.flatten_quad(cx0, cy0, x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.flatten_cubic(cx0, cy0, cx1, cy1, x, y);
    }

    fn close(&mut self) {
        self.flush();
    }
}

/// Rasterizes flattened glyph contours into the image with a non-zero
/// winding scanline fill and 4x vertical supersampling (anti-aliasing).
/// `base_x`/`base_y` place the glyph baseline in image coords (y-down).
#[allow(clippy::too_many_arguments)]
fn rasterize_glyph(
    contours: &[Vec<(f32, f32)>],
    img: &mut image::RgbaImage,
    base_x: i32,
    base_y: i32,
    color: (u8, u8, u8),
) {
    const SS: i32 = 4; // vertical supersampling factor
    // Edges in image coords (y-down): y_img = base_y - y_font.
    let mut edges: Vec<(f32, f32, f32, f32)> = Vec::new();
    for c in contours {
        for w in c.windows(2) {
            edges.push((
                base_x as f32 + w[0].0,
                base_y as f32 - w[0].1,
                base_x as f32 + w[1].0,
                base_y as f32 - w[1].1,
            ));
        }
        if c.len() >= 2 {
            let (first, last) = (c[0], c[c.len() - 1]);
            edges.push((
                base_x as f32 + last.0,
                base_y as f32 - last.1,
                base_x as f32 + first.0,
                base_y as f32 - first.1,
            ));
        }
    }
    if edges.is_empty() {
        return;
    }
    let min_x = edges
        .iter()
        .map(|e| e.0.min(e.2))
        .fold(f32::INFINITY, f32::min)
        .floor() as i32;
    let max_x = edges
        .iter()
        .map(|e| e.0.max(e.2))
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil() as i32;
    let min_y = edges
        .iter()
        .map(|e| e.1.min(e.3))
        .fold(f32::INFINITY, f32::min)
        .floor() as i32;
    let max_y = edges
        .iter()
        .map(|e| e.1.max(e.3))
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil() as i32;
    let (fr, fg, fb) = color;

    for py in min_y..max_y {
        if py < 0 || py as u32 >= img.height() {
            continue;
        }
        let width = (max_x - min_x + 1).max(0) as usize;
        let mut cov = vec![0.0f32; width];
        for s in 0..SS {
            let y_sample = py as f32 + (s as f32 + 0.5) / SS as f32;
            // Intersections of this subscanline with all edges, with the
            // winding direction (semi-open interval avoids double counts
            // at vertices).
            let mut xs: Vec<(f32, i32)> = Vec::new();
            for &(x0, y0, x1, y1) in &edges {
                if y0 == y1 {
                    continue;
                }
                let (lo, hi) = if y0 < y1 { (y0, y1) } else { (y1, y0) };
                if y_sample >= lo && y_sample < hi {
                    let t = (y_sample - y0) / (y1 - y0);
                    let dir = if y1 > y0 { 1 } else { -1 };
                    xs.push((x0 + t * (x1 - x0), dir));
                }
            }
            xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            // Non-zero winding sweep: fill spans where winding != 0.
            let mut winding: i32 = 0;
            let mut span_start = 0.0f32;
            for &(x, dir) in &xs {
                let prev = winding;
                winding += dir;
                if prev == 0 && winding != 0 {
                    span_start = x;
                } else if prev != 0 && winding == 0 && x > span_start {
                    // Add partial coverage of [span_start, x] to each pixel.
                    let px_start = span_start.floor() as i32;
                    let px_end = x.ceil() as i32;
                    for px in px_start..px_end {
                        let overlap = (x.min(px as f32 + 1.0) - span_start.max(px as f32)).max(0.0);
                        if overlap > 0.0 {
                            let idx = (px - min_x) as usize;
                            if idx < cov.len() {
                                cov[idx] += overlap / SS as f32;
                            }
                        }
                    }
                }
            }
        }
        // Blend the accumulated coverage into the image.
        for (i, c) in cov.iter().enumerate() {
            if *c <= 0.0 {
                continue;
            }
            let px = min_x + i as i32;
            if px < 0 || px as u32 >= img.width() {
                continue;
            }
            let a = (*c * 255.0).min(255.0) as u32;
            let p = img.get_pixel_mut(px as u32, py as u32);
            let inv = 255 - a;
            p.0[0] = ((fr as u32 * a + p.0[0] as u32 * inv) / 255) as u8;
            p.0[1] = ((fg as u32 * a + p.0[1] as u32 * inv) / 255) as u8;
            p.0[2] = ((fb as u32 * a + p.0[2] as u32 * inv) / 255) as u8;
        }
    }
}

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
        use skrifa::outline::DrawSettings;
        use skrifa::prelude::*;
        let font = FontRef::new(data.as_slice()).map_err(|_| "bad font")?;
        let charmap = font.charmap();
        let outlines = font.outline_glyphs();
        for y in 0..h {
            for x in 0..w {
                let cell = &buf[(x, y)];
                let ch_ = cell.symbol().chars().next().unwrap_or(' ');
                if ch_ == ' ' {
                    continue;
                }
                let Some(glyph_id) = charmap.map(ch_) else {
                    continue;
                };
                let Some(glyph) = outlines.get(glyph_id) else {
                    continue;
                };
                let (fr, fg, fb) = rgb_fg(cell.fg);
                let mut pen = FlattenPen::new();
                let settings = DrawSettings::unhinted(Size::new(13.0), LocationRef::default());
                if glyph.draw(settings, &mut pen).is_err() {
                    continue;
                }
                pen.flush();
                rasterize_glyph(
                    &pen.contours,
                    &mut img,
                    x as i32 * cw as i32,
                    y as i32 * ch as i32 + 13,
                    (fr, fg, fb),
                );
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
