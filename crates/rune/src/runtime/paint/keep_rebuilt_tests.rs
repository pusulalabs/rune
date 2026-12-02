//! A subtree the view builds again as it was is copied; one built again with any change paints
//! again, and what it paints is what a fresh window paints.
use crate::{Color, Cx, El, Env, Runtime, TextStyle, col, el, row, text};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    None,
    Label,
    LabelColor,
    Fill,
    Border,
    Radius,
    Shadow,
    Pressable,
    Focusable,
    Opacity,
    Help,
}

const CHANGES: [Change; 10] = [
    Change::Label,
    Change::LabelColor,
    Change::Fill,
    Change::Border,
    Change::Radius,
    Change::Shadow,
    Change::Pressable,
    Change::Focusable,
    Change::Opacity,
    Change::Help,
];

fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color { r, g, b, a: 1.0 }
}

struct Toolbar {
    count: u32,
    change: Change,
    pressed: u32,
}

fn tool(i: usize, change: Change) -> El {
    let changed = i == 2;
    let on = |c: Change| changed && change == c;
    let mut b = el()
        .key(format!("tool-{i}"))
        .size(64.0, 28.0)
        .center()
        .radius(if on(Change::Radius) { 9.0 } else { 4.0 })
        .fill(if on(Change::Fill) {
            rgb(0.8, 0.2, 0.2)
        } else {
            rgb(0.2, 0.2, 0.25)
        })
        .child(
            text(if on(Change::Label) {
                "Changed".to_string()
            } else {
                format!("Tool {i}")
            })
            .key("label")
            .font(TextStyle::new(12.0, 400.0))
            .color(if on(Change::LabelColor) {
                rgb(1.0, 0.8, 0.0)
            } else {
                Color::WHITE
            }),
        );
    if on(Change::Border) {
        b = b.border(2.0, rgb(0.0, 0.6, 1.0));
    }
    if on(Change::Shadow) {
        b = b.shadow(4.0, 8.0, Color::BLACK);
    }
    if on(Change::Pressable) {
        b = b.on_press(|s: &mut Toolbar| s.pressed += 1);
    }
    if on(Change::Focusable) {
        b = b.focusable(true);
    }
    if on(Change::Opacity) {
        b = b.opacity(0.5);
    }
    if on(Change::Help) {
        b = b.help("A tool");
    }
    b
}

/// A toolbar built on every view run, not in a `memo`, beside a counter that changes.
fn view(s: &Toolbar, _: &mut Cx<Toolbar>) -> El {
    let tools = (0..5).fold(row().key("toolbar").gap(4.0), |r, i| {
        r.child(tool(i, s.change))
    });
    col()
        .w_full()
        .h_full()
        .padding(8.0)
        .gap(8.0)
        .instant_changes()
        .child(
            text(format!("count {}", s.count))
                .key("count")
                .font(TextStyle::new(12.0, 400.0)),
        )
        .child(tools)
}

fn runtime(count: u32, change: Change) -> Runtime<Toolbar> {
    let mut rt = Runtime::new(
        Toolbar {
            count,
            change,
            pressed: 0,
        },
        view,
        (400.0, 120.0),
        Env::new(true, 2.0),
    );
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

fn settle(rt: &mut Runtime<Toolbar>) {
    for _ in 0..90 {
        rt.frame(1.0 / 60.0);
    }
}

fn index(rt: &Runtime<Toolbar>, key: &str) -> usize {
    rt.core()
        .tree
        .nodes
        .iter()
        .position(|n| n.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no {key}"))
}

/// What a paint drew, apart from where the glyph atlas happened to pack the glyphs.
fn drawn(rt: &Runtime<Toolbar>) -> Vec<String> {
    rt.core()
        .instances
        .iter()
        .map(|q| {
            format!(
                "{:?}",
                (
                    q.rect,
                    q.radii,
                    q.fill,
                    q.border,
                    q.params,
                    [q.uv[2], q.uv[3]],
                    q.clip,
                    q.fade
                )
            )
        })
        .collect()
}

#[test]
fn a_toolbar_the_view_built_again_as_it_was_is_copied() {
    let mut rt = runtime(0, Change::None);
    let toolbar = index(&rt, "toolbar");
    let epochs: Vec<u32> = rt.core().tree.nodes[toolbar..]
        .iter()
        .map(|n| n.epoch)
        .collect();
    rt.update(|s, _| s.count += 1);
    rt.frame(1.0 / 60.0);
    let k = &rt.core().paint.keep;
    assert!(k.on, "paint keeps what it can");
    assert_eq!(k.check_mismatches, 0);
    let subtree = k.end[toolbar] as usize - toolbar;
    assert!(k.clean[toolbar], "the toolbar is as it was");
    assert!(
        k.kept >= subtree,
        "its {subtree} nodes are copied, not painted: {} copied",
        k.kept
    );
    let kept: Vec<u32> = rt.core().tree.nodes[toolbar..]
        .iter()
        .map(|n| n.epoch)
        .collect();
    assert_eq!(kept, epochs, "each of its nodes kept its epoch");
    assert!(
        !k.clean[index(&rt, "count")],
        "the counter that changed paints again"
    );
    assert_eq!(
        drawn(&rt),
        drawn(&runtime(1, Change::None)),
        "and the window paints as a fresh one"
    );
}

#[test]
fn a_node_built_again_with_any_change_paints_again() {
    for change in CHANGES {
        let mut rt = runtime(0, Change::None);
        rt.update(move |s, _| s.change = change);
        rt.frame(1.0 / 60.0);
        let k = &rt.core().paint.keep;
        assert_eq!(k.check_mismatches, 0, "{change:?}");
        let changed = index(&rt, "tool-2");
        assert!(
            !k.clean[changed],
            "{change:?}: the changed tool paints again"
        );
        assert!(
            k.clean[index(&rt, "tool-0")],
            "{change:?}: an unchanged one is copied"
        );
        // A colour the change set going lands before the two are compared.
        settle(&mut rt);
        let mut fresh = runtime(0, change);
        settle(&mut fresh);
        assert_eq!(rt.core().paint.keep.check_mismatches, 0, "{change:?}");
        assert_eq!(
            drawn(&rt),
            drawn(&fresh),
            "{change:?}: it paints as a fresh window does"
        );
    }
}

#[test]
fn a_handler_a_rebuilt_node_gains_takes_presses() {
    let mut rt = runtime(0, Change::None);
    rt.update(|s, _| s.change = Change::Pressable);
    rt.frame(1.0 / 60.0);
    let (x, y) = rt.find("tool-2").expect("the tool shows");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.pressed, 1, "its hit region is the new node's");
    rt.update(|s, _| s.change = Change::None);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.pressed, 1, "and goes when the handler does");
}
