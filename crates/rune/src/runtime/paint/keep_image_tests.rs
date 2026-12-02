//! A node that draws a still image from the atlas is copied while the image, its atlas slot and
//! everything the node inherits are as they were, and painted again whenever any of them is not.
//!
//! Each test runs twice: as debug builds paint (a copy painted again and checked against the
//! last paint) and as release builds do (`force_copy`: the copy is made), and checks what the
//! window shows against a window that painted everything.
use super::NONE;
use crate::render::{Instance, KIND_IMAGE};
use crate::{Color, Cx, El, Env, Pixels, Runtime, ScrollSpec, TextStyle, col, el, row, text};

const SCALE: f32 = 2.0;
const SIZE: (f32, f32) = (240.0, 80.0);
const RED: [u8; 4] = [220, 40, 30, 255];
const GREEN: [u8; 4] = [30, 200, 60, 255];
const BLUE: [u8; 4] = [40, 90, 230, 255];
const DARK: Color = Color {
    r: 0.1,
    g: 0.1,
    b: 0.1,
    a: 1.0,
};
const LIGHT: Color = Color {
    r: 0.9,
    g: 0.9,
    b: 0.9,
    a: 1.0,
};

struct Bar {
    count: u32,
    icons: Vec<Pixels>,
    tint: Color,
    fade: f32,
}

/// `side` × `side` pixels of one colour, as `Pixels::set` takes them.
fn solid(side: u32, rgba: [u8; 4]) -> Pixels {
    let pixels = Pixels::new();
    pixels.set(side, side, rgba.repeat((side * side) as usize));
    pixels
}

fn bar() -> Bar {
    Bar {
        count: 0,
        icons: vec![solid(32, RED), solid(32, GREEN), solid(32, BLUE)],
        tint: LIGHT,
        fade: 1.0,
    }
}

/// A counter that changes beside a bar of icons that doesn't; the second icon is a stencil
/// tinted as the theme says.
fn view(s: &Bar, _: &mut Cx<Bar>) -> El {
    let icons = s.icons.iter().enumerate().fold(
        row().key("bar").gap(4.0).opacity(s.fade),
        |r, (i, pixels)| {
            let icon = el()
                .key(format!("icon-{i}"))
                .size(16.0, 16.0)
                .pixels(pixels);
            r.child(if i == 1 {
                icon.pixels_tint(s.tint)
            } else {
                icon
            })
        },
    );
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
        .child(icons)
}

fn runtime(state: Bar, force_copy: bool) -> Runtime<Bar> {
    let mut rt = Runtime::new(state, view, SIZE, Env::new(true, SCALE));
    rt.core_mut().paint.keep.force_copy = force_copy;
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

/// A window that paints everything, showing what `rt` shows.
fn fresh(rt: &Runtime<Bar>) -> Runtime<Bar> {
    let s = &rt.state;
    let state = Bar {
        count: s.count,
        icons: s.icons.clone(),
        tint: s.tint,
        fade: s.fade,
    };
    let mut fresh = Runtime::new(state, view, SIZE, Env::new(true, rt.core().env.scale));
    fresh.core_mut().paint.keep.off_once = true;
    fresh.frame(1.0 / 60.0);
    fresh
}

fn index(rt: &Runtime<Bar>, key: &str) -> usize {
    rt.core()
        .tree
        .nodes
        .iter()
        .position(|n| n.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no {key}"))
}

/// Whether the last paint copied node `key` (or, in a debug build, would have): it lies in a
/// subtree checked against its copy.
fn copied(rt: &Runtime<Bar>, key: &str) -> bool {
    let i = index(rt, key);
    let k = &rt.core().paint.keep;
    (0..=i).any(|r| k.verify[r] != NONE && i < k.end[r] as usize)
}

/// The image instance node `key` drew in the last paint.
fn image(rt: &Runtime<Bar>, key: &str) -> Option<Instance> {
    let i = index(rt, key);
    let rec = rt.core().paint.keep.recs[i];
    rt.core().instances[rec.inst[0] as usize..rec.inst[1] as usize]
        .iter()
        .find(|q| q.params[1] == KIND_IMAGE)
        .copied()
}

/// The atlas texel at the centre of what node `key` samples.
fn texel(rt: &Runtime<Bar>, key: &str) -> [u8; 4] {
    let q = image(rt, key).unwrap_or_else(|| panic!("{key} draws no image"));
    let page = &rt.core().images.pages[q.params[0] as usize];
    let (x, y) = (
        (q.uv[0] + q.uv[2] * 0.5) as usize,
        (q.uv[1] + q.uv[3] * 0.5) as usize,
    );
    let at = (y * page.width as usize + x) * 4;
    page.data[at..at + 4].try_into().unwrap()
}

/// What a paint drew, apart from where the atlases happened to pack glyphs and images.
fn drawn<S: 'static>(rt: &Runtime<S>) -> Vec<String> {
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
                    q.params[1..].to_vec(),
                    [q.uv[2], q.uv[3]],
                    q.clip,
                    q.fade
                )
            )
        })
        .collect()
}

