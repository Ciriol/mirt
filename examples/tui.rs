//! Interactive TUI (ratatui + crossterm) to explore a mirt multitree.
//!
//! The library stays headless: ratatui/crossterm/image are dev-dependencies,
//! this file only lives in `examples/`.
//!
//! Run with:
//! ```text
//! cargo run --example tui                          # interactive TUI (demo: genealogy)
//! cargo run --example tui -- --demo genealogy      # explicit demo name
//! cargo run --example tui -- --shot out.png        # headless PNG snapshot (CI)
//! ```

#![allow(clippy::unwrap_used)] // examples are allowed to unwrap

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use mirt_core::model::{Graph, Node, Status};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::{Frame, Terminal};
use std::io;

/// Build one of the embedded demo graphs.
fn demo_graph(name: &str) -> Graph {
    match name {
        // pierre & marie -> jean ; claire & paul -> luc ; jean & luc -> anna
        "genealogy" => {
            let mut g: Graph = Graph::new();
            for (id, name) in [
                (1, "pierre"),
                (2, "marie"),
                (3, "jean"),
                (4, "claire"),
                (5, "paul"),
                (6, "luc"),
                (7, "anna"),
            ] {
                g.add_node(Node::new(id, name));
            }
            g.link(1, 3).unwrap();
            g.link(2, 3).unwrap();
            g.link(4, 6).unwrap();
            g.link(5, 6).unwrap();
            g.link(3, 7).unwrap();
            g.link(6, 7).unwrap();
            g.get_mut(3).unwrap().completed = Some(1_700_000_000);
            g.get_mut(7).unwrap().completed = Some(1_750_000_000);
            g
        }
        other => panic!("unknown demo '{other}' (available: genealogy)"),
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

/// Map a ratatui color to RGB for the PNG snapshot.
fn rgb(c: Color) -> (u8, u8, u8) {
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
        Color::Reset => (255, 255, 255),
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
    let scale = 8u32;
    let mut img =
        image::ImageBuffer::<image::Rgba<u8>, Vec<u8>>::new(w as u32 * scale, h as u32 * scale);
    for y in 0..h {
        for x in 0..w {
            let cell = &buf[(x, y)];
            let (r, g, b) = if cell.symbol() == " " {
                rgb(cell.bg)
            } else {
                rgb(cell.fg)
            };
            let pixel = image::Rgba([r, g, b, 255]);
            for dy in 0..scale {
                for dx in 0..scale {
                    img.put_pixel(x as u32 * scale + dx, y as u32 * scale + dy, pixel);
                }
            }
        }
    }
    img.save(path)?;
    println!("PNG snapshot written to {path}");
    Ok(())
}

/// Interactive terminal loop.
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
    let mut demo = "genealogy".to_string();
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
