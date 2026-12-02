//! Commit scope bench: what one commit costs a desktop window of about 700 elements when only
//! part of it changed. Headless, no window, no GPU: it times the runtime's frame, not uploading
//! or presenting it.
//!
//! The window is a CAD app's shape: a title bar, a ribbon of tool groups built on every view
//! run, a layer list with a search field and a properties panel in docks (each in a `memo`), a
//! row of drawing tabs, a canvas and a status bar.
//!
//! - `typing`: a key in the layer search per frame (six characters typed, then erased); the
//!   field and the layer rows' memo change, the rest of the window is built as it was.
//! - `hover`: the pointer crosses the ribbon's tool buttons, 4 points per frame; nothing
//!   commits, and a button's hover fill comes and goes.
//! - `resize`: the window grows or shrinks by 4 points a side per frame; nothing but sizes
//!   change.
//! - `idle`: frames with nothing to commit.
//!
//! `--icons` gives the window about 180 multicolour icons, as an app that rasterizes its SVG
//! artwork into [`Pixels`] draws them: a 32-point one on every ribbon tool, four 16-point ones
//! in each ribbon group, and 14-point ones in the menus, dock tabs, layer rows and status bar.
//! The stencil ones (layer rows, status bar) are tinted. Each is rasterized once per size and
//! shared by every view run, as an icon cache hands them out.
//!
//! cargo build --profile perf -p rune --example commit_scope --features frame-profile
//! target/perf/examples/commit_scope [--samples 9] [--memo-ribbon] [--icons] [--only hover]
//!
//! With `RUNE_PAINT_KEEP_LOG=1`, the measured frames of each sample sit between
//! `commit_scope: measure <scenario>` and `commit_scope: measured` lines on stderr, so the
//! share of nodes paint copied can be read from the log lines between them.
//!
//! Prints `METRIC scenario=.. metric=.. median=.. p95=..` over samples: `commits` in the
//! measured frames, `cpu_p50_ms` and `cpu_mean_ms` (thread CPU per frame), and each phase's
//! mean CPU per frame (`view_ms`, `commit_ms`, `layout_ms`, `text_ms`, `paint_ms`,
//! `apply_ms`; commit holds view, layout, text and apply, layout holds text, so don't sum
//! them), `allocations` per frame and the window's `elements`.
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use rune::{
    Color, Cx, El, Env, Key, KeyEvent, Mods, Pixels, Runtime, TextEdit, TextStyle, col, el, memo,
    row, text, text_input,
};

#[global_allocator]
static ALLOC: procwatch::alloc::Counting = procwatch::alloc::Counting::system();

/// `--memo-ribbon`: the ribbon in a `memo` keyed by the active tool, as an app can put it.
static MEMO_RIBBON: AtomicBool = AtomicBool::new(false);
/// `--icons`: multicolour icons throughout the window.
static ICONS: AtomicBool = AtomicBool::new(false);

const SIZE: (f32, f32) = (1440.0, 900.0);
const FRAMES: usize = 60;
const LAYERS: usize = 40;
const PROPERTIES: usize = 30;

const UI: TextStyle = TextStyle::new(12.0, 400.0);
const PANEL: Color = Color {
    r: 0.09,
    g: 0.09,
    b: 0.1,
    a: 1.0,
};
const RAISED: Color = Color {
    r: 0.13,
    g: 0.13,
    b: 0.14,
    a: 1.0,
};
const LINE: Color = Color {
    r: 0.2,
    g: 0.2,
    b: 0.22,
    a: 1.0,
};
const INK: Color = Color {
    r: 0.9,
    g: 0.9,
    b: 0.92,
    a: 1.0,
};
const MUTED: Color = Color {
    r: 0.6,
    g: 0.6,
    b: 0.64,
    a: 1.0,
};

struct Window {
    search: TextEdit,
    tool: usize,
    selection: u64,
}

fn label(s: impl Into<String>, color: Color) -> El {
    text(s.into()).font(UI).color(color)
}

thread_local! {
    /// Rasterized artwork by (design, side in pixels): every view run draws the same handles.
    static ARTWORK: RefCell<HashMap<(usize, u32), Pixels>> = RefCell::new(HashMap::new());
}

