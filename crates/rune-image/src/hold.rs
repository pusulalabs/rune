//! Drawing a still image again without placing it: what lets a painter reuse an instance that
//! samples the atlas, as long as the atlas would place the image just where it did.

use super::{ImageAtlas, Placed, max_side};

/// Where [`ImageAtlas::place_held`] put a still image, and which of its frames it copied in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
    pub(super) id: u64,
    pub(super) level: usize,
    pub(super) generation: u64,
    /// The texture side the level was chosen under (`limit_side`).
    pub(super) max_side: u32,
    pub(super) placed: Placed,
}

impl ImageAtlas {
    /// Counts the image `held` names as drawn this frame, as placing it would, when placing it
    /// would return the same placement and copy nothing in: its slot is where it was, holds the
    /// frame its pixels hold now, and isn't due to move to an earlier page. False otherwise, and
    /// then the caller places it.
    ///
    /// A level is chosen from the drawn size, the pixels and the largest texture side, so the
    /// caller vouches for the drawn size and the hold for the rest: new pixels (`Pixels::set`,
    /// a decode landing) move the generation, and a new texture limit is refused.
    pub fn hold(&mut self, held: &Held) -> bool {
        if held.max_side != max_side() {
            return false;
        }
        let Some(slot) = self.slots.get_mut(&(held.id, held.level)) else {
            return false;
        };
        let p = held.placed;
        if slot.relocate
            || slot.frame != 0
            || slot.generation != held.generation
            || slot.page != p.page
            || [slot.x, slot.y, slot.w, slot.h] != p.rect
        {
            return false;
        }
        let Some(inner) = slot.live.upgrade() else {
            return false;
        };
        let generation = inner
            .frame
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .generation;
        if generation != held.generation {
            return false;
        }
        slot.touched = true;
        slot.last_frame = self.frame;
        self.pages[p.page].touched = true;
        true
    }
}

#[cfg(test)]
#[path = "hold_tests.rs"]
mod tests;