fn shows_as_fresh(rt: &Runtime<Bar>, what: &str) {
    assert_eq!(rt.core().paint.keep.check_mismatches, 0, "{what}");
    let fresh = fresh(rt);
    assert_eq!(
        drawn(rt),
        drawn(&fresh),
        "{what}: it paints as a fresh window does"
    );
    for key in ["icon-0", "icon-1", "icon-2"] {
        if image(&fresh, key).is_some() {
            assert_eq!(
                texel(rt, key),
                texel(&fresh, key),
                "{what}: {key} samples its own pixels"
            );
        }
    }
}

#[test]
fn a_still_image_drawn_as_it_was_is_copied() {
    for force in [false, true] {
        let mut rt = runtime(bar(), force);
        rt.update(|s, _| s.count += 1);
        rt.frame(1.0 / 60.0);
        let k = &rt.core().paint.keep;
        assert!(k.on, "paint keeps what it can");
        let bar = index(&rt, "bar");
        assert!(k.clean[bar], "the bar is as it was");
        if force {
            assert!(
                k.last_kept >= k.end[bar] as usize - bar,
                "its nodes are copied"
            );
        } else {
            for key in ["bar", "icon-0", "icon-1", "icon-2"] {
                assert!(copied(&rt, key), "{key} is copied");
            }
        }
        assert!(
            !copied(&rt, "count"),
            "the counter that changed paints again"
        );
        assert_eq!(texel(&rt, "icon-0"), RED);
        assert_eq!(texel(&rt, "icon-2"), BLUE);
        shows_as_fresh(&rt, if force { "copied" } else { "checked" });
    }
}

#[test]
fn an_image_given_new_pixels_paints_them() {
    for force in [false, true] {
        let mut rt = runtime(bar(), force);
        // Same size, new colour: the atlas slot stays where it is and only its texels change.
        rt.state.icons[0].set(32, 32, BLUE.repeat(32 * 32));
        rt.frame(1.0 / 60.0);
        if !force {
            assert!(
                !copied(&rt, "icon-0"),
                "the image with new pixels paints again"
            );
            assert!(copied(&rt, "icon-2"), "one beside it is copied");
        }
        assert_eq!(
            texel(&rt, "icon-0"),
            BLUE,
            "force {force}: the new pixels reach the atlas"
        );
        shows_as_fresh(&rt, "new pixels");
        // A new size moves it to a slot of that size.
        rt.state.icons[0].set(24, 24, GREEN.repeat(24 * 24));
        rt.frame(1.0 / 60.0);
        assert_eq!(texel(&rt, "icon-0"), GREEN);
        assert_eq!(
            image(&rt, "icon-0").map(|q| [q.uv[2], q.uv[3]]),
            Some([24.0, 24.0])
        );
        shows_as_fresh(&rt, "a new size");
    }
}

#[test]
fn a_stream_of_frames_shows_each_one() {
    for force in [false, true] {
        let mut rt = runtime(bar(), force);
        for (n, rgba) in [GREEN, BLUE, RED, GREEN, BLUE].into_iter().enumerate() {
            rt.state.icons[2].set(32, 32, rgba.repeat(32 * 32));
            rt.frame(1.0 / 60.0);
            assert_eq!(texel(&rt, "icon-2"), rgba, "force {force}: frame {n} shows");
        }
        shows_as_fresh(&rt, "streamed");
    }
}

