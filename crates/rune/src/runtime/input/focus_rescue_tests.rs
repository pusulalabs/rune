//! `Cx::no_focus_rescue`: focus ends with the element that held it.
use super::*;

#[test]
fn without_a_rescue_focus_ends_when_its_element_leaves_or_is_disabled() {
    #[derive(Default)]
    struct Panel {
        rescue: bool,
        field: bool,
        apply: bool,
        disabled: bool,
        text: crate::TextEdit,
    }
    fn view(s: &Panel, cx: &mut Cx<Panel>) -> El {
        if !s.rescue {
            cx.no_focus_rescue();
        }
        col()
            .size(200.0, 200.0)
            .children(s.field.then(|| {
                crate::text_input(&s.text, crate::TextStyle::new(14.0, 400.0))
                    .key("field")
                    .size(200.0, 30.0)
                    .on_edit(|s: &mut Panel| &mut s.text)
            }))
            .children(s.apply.then(|| button("apply").disabled(s.disabled)))
            .child(button("status"))
    }
    let runtime = |rescue: bool| {
        let mut rt = Runtime::new(
            Panel {
                rescue,
                field: true,
                apply: true,
                ..Panel::default()
            },
            view,
            (200.0, 200.0),
            Env::new(true, 1.0),
        );
        rt.set_tab_visits_controls(true);
        rt.frame(0.0);
        rt
    };
    let mut rt = runtime(true);
    rt.update(|_, tx| tx.focus("apply", true));
    rt.frame(0.0);
    rt.update(|s, tx| {
        tx.instant();
        s.apply = false;
    });
    rt.frame(0.0);
    assert_eq!(
        focused(&rt),
        "status",
        "by default a neighbour takes the keyboard"
    );

    let mut rt = runtime(false);
    rt.update(|_, tx| tx.focus("apply", true));
    rt.frame(0.0);
    rt.update(|s, tx| {
        tx.instant();
        s.apply = false;
    });
    rt.frame(0.0);
    assert!(!rt.has_focus(), "a removed button takes focus with it");

    let mut rt = runtime(false);
    rt.update(|s, tx| {
        s.apply = true;
        tx.focus("apply", true);
    });
    rt.frame(0.0);
    rt.update(|s, _| s.disabled = true);
    rt.frame(0.0);
    assert!(
        !rt.has_focus(),
        "a button disabled while focused keeps no focus and hands none on"
    );

    let mut rt = runtime(false);
    press(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "field");
    press(&mut rt, Key::Escape);
    rt.update(|s, tx| {
        tx.instant();
        s.field = false;
    });
    rt.frame(0.0);
    assert!(
        !rt.has_focus(),
        "a field Escape blurred hands nothing on when it leaves"
    );
}