/// Design `n` at `side` pixels: a rounded tile, a disc and a bar in three of a palette's
/// colours over a transparent ground, with soft edges, as a rasterized SVG icon is.
fn artwork(n: usize, side: u32) -> Pixels {
    ARTWORK.with(|cache| {
        cache
            .borrow_mut()
            .entry((n, side))
            .or_insert_with(|| {
                const PALETTE: [[f32; 3]; 6] = [
                    [0.93, 0.33, 0.24],
                    [0.25, 0.6, 0.95],
                    [0.98, 0.78, 0.2],
                    [0.3, 0.78, 0.45],
                    [0.7, 0.45, 0.9],
                    [0.95, 0.95, 0.97],
                ];
                let s = side as f32;
                let (a, b, c) = (
                    PALETTE[n % 6],
                    PALETTE[(n / 6 + 1) % 6],
                    PALETTE[(n / 36 + 3) % 6],
                );
                let mut rgba = Vec::with_capacity((side * side * 4) as usize);
                for y in 0..side {
                    for x in 0..side {
                        let (px, py) = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
                        let cover = |d: f32| (0.5 - d * s).clamp(0.0, 1.0);
                        let tile = cover((px - 0.5).abs().max((py - 0.5).abs()) - 0.42);
                        let disc = cover(((px - 0.62).powi(2) + (py - 0.38).powi(2)).sqrt() - 0.2);
                        let bar = cover((px - 0.35).abs().max((py - 0.7).abs() * 3.0) - 0.22);
                        let mut out = [0.0f32; 4];
                        for (color, alpha) in [(a, tile * 0.85), (b, disc), (c, bar)] {
                            for k in 0..3 {
                                out[k] = color[k] * alpha + out[k] * (1.0 - alpha);
                            }
                            out[3] = alpha + out[3] * (1.0 - alpha);
                        }
                        let unpremultiply = if out[3] > 0.0 { 1.0 / out[3] } else { 0.0 };
                        for k in 0..3 {
                            rgba.push((out[k] * unpremultiply * 255.0).round() as u8);
                        }
                        rgba.push((out[3] * 255.0).round() as u8);
                    }
                }
                let pixels = Pixels::new();
                pixels.set(side, side, rgba);
                pixels
            })
            .clone()
    })
}

/// Design `n` at `pt` points, or nothing without `--icons`.
fn icon(n: usize, pt: f32) -> Option<El> {
    ICONS
        .load(Ordering::Relaxed)
        .then(|| el().size(pt, pt).pixels(&artwork(n, pt.ceil() as u32)))
}

/// A stencil icon: one design's alpha in `color`.
fn stencil(n: usize, pt: f32, color: Color) -> Option<El> {
    icon(n, pt).map(|e| e.pixels_tint(color))
}

fn with(parent: El, child: Option<El>) -> El {
    match child {
        Some(child) => parent.child(child),
        None => parent,
    }
}

fn title_bar() -> El {
    let menus = [
        "File", "Edit", "View", "Draw", "Modify", "Layers", "Tools", "Help",
    ];
    let mut bar = row()
        .key("title")
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .fill(PANEL);
    for (n, m) in menus.into_iter().enumerate() {
        let item = row()
            .key(format!("menu-{m}"))
            .h(24.0)
            .px(8.0)
            .gap(4.0)
            .center_y()
            .radius(4.0)
            .hover_fill(RAISED)
            .on_press(|_: &mut Window| {});
        bar = bar.child(with(item, icon(100 + n, 14.0)).child(label(m, INK)));
    }
    bar.child(el().grow(1.0))
        .child(label("survey.ncz — 162,369 objects", MUTED))
}

