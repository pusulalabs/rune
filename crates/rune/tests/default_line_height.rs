//! `rune::set_default_line_height` changes the process's text layout, so it runs in a test
//! binary of its own: tests elsewhere lay text out at the 1.25 default in parallel.

use rune::{Cx, El, Env, Runtime, TextEdit, TextStyle, col, text, text_input};

struct S {
    field: TextEdit,
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let style = TextStyle::new(10.0, 400.0);
    col()
        .w(400.0)
        .child(text("One line").key("line").font(style))
        .child(text("First\nSecond").key("two").font(style))
        .child(text("Own").key("own").font(style.lh(16.0)))
        .child(
            text_input(&s.field, style)
                .key("field")
                .w(200.0)
                .on_edit(|s: &mut S| &mut s.field),
        )
}

fn heights() -> [f32; 4] {
    let mut rt = Runtime::new(
        S {
            field: TextEdit::new("typed"),
        },
        view,
        (400.0, 300.0),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    ["line", "two", "own", "field"].map(|key| {
        rt.presented(key)
            .unwrap_or_else(|| panic!("missing {key}"))
            .0[3]
    })
}

#[test]
fn text_without_a_line_height_lays_out_at_the_apps_ratio() {
    assert_eq!(rune::default_line_height(), 1.25);
    assert_eq!(heights(), [12.5, 25.0, 16.0, 12.5], "1.25 by default");
    rune::set_default_line_height(1.3);
    assert_eq!(rune::default_line_height(), 1.3);
    assert_eq!(
        heights(),
        [13.0, 26.0, 16.0, 13.0],
        "1.3 once the app asks, and a style's own stays"
    );
    rune::set_default_line_height(f32::NAN);
    rune::set_default_line_height(0.0);
    assert_eq!(
        rune::default_line_height(),
        1.3,
        "a ratio that isn't finite and positive is ignored"
    );
}