#[test]
fn an_image_that_loads_after_its_first_paint_shows() {
    for force in [false, true] {
        let mut state = bar();
        state.icons[0] = Pixels::new();
        let mut rt = runtime(state, force);
        assert!(
            image(&rt, "icon-0").is_none(),
            "nothing to draw while it loads"
        );
        rt.update(|s, _| s.count += 1);
        rt.frame(1.0 / 60.0);
        rt.state.icons[0].set(32, 32, GREEN.repeat(32 * 32));
        rt.frame(1.0 / 60.0);
        assert_eq!(
            texel(&rt, "icon-0"),
            GREEN,
            "force {force}: it shows once it has pixels"
        );
        shows_as_fresh(&rt, "loaded");
    }
}

#[test]
fn an_image_the_atlas_let_go_of_is_placed_again() {
    for force in [false, true] {
        let mut rt = runtime(bar(), force);
        // As a hidden window's atlas is dropped.
        rt.core_mut().images.clear();
        rt.update(|s, _| s.count += 1);
        rt.frame(1.0 / 60.0);
        if !force {
            assert!(
                !copied(&rt, "icon-0"),
                "an image without a slot paints again"
            );
        }
        assert_eq!(texel(&rt, "icon-0"), RED, "force {force}");
        shows_as_fresh(&rt, "atlas cleared");
    }
}

#[test]
fn a_copied_image_keeps_its_atlas_slot_through_rest() {
    for force in [false, true] {
        let mut rt = runtime(bar(), force);
        for _ in 0..3 {
            rt.update(|s, _| s.count += 1);
            rt.frame(1.0 / 60.0);
        }
        // A window at rest forgets the images its last frame didn't draw.
        rt.core_mut().images.rest();
        let icons = rt.state.icons.clone();
        for (n, pixels) in icons.iter().enumerate() {
            assert!(
                rt.core().images.has_slot(pixels, 0),
                "force {force}: icon {n} was drawn, so it keeps its slot"
            );
        }
        rt.update(|s, _| s.count += 1);
        rt.frame(1.0 / 60.0);
        assert_eq!(texel(&rt, "icon-0"), RED, "force {force}");
        shows_as_fresh(&rt, "after rest");
    }
}

#[test]
fn a_new_handle_paints_again() {
    for force in [false, true] {
        let mut rt = runtime(bar(), force);
        let swapped = solid(32, GREEN);
        rt.update(move |s, _| s.icons[0] = swapped);
        rt.frame(1.0 / 60.0);
        if !force {
            assert!(!copied(&rt, "icon-0"), "another handle paints again");
            assert!(copied(&rt, "icon-2"));
        }
        assert_eq!(texel(&rt, "icon-0"), GREEN, "force {force}");
        shows_as_fresh(&rt, "new handle");
    }
}

#[test]
fn a_tint_that_follows_the_theme_paints_again() {
    for force in [false, true] {
        let mut rt = runtime(bar(), force);
        rt.update(|s, _| s.tint = DARK);
        rt.frame(1.0 / 60.0);
        if !force {
            assert!(!copied(&rt, "icon-1"), "the tinted icon paints again");
            assert!(copied(&rt, "icon-0"));
        }
        shows_as_fresh(&rt, "new tint");
    }
}

#[test]
fn an_image_under_a_parent_that_fades_paints_again() {
    for force in [false, true] {
        let mut rt = runtime(bar(), force);
        rt.update(|s, _| s.fade = 0.5);
        rt.frame(1.0 / 60.0);
        if !force {
            assert!(!copied(&rt, "icon-0"));
        }
        shows_as_fresh(&rt, "faded");
    }
}

#[test]
fn a_new_scale_or_window_size_paints_images_again() {
    // A decoded image keeps mip levels: the level drawn follows the drawn size.
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, 128, 128);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().unwrap();
    w.write_image_data(&GREEN.repeat(128 * 128)).unwrap();
    w.finish().unwrap();
    let cache = crate::ImageCache::new(std::sync::Arc::new(|| {}));
    let decoded = cache.load(out);
    decoded.wait().unwrap();
    for force in [false, true] {
        let mut state = bar();
        state.icons[2] = decoded.pixels().clone();
        let mut rt = runtime(state, force);
        rt.set_viewport(SIZE, 1.0);
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.core().paint.keep.kept,
            0,
            "nothing is copied at a new scale"
        );
        assert_eq!(
            image(&rt, "icon-2").map(|q| [q.uv[2], q.uv[3]]),
            Some([16.0, 16.0]),
            "the 16-pixel level"
        );
        shows_as_fresh(&rt, "scale 1");
        rt.set_viewport((SIZE.0 + 40.0, SIZE.1), 1.0);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.core().paint.keep.kept, 0, "nor at a new size");
        shows_as_fresh(&rt, "wider");
        rt.set_viewport(SIZE, 3.0);
        rt.frame(1.0 / 60.0);
        assert_eq!(
            image(&rt, "icon-2").map(|q| [q.uv[2], q.uv[3]]),
            Some([64.0, 64.0]),
            "the 64-pixel level"
        );
        shows_as_fresh(&rt, "scale 3");
    }
}