/// Built on every view run, as an app's toolbar whose inputs are many and small often is.
fn ribbon(tool: usize) -> El {
    let mut tabs = row()
        .key("ribbon-tabs")
        .w_full()
        .h(28.0)
        .px(8.0)
        .gap(16.0)
        .center_y();
    for t in [
        "Home", "Draw", "Annotate", "Survey", "Insert", "View", "Output",
    ] {
        tabs = tabs.child(
            el().key(format!("rtab-{t}"))
                .h_full()
                .center()
                .on_press(|_: &mut Window| {})
                .child(label(t, INK)),
        );
    }
    let mut groups = row().key("ribbon-groups").w_full().h(84.0).px(8.0).gap(6.0);
    for g in 0..8 {
        let mut buttons = row().gap(2.0);
        for b in 0..6 {
            let i = g * 6 + b;
            let active = i == tool;
            buttons = buttons.child(
                col()
                    .key(format!("tool-{i}"))
                    .w(44.0)
                    .h(56.0)
                    .center()
                    .gap(4.0)
                    .radius(4.0)
                    .fill(if active { RAISED } else { Color::TRANSPARENT })
                    .hover_fill(RAISED)
                    .on_press(move |s: &mut Window| s.tool = i)
                    .child(icon(i, 32.0).unwrap_or_else(|| {
                        el().size(20.0, 20.0)
                            .radius(3.0)
                            .fill(if active { INK } else { MUTED })
                    }))
                    .child(label(format!("Tool {i}"), INK)),
            );
        }
        if ICONS.load(Ordering::Relaxed) {
            let mut small = col().gap(2.0);
            for b in 0..4 {
                let n = 48 + g * 4 + b;
                small = small.child(
                    el().key(format!("small-{n}"))
                        .size(20.0, 20.0)
                        .center()
                        .radius(3.0)
                        .hover_fill(RAISED)
                        .on_press(|_: &mut Window| {})
                        .child(icon(n, 16.0).unwrap_or_else(el)),
                );
            }
            buttons = buttons.child(small);
        }
        groups = groups.child(
            col()
                .key(format!("group-{g}"))
                .h_full()
                .px(4.0)
                .gap(2.0)
                .border_sides([0.0, 1.0, 0.0, 0.0], LINE)
                .child(buttons)
                .child(label(format!("Group {g}"), MUTED)),
        );
    }
    col()
        .key("ribbon")
        .w_full()
        .fill(PANEL)
        .child(tabs)
        .child(groups)
}

fn layer_row(i: usize) -> El {
    row()
        .key(format!("layer-{i}"))
        .w_full()
        .h(26.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .hover_fill(RAISED)
        .on_press(|_: &mut Window| {})
        .child(el().size(12.0, 12.0).radius(2.0).fill(Color {
            r: (i % 7) as f32 / 7.0,
            g: 0.5,
            b: 0.4,
            a: 1.0,
        }))
        .child(
            el().key("eye")
                .size(16.0, 16.0)
                .center()
                .on_press(|_: &mut Window| {})
                .child(
                    stencil(200, 14.0, MUTED).unwrap_or_else(|| el().size(10.0, 10.0).fill(MUTED)),
                ),
        )
        .child(
            el().key("lock")
                .size(16.0, 16.0)
                .center()
                .on_press(|_: &mut Window| {})
                .child(
                    stencil(201, 14.0, MUTED).unwrap_or_else(|| el().size(10.0, 10.0).fill(MUTED)),
                ),
        )
        .child(label(format!("LAYER_{i:02}_SURVEY"), INK).grow(1.0))
        .child(label(format!("{}", i * 137 % 4000), MUTED))
}

/// The field is outside the memo: its text, caret and focus change on every key. The rows are
/// in it, built again when the query changes.
fn layers(s: &Window) -> El {
    let query = s.search.text.to_lowercase();
    let rows = memo("layer-rows", query.clone(), || {
        (0..LAYERS)
            .filter(|i| format!("layer_{i:02}_survey").contains(&query))
            .fold(col().w_full(), |c, i| c.child(layer_row(i)))
    });
    col()
        .key("layers")
        .w_full()
        .h_full()
        .child(
            row()
                .w_full()
                .h(28.0)
                .px(8.0)
                .center_y()
                .child(label("Layers", INK)),
        )
        .child(
            el().w_full().px(8.0).py(4.0).child(
                text_input(&s.search, UI)
                    .single_line()
                    .key("layer-search")
                    .w_full()
                    .h(24.0)
                    .on_edit(|s: &mut Window| &mut s.search),
            ),
        )
        .child(rows)
}

fn properties(s: &Window) -> El {
    memo("properties", s.selection, || {
        (0..PROPERTIES).fold(
            col().w_full().child(
                row()
                    .w_full()
                    .h(28.0)
                    .px(8.0)
                    .center_y()
                    .child(label("Properties", INK)),
            ),
            |c, i| {
                c.child(
                    row()
                        .key(format!("prop-{i}"))
                        .w_full()
                        .h(24.0)
                        .px(8.0)
                        .gap(8.0)
                        .center_y()
                        .child(label(format!("Property {i}"), MUTED).w(110.0))
                        .child(
                            el().grow(1.0)
                                .h(20.0)
                                .px(6.0)
                                .center_y()
                                .radius(3.0)
                                .fill(RAISED)
                                .child(label(format!("{:.3}", i as f64 * 1.25), INK)),
                        ),
                )
            },
        )
    })
}

fn dock(key: &str, width: f32, content: El) -> El {
    let mut tabs = row()
        .key("dock-tabs")
        .w_full()
        .h(28.0)
        .gap(12.0)
        .px(8.0)
        .center_y();
    for (n, t) in ["Layers", "Blocks", "Styles"].into_iter().enumerate() {
        let tab = with(row().gap(4.0).center_y(), icon(110 + n, 14.0));
        tabs = tabs.child(tab.child(label(t, if n == 0 { INK } else { MUTED })));
    }
    col()
        .key(key.to_string())
        .w(width)
        .h_full()
        .fill(PANEL)
        .border_sides([0.0, 1.0, 0.0, 1.0], LINE)
        .child(tabs)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .clip_rounded(0.0)
                .child(content),
        )
}

