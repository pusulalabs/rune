use std::sync::Arc;

use crate::ImageFilter;
use crate::pixels::{Backing, ImageAtlas, Pixels};

fn solid(side: u32, rgba: [u8; 4]) -> Pixels {
    let pixels = Pixels::new();
    pixels.set(side, side, rgba.repeat((side * side) as usize));
    pixels
}

fn place(atlas: &mut ImageAtlas, pixels: &Pixels) -> super::Held {
    let (placed, next, held) = atlas
        .place_held(pixels, [32.0; 2], Some(0.0), ImageFilter::Linear)
        .unwrap();
    assert_eq!(next, None);
    let held = held.expect("a still image is held");
    assert_eq!(held.placed, placed);
    held
}

#[test]
fn a_held_image_counts_as_drawn_and_keeps_its_slot_through_rest() {
    let mut atlas = ImageAtlas::default();
    let icon = solid(32, [200, 30, 30, 255]);
    let other = solid(32, [30, 200, 30, 255]);
    let held = place(&mut atlas, &icon);
    place(&mut atlas, &other);
    atlas.end_frame();
    for _ in 0..3 {
        assert!(atlas.hold(&held));
        atlas.end_frame();
    }
    atlas.rest();
    assert!(atlas.has_slot(&icon, 0), "held every frame, it was shown");
    assert!(
        !atlas.has_slot(&other, 0),
        "one neither placed nor held is forgotten"
    );
    assert!(atlas.hold(&held), "and stays where it was");
    assert_eq!(atlas.place(&icon, [32.0; 2]), Some(held.placed));
}

#[test]
fn hold_refuses_what_placing_would_change() {
    let mut atlas = ImageAtlas::default();
    let icon = solid(32, [200, 30, 30, 255]);
    let held = place(&mut atlas, &icon);
    atlas.end_frame();

    icon.set(32, 32, [30, 30, 200, 255].repeat(32 * 32));
    assert!(
        !atlas.hold(&held),
        "new pixels in the same handle are copied in by placing"
    );
    let held = place(&mut atlas, &icon);
    let at = ((held.placed.rect[1] * atlas.pages[0].width + held.placed.rect[0]) * 4) as usize;
    assert_eq!(&atlas.pages[0].data[at..at + 4], &[30, 30, 200, 255]);
    atlas.end_frame();
    assert!(atlas.hold(&held), "held again once placed");
    atlas.end_frame();

    atlas
        .slots
        .get_mut(&(held.id, held.level))
        .unwrap()
        .relocate = true;
    assert!(!atlas.hold(&held), "a slot due to move moves by placing");
    place(&mut atlas, &icon);
    atlas.end_frame();

    let held = place(&mut atlas, &icon);
    atlas.end_frame();
    atlas.clear();
    assert!(!atlas.hold(&held), "a cleared atlas holds nothing");

    let held = place(&mut atlas, &icon);
    atlas.end_frame();
    drop(icon);
    assert!(!atlas.hold(&held), "nor pixels nothing holds");
}

#[test]
fn a_shared_buffer_is_held_until_another_is_shared() {
    let mut atlas = ImageAtlas::default();
    let red: Arc<[u8]> = [200, 30, 30, 255].repeat(32 * 32).into();
    let icon = Pixels::from_shared(32, 32, red);
    let held = place(&mut atlas, &icon);
    atlas.end_frame();
    assert!(atlas.hold(&held));
    atlas.end_frame();

    icon.set_shared(32, 32, [30, 30, 200, 255].repeat(32 * 32).into());
    assert!(
        !atlas.hold(&held),
        "a new shared buffer is copied in by placing"
    );
    let held = place(&mut atlas, &icon);
    let at = ((held.placed.rect[1] * atlas.pages[0].width + held.placed.rect[0]) * 4) as usize;
    assert_eq!(&atlas.pages[0].data[at..at + 4], &[30, 30, 200, 255]);
    atlas.end_frame();
    assert!(atlas.hold(&held), "held again once placed");
}

#[test]
fn an_animation_is_never_held() {
    let mut atlas = ImageAtlas::default();
    let anim = Pixels::new();
    let first = crate::mip_chain(16, 16, &[255, 0, 0, 255].repeat(16 * 16))
        .unwrap()
        .mips;
    let second = crate::mip_chain(16, 16, &[0, 255, 0, 255].repeat(16 * 16))
        .unwrap()
        .mips;
    let motion = crate::animated::Motion::eager(vec![second], vec![0.1, 0.2], None);
    anim.store_mips(Arc::new(crate::Decoded {
        mips: first,
        motion: Some(Box::new(motion)),
        intrinsic: None,
    }));
    let (_, next, held) = atlas
        .place_held(&anim, [16.0; 2], Some(0.0), ImageFilter::Linear)
        .unwrap();
    assert!(next.is_some(), "it says when its next frame shows");
    assert_eq!(held, None);

    let cache = crate::ImageCache::new(Arc::new(|| {}));
    let decoded = cache.rgba(64, 64, [200, 100, 50, 255].repeat(64 * 64));
    decoded.wait().unwrap();
    let (_, _, held) = atlas
        .place_held(decoded.pixels(), [16.0; 2], Some(0.0), ImageFilter::Linear)
        .unwrap();
    let held = held.expect("a decoded still is held");
    assert_eq!(held.level, 2, "at the level its drawn size picks");
    atlas.end_frame();
    assert!(atlas.hold(&held));
}

#[test]
fn a_held_image_uploads_again_after_the_device_is_lost() {
    let mut atlas = ImageAtlas::default();
    atlas.set_backing(Backing::Gpu);
    let icon = solid(32, [10, 20, 30, 255]);
    let held = place(&mut atlas, &icon);
    atlas.drain_page_uploads(0, true, |_, _, _, _, _| {});
    atlas.end_frame();

    atlas.invalidate();
    assert!(atlas.hold(&held), "a lost device moves no slot");
    let mut uploaded = Vec::new();
    atlas.drain_page_uploads(0, false, |x, y, w, h, bytes| {
        uploaded.push(([x, y, w, h], [bytes[0], bytes[1], bytes[2], bytes[3]]));
    });
    assert!(
        uploaded.contains(&(held.placed.rect, [10, 20, 30, 255])),
        "the new texture gets its pixels: {uploaded:?}"
    );
}