#[test]
fn an_animated_image_is_never_copied() {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, 2, 2);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_animated(2, 0).unwrap();
    enc.set_frame_delay(100, 1000).unwrap();
    let mut w = enc.write_header().unwrap();
    w.write_image_data(&RED.repeat(4)).unwrap();
    w.write_image_data(&GREEN.repeat(4)).unwrap();
    w.finish().unwrap();
    let cache = crate::ImageCache::new(std::sync::Arc::new(|| {}));
    let animated = cache.load(out);
    animated.wait().unwrap();
    for force in [false, true] {
        let mut state = bar();
        state.icons[0] = animated.pixels().clone();
        let mut rt = runtime(state, force);
        let mut shown = Vec::new();
        for _ in 0..24 {
            rt.update(|s, _| s.count += 1);
            rt.frame(1.0 / 60.0);
            if !force {
                assert!(!copied(&rt, "icon-0"), "an animation paints every frame");
                assert!(copied(&rt, "icon-2"));
            }
            let t = texel(&rt, "icon-0");
            if shown.last() != Some(&t) {
                shown.push(t);
            }
        }
        assert!(
            shown.len() >= 3,
            "force {force}: its frames take turns: {shown:?}"
        );
    }
}

struct List {
    icons: Vec<Pixels>,
}

/// Rows of icons and labels in a scrolled list, three designs among them.
fn list(s: &List, _: &mut Cx<List>) -> El {
    let rows = (0..60).fold(col().w_full(), |c, i| {
        c.child(
            row()
                .key(format!("row-{i}"))
                .w_full()
                .h(22.0)
                .px(6.0)
                .gap(6.0)
                .center_y()
                .child(el().size(14.0, 14.0).pixels(&s.icons[i % 3]))
                .child(text(format!("Layer {i:02}")).font(TextStyle::new(12.0, 400.0))),
        )
    });
    col().w_full().h_full().child(
        col()
            .key("list")
            .w_full()
            .h(300.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(rows),
    )
}

#[test]
fn icons_in_a_scrolled_list_are_copied_where_the_scroll_moved_them() {
    let icons = vec![solid(28, RED), solid(28, GREEN), solid(28, BLUE)];
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let new = |force: bool| {
            let mut rt = Runtime::new(
                List {
                    icons: icons.clone(),
                },
                list,
                (200.0, 320.0),
                Env::new(true, scale),
            );
            rt.core_mut().paint.keep.force_copy = force;
            for _ in 0..60 {
                rt.frame(1.0 / 120.0);
            }
            rt
        };
        let mut checked = new(false);
        let mut kept = 0;
        for step in 0..12 {
            checked.wheel(100.0, 150.0, if step < 6 { -3.0 } else { 3.0 });
            checked.frame(1.0 / 120.0);
            kept = kept.max(checked.core().paint.keep.last_kept);
            assert_eq!(
                checked.core().paint.keep.verify_mismatches,
                0,
                "scale {scale} step {step}"
            );
        }
        assert!(
            kept > 100,
            "scale {scale}: rows with icons are copied as they scroll: {kept}"
        );
        let mut copied = new(true);
        let mut fresh = new(false);
        for step in 0..12 {
            let delta = if step < 6 { -3.0 } else { 3.0 };
            copied.wheel(100.0, 150.0, delta);
            copied.frame(1.0 / 120.0);
            fresh.wheel(100.0, 150.0, delta);
            fresh.core_mut().paint.keep.off_once = true;
            fresh.frame(1.0 / 120.0);
            assert_eq!(drawn(&copied), drawn(&fresh), "scale {scale} step {step}");
        }
    }
}