fn status_bar() -> El {
    let mut bar = row()
        .key("status")
        .w_full()
        .h(24.0)
        .px(8.0)
        .gap(12.0)
        .center_y()
        .fill(PANEL);
    for (n, s) in [
        "Y 412345.678",
        "X 4567890.123",
        "Z 0.000",
        "ITRF96 / TM33",
        "Snap",
        "Ortho",
        "Grid",
        "1:1000",
    ]
    .into_iter()
    .enumerate()
    {
        let item = row()
            .h(18.0)
            .px(6.0)
            .gap(4.0)
            .center_y()
            .radius(3.0)
            .hover_fill(RAISED)
            .on_press(|_: &mut Window| {});
        bar = bar.child(with(item, stencil(120 + n, 14.0, MUTED)).child(label(s, MUTED)));
    }
    bar
}

fn view(s: &Window, cx: &mut Cx<Window>) -> El {
    let (w, _) = cx.window_size();
    let dock_w = (w * 0.18).clamp(220.0, 320.0);
    let mut tabs = row()
        .key("drawing-tabs")
        .w_full()
        .h(30.0)
        .gap(2.0)
        .px(4.0)
        .fill(PANEL);
    for t in 0..5 {
        tabs = tabs.child(
            row()
                .key(format!("dtab-{t}"))
                .h_full()
                .px(10.0)
                .gap(6.0)
                .center_y()
                .fill(if t == 0 { RAISED } else { PANEL })
                .on_press(|_: &mut Window| {})
                .child(label(format!("Drawing {t}.ncz"), INK))
                .child(el().size(14.0, 14.0).radius(7.0).hover_fill(LINE)),
        );
    }
    let centre = col()
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .child(tabs)
        .child(
            el().key("canvas")
                .w_full()
                .grow(1.0)
                .fill(Color::BLACK)
                .on_press(|_: &mut Window| {}),
        )
        .child(status_bar());
    col()
        .w_full()
        .h_full()
        .fill(Color::BLACK)
        .child(title_bar())
        .child(if MEMO_RIBBON.load(Ordering::Relaxed) {
            memo("ribbon", s.tool, || ribbon(s.tool))
        } else {
            ribbon(s.tool)
        })
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(dock("left-dock", dock_w, layers(s)))
                .child(centre)
                .child(dock("right-dock", dock_w, properties(s))),
        )
}

#[derive(Clone, Copy)]
enum Scenario {
    Typing,
    Hover,
    Resize,
    Idle,
}

const SCENARIOS: [(Scenario, &str); 4] = [
    (Scenario::Typing, "typing"),
    (Scenario::Hover, "hover"),
    (Scenario::Resize, "resize"),
    (Scenario::Idle, "idle"),
];
const METRICS: &[&str] = &[
    "commits",
    "cpu_p50_ms",
    "cpu_mean_ms",
    "view_ms",
    "commit_ms",
    "layout_ms",
    "text_ms",
    "paint_ms",
    "apply_ms",
    "allocations",
    "elements",
];

