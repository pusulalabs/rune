//! `same_paint` on nodes flattened from elements: equal for the same element built twice,
//! unequal for each kind of change paint reads.
use super::*;
use crate::{Color, Cx, El, Env, Runtime, TextStyle, col, el, text};

struct Pick {
    variant: usize,
}

const VARIANTS: usize = 9;

/// The element variant `n`: 0 is the plain one, each other differs from it in one thing paint
/// reads.
fn button(n: usize) -> El {
    let mut b = el()
        .key("b")
        .size(60.0, 24.0)
        .radius(4.0)
        .fill(Color {
            r: 0.2,
            g: 0.2,
            b: 0.2,
            a: 1.0,
        })
        .on_press(|_: &mut Pick| {});
    match n {
        1 => b = b.radius(6.0),
        2 => b = b.border(1.0, Color::WHITE),
        3 => b = b.hover_fill(Color::WHITE),
        4 => b = b.focusable(true),
        5 => b = b.on_double_press(|_: &mut Pick| {}),
        6 => b = b.shadow(2.0, 4.0, Color::BLACK),
        7 => b = b.label("Plain"),
        8 => b = b.help("Help"),
        _ => {}
    }
    b
}

fn view(s: &Pick, _: &mut Cx<Pick>) -> El {
    col().size(200.0, 100.0).child(button(s.variant)).child(
        text(format!("label {}", s.variant.min(1)))
            .key("t")
            .font(TextStyle::new(12.0, 400.0)),
    )
}

fn node(variant: usize, key: &str) -> Node {
    let mut rt = Runtime::new(Pick { variant }, view, (200.0, 100.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.core()
        .tree
        .nodes
        .iter()
        .find(|n| n.key.as_deref() == Some(key))
        .cloned()
        .unwrap_or_else(|| panic!("no {key}"))
}

#[test]
fn the_same_element_built_twice_paints_the_same() {
    assert!(same_paint(&node(0, "b"), &node(0, "b")));
    assert!(
        same_paint(&node(0, "t"), &node(0, "t")),
        "the same text, laid out alike"
    );
}

#[test]
fn each_change_paint_reads_tells_two_nodes_apart() {
    let plain = node(0, "b");
    for variant in 1..VARIANTS {
        assert!(
            !same_paint(&plain, &node(variant, "b")),
            "variant {variant}"
        );
    }
    assert!(!same_paint(&node(0, "t"), &node(1, "t")), "another text");
}