fn sample(scenario: Scenario, name: &str) -> Vec<f64> {
    let window = Window {
        search: TextEdit::new(""),
        tool: 3,
        selection: 1,
    };
    let mut rt = Runtime::new(window, view, SIZE, Env::new(true, 1.0));
    rt.check_live_only(false);
    for _ in 0..240 {
        if !rt.frame(1.0 / 120.0) {
            break;
        }
    }
    let find = |rt: &Runtime<Window>, key: &str| {
        rt.find(key).unwrap_or_else(|| {
            eprintln!("commit_scope: {key} isn't shown");
            std::process::exit(2);
        })
    };
    if let Scenario::Typing = scenario {
        let (x, y) = find(&rt, "layer-search");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..60 {
            if !rt.frame(1.0 / 120.0) {
                break;
            }
        }
    }
    // Along the ribbon's tool buttons, from the first one's centre.
    let (hover_x, hover_y) = find(&rt, "tool-0");
    if let Scenario::Hover = scenario {
        rt.pointer_move(hover_x, hover_y);
        for _ in 0..60 {
            if !rt.frame(1.0 / 120.0) {
                break;
            }
        }
    }
    let elements = rt.elements().len() as f64;
    let commits0 = rt.stats.commits;
    rune::take_frame_phases();
    let mut cpu = Vec::with_capacity(FRAMES);
    let mut allocations = 0.0;
    // Six characters typed, then erased one by one: every key changes the query.
    let keys = ["l", "a", "y", "e", "r", "_"];
    let marks = std::env::var_os("RUNE_PAINT_KEEP_LOG").is_some();
    if marks {
        eprintln!("commit_scope: measure {name}");
    }
    for i in 0..FRAMES {
        let (alloc0, cpu0) = (
            procwatch::alloc::thread_allocations(),
            rune::thread_cpu_ms(),
        );
        match scenario {
            Scenario::Typing => {
                let key = if (i / 6) % 2 == 0 {
                    Key::Text(keys[i % 6].into())
                } else {
                    Key::Backspace
                };
                rt.key(KeyEvent {
                    key,
                    mods: Mods::default(),
                });
            }
            Scenario::Hover => {
                rt.pointer_move(hover_x + 4.0 * (i + 1) as f32, hover_y);
            }
            Scenario::Resize => {
                let step = if (i / 15) % 2 == 0 { 4.0 } else { -4.0 };
                let k = (i % 15) as f32 + 1.0;
                rt.set_viewport((SIZE.0 + step * k, SIZE.1 + step * k), 1.0);
            }
            Scenario::Idle => {}
        }
        rt.frame(1.0 / 120.0);
        cpu.push(rune::thread_cpu_ms() - cpu0);
        allocations += (procwatch::alloc::thread_allocations() - alloc0) as f64;
    }
    if marks {
        eprintln!("commit_scope: measured");
    }
    let phases = rune::take_frame_phases();
    let mean = cpu.iter().sum::<f64>() / FRAMES as f64;
    cpu.sort_by(f64::total_cmp);
    let per_frame = |p: usize| phases[rune::PHASES + p] / FRAMES as f64;
    vec![
        (rt.stats.commits - commits0) as f64,
        cpu[FRAMES / 2],
        mean,
        per_frame(0),
        per_frame(1),
        per_frame(2),
        per_frame(3),
        per_frame(4),
        per_frame(5),
        allocations / FRAMES as f64,
        elements,
    ]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let samples: usize = value("--samples").and_then(|s| s.parse().ok()).unwrap_or(9);
    MEMO_RIBBON.store(args.iter().any(|a| a == "--memo-ribbon"), Ordering::Relaxed);
    ICONS.store(args.iter().any(|a| a == "--icons"), Ordering::Relaxed);
    let only = value("--only");
    if let Some(only) = &only
        && !SCENARIOS.iter().any(|(_, name)| name == only)
    {
        eprintln!("commit_scope: no scenario {only}");
        std::process::exit(2);
    }
    if cfg!(debug_assertions) {
        eprintln!("commit_scope: debug build; time a --profile perf build");
    }
    let mut rows: [Vec<Vec<f64>>; 4] = Default::default();
    // One warm-up of each, then rotate the order so heat and caches favour no scenario.
    for s in 0..=samples {
        for k in 0..SCENARIOS.len() {
            let j = (k + s) % SCENARIOS.len();
            if only.as_ref().is_some_and(|only| only != SCENARIOS[j].1) {
                continue;
            }
            let row = sample(SCENARIOS[j].0, SCENARIOS[j].1);
            if s > 0 {
                rows[j].push(row);
            }
        }
    }
    for (j, rows) in rows.iter().enumerate() {
        if rows.is_empty() {
            continue;
        }
        for (m, name) in METRICS.iter().enumerate() {
            let mut v: Vec<f64> = rows.iter().map(|r| r[m]).collect();
            v.sort_by(f64::total_cmp);
            let p95 = v[((v.len() - 1) as f64 * 0.95).round() as usize];
            println!(
                "METRIC scenario={} metric={name} median={:.4} p95={p95:.4} n={}",
                SCENARIOS[j].1,
                v[v.len() / 2],
                v.len()
            );
        }
    }
}
