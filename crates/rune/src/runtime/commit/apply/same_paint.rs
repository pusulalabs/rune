//! A node the view built again exactly as it was keeps its paint epoch, so the next paint copies
//! what its subtree drew instead of painting it again (`paint_keep`).
//!
//! The epoch is what tells paint that nothing a node holds changed since it last painted: paint
//! reads its fields directly, and a node built from its element takes a new epoch. A view that
//! runs again builds every node outside a reused `memo` anew, and without this paint would draw
//! a toolbar, tabs and a status bar built on every view run again on every commit though nothing
//! in them changed. Here an old node and the node built in its place are compared field
//! by field, every field named so a new one has to be decided on; where they hold the same, the
//! new node takes the old epoch. What can't be compared (closures, shared buffers that aren't the
//! same one) counts as changed, except that a handler's closure only has to be there in both:
//! paint reads which handlers a node has and the values beside them, never calls them.
//!
//! A node's place in the tree and its scene values are not compared here: paint keep checks a
//! subtree's shape itself and paints a node again when its scene values were presented since. A
//! text is the same only when the new node was laid out to the very layout the old one let go
//! of (by the text system's layout ids, which a re-break or a font change moves on).

use std::rc::Rc;

use super::*;
use crate::runtime::commit::memo_reuse::same_visual;

/// Gives each node of `nodes` built in place of one of `old_nodes` (by id; `node_index` holds
/// the new nodes') that old node's epoch when it would paint the same. `released` holds the ids of
/// the text layouts the old nodes let go of before the new ones were laid out (`text` stamps
/// them): a text is the same only when it was laid out to that very layout again.
pub(in crate::runtime) fn keep_unchanged_epochs(
    node_index: &NodeIndex,
    nodes: &mut [Node],
    old_nodes: &[Node],
    released: &HashMap<NodeId, crate::text::LayoutId>,
    text: &TextSystem,
) {
    // Old and new nodes come in tree order, so the new place of an old node is mostly its old
    // place moved by as many nodes as were added or removed before it: look it up by id only
    // where that shift changes.
    let mut shift = 0usize;
    for (k, old) in old_nodes.iter().enumerate() {
        if old.moved_stub {
            continue;
        }
        let guess = k.wrapping_add(shift);
        let i = if nodes.get(guess).is_some_and(|n| n.id == old.id) {
            guess
        } else {
            let Some(&i) = node_index.get(&old.id) else {
                continue;
            };
            shift = i.wrapping_sub(k);
            i
        };
        let Some(new) = nodes.get_mut(i) else {
            continue;
        };
        if new.id != old.id || new.epoch == old.epoch {
            continue;
        }
        let laid_out_again = match &new.text_layout {
            None => old.text.is_none() && new.text.is_none(),
            Some(crate::text::TextLayout::Single(l)) => released
                .get(&old.id)
                .is_some_and(|&was| text.layout_id(l) == Some(was)),
            Some(crate::text::TextLayout::Paragraphs(_)) => false,
        };
        if laid_out_again && same_paint(old, new) {
            new.epoch = old.epoch;
        }
    }
}

fn some_both<T>(a: &Option<T>, b: &Option<T>) -> bool {
    a.is_some() == b.is_some()
}

fn opt_rc_ptr<T: ?Sized>(a: &Option<Rc<T>>, b: &Option<Rc<T>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => Rc::ptr_eq(x, y),
        _ => false,
    }
}

fn opt_rc_val<T: PartialEq + ?Sized>(a: &Option<Rc<T>>, b: &Option<Rc<T>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => Rc::ptr_eq(x, y) || **x == **y,
        _ => false,
    }
}

/// Whether `new` paints as `old` did, from its own fields.
pub(super) fn same_paint(old: &Node, new: &Node) -> bool {
    let Node {
        id: _,
        parent: _,
        taffy: _,
        epoch: _,
        // A node's id stands for its path, and the old one's path string has gone to the new.
        path: _,
        // Compared by `keep_unchanged_epochs`: the old node's layout has gone by now.
        text_layout: _,
        text_epoch,
        key,
        role,
        text,
        elided,
        input,
        focus,
        handlers,
        cold,
        vis,
        vis_flags,
        hover_within,
        target,
        local,
        inset,
        motion,
        static_scale,
        time_scale,
        in_row,
        width_leads,
        instant_changes,
        animated_changes,
        instant_entrances,
        streaming,
        whole,
        inert,
        selection_off,
        flow,
        directed,
        pin,
        scale_track,
        group_fade,
        virtual_mount,
        virtual_list,
        virtual_items,
        selection_group,
        window_drag,
        ime_cursor,
        ime_option_as_alt,
        ime_purpose,
        in_flow,
        collapsing,
        moved_stub,
    } = new;
    // What a resize or a reflow changes first: most nodes it reaches differ here.
    old.target == *target
        && old.local == *local
        && old.inset == *inset
        && old.input.is_none()
        && input.is_none()
        && !old.moved_stub
        && !*moved_stub
        && old.key == *key
        && old.role == *role
        && old.vis_flags == *vis_flags
        && old.motion == *motion
        && old.static_scale.to_bits() == static_scale.to_bits()
        && old.time_scale.to_bits() == time_scale.to_bits()
        && old.in_row == *in_row
        && old.width_leads == *width_leads
        && old.instant_changes == *instant_changes
        && old.animated_changes == *animated_changes
        && old.instant_entrances == *instant_entrances
        && old.streaming == *streaming
        && old.whole == *whole
        && old.inert == *inert
        && old.selection_off == *selection_off
        && old.flow == *flow
        && old.directed == *directed
        && old.pin == *pin
        && old.scale_track == *scale_track
        && old.group_fade == *group_fade
        && old.virtual_mount == *virtual_mount
        && old.virtual_list == *virtual_list
        && old.virtual_items == *virtual_items
        && old.selection_group == *selection_group
        && old.window_drag == *window_drag
        && old.ime_cursor == *ime_cursor
        && old.ime_option_as_alt == *ime_option_as_alt
        && old.ime_purpose == *ime_purpose
        && old.in_flow == *in_flow
        && old.collapsing == *collapsing
        // A text laid out under another text epoch (fonts or fallbacks changed) paints again.
        && old.text_epoch == *text_epoch
        && old.elided == *elided
        && opt_rc_val(&old.hover_within, hover_within)
        && same_visual(&old.vis, vis)
        && match (&old.text, text) {
            (None, None) => true,
            (Some(a), Some(b)) => crate::cold::SharedBox::ptr_eq(a, b) || same_text(a, b),
            _ => false,
        }
        && (crate::cold::Cold::ptr_eq(&old.focus, focus) || same_focus(&old.focus, focus))
        && (crate::cold::Cold::ptr_eq(&old.handlers, handlers)
            || same_handlers(&old.handlers, handlers))
        && (crate::cold::Cold::ptr_eq(&old.cold, cold) || same_cold(&old.cold, cold))
}

fn same_text(a: &crate::el::TextSpec, b: &crate::el::TextSpec) -> bool {
    let crate::el::TextSpec {
        content,
        style,
        color,
        spans,
        max_lines,
        shape,
        source,
        cold,
        reveal,
        align,
        inked,
        wrap,
        truncate,
        elide,
        truncate_fade,
        justify,
        case,
        selectable,
        redacted,
        wrap_anywhere,
        flags,
        exact_lines,
        by_line,
        dir,
    } = b;
    a.content == *content && a.style == *style && a.color == *color && a.spans == *spans && a.max_lines == *max_lines
        && a.shape == *shape && a.source.is_none() && source.is_none() && a.reveal.to_bits() == reveal.to_bits() && a.align == *align
        && a.inked == *inked && a.wrap == *wrap && a.truncate == *truncate && a.elide == *elide
        && a.truncate_fade == *truncate_fade && a.justify == *justify && a.case == *case && a.selectable == *selectable
        && a.redacted == *redacted && a.wrap_anywhere == *wrap_anywhere && a.flags == *flags
        && a.exact_lines == *exact_lines && a.by_line == *by_line && a.dir == *dir
        // Links, live runs, positioned text and the rest of a text's rarely set parts hold closures
        // and shared buffers: only an untouched or shared one is the same.
        && (crate::cold::Cold::ptr_eq(&a.cold, cold) || (a.cold.get().is_none() && cold.get().is_none()))
}

fn same_focus(a: &crate::el::FocusSpec, b: &crate::el::FocusSpec) -> bool {
    let crate::el::FocusSpec {
        physical,
        focus_lost,
        enabled,
        opt_out,
        disabled,
        keyboard_only,
        on_press,
        autofocus,
        order,
        group,
        directional,
        selected,
        reveal_selected,
        selected_row,
        preserve_on_press,
        ring,
        ring_radius,
        within,
        ring_off,
        flat_within,
        within_keyboard,
        ring_for,
        default,
        press_on_return,
        highlight,
        fill,
        border,
        follows,
        return_to,
        below,
        hover_below,
        wheel_dismiss,
        no_disabled_cursor,
        set_value,
        step,
        step_limit,
        key_up,
        key,
        key_preview,
        caret_browsing,
    } = b;
    some_both(&a.physical, physical)
        && some_both(&a.focus_lost, focus_lost)
        && some_both(&a.set_value, set_value)
        && some_both(&a.step, step)
        && some_both(&a.step_limit, step_limit)
        && some_both(&a.key_up, key_up)
        && some_both(&a.key, key)
        && some_both(&a.key_preview, key_preview)
        && a.enabled == *enabled
        && a.opt_out == *opt_out
        && a.disabled == *disabled
        && a.keyboard_only == *keyboard_only
        && a.on_press == *on_press
        && a.autofocus == *autofocus
        && a.order == *order
        && a.group == *group
        && a.directional == *directional
        && a.selected == *selected
        && a.reveal_selected == *reveal_selected
        && a.selected_row == *selected_row
        && (a.preserve_on_press.focus, a.preserve_on_press.selection)
            == (preserve_on_press.focus, preserve_on_press.selection)
        && a.ring == *ring
        && a.ring_radius == *ring_radius
        && a.within == *within
        && a.ring_off == *ring_off
        && a.flat_within == *flat_within
        && a.within_keyboard == *within_keyboard
        && a.ring_for == *ring_for
        && a.default == *default
        && a.press_on_return == *press_on_return
        && a.highlight == *highlight
        && a.fill == *fill
        && a.border == *border
        && a.follows == *follows
        && a.return_to == *return_to
        && a.below == *below
        && a.hover_below == *hover_below
        && a.wheel_dismiss == *wheel_dismiss
        && a.no_disabled_cursor == *no_disabled_cursor
        && a.caret_browsing == *caret_browsing
}

fn same_handlers(a: &crate::el::Handlers, b: &crate::el::Handlers) -> bool {
    let crate::el::Handlers {
        on_a11y_action,
        custom_a11y_actions,
        on_paste,
        on_window_focus,
        on_spellcheck,
        on_spellcheck_languages,
        modal,
        on_escape,
        key_layer,
        key_layer_up,
        on_press,
        on_double_press,
        on_secondary_press,
        on_middle_press,
        on_any_press,
        on_hover,
        on_hover_change,
        on_focus_change,
        on_focus_within_change,
        hover_delay,
        hover_tracks_bounds,
        on_pointer_move,
        pointer_lock,
        gestures,
        on_drag,
        drag_out,
        drag_threshold,
        touch_at_once,
        touch_drag_axis,
        claims_drag_axis,
        edge_drags,
        press_on_down,
        on_drag_start,
        on_drag_end,
        drop,
        app_drag,
        app_drop,
        on_at_bottom,
        on_growth_settled,
        on_far_from_bottom,
        on_visible_rows,
        on_layout,
        on_screen_layout,
        on_drawn_layout,
        on_visible,
        on_mount,
        drawn_rect,
        on_scroll_offset,
        selection_copy,
        selection_copy_html,
        on_selection_change,
        cursor,
        press_scale,
        press_offset,
        local_only,
        #[cfg(debug_assertions)]
            sites: _,
    } = b;
    some_both(&a.on_a11y_action, on_a11y_action) && some_both(&a.custom_a11y_actions, custom_a11y_actions)
        && some_both(&a.on_paste, on_paste) && some_both(&a.on_window_focus, on_window_focus)
        && some_both(&a.on_spellcheck, on_spellcheck) && some_both(&a.on_spellcheck_languages, on_spellcheck_languages)
        && some_both(&a.modal, modal) && some_both(&a.on_escape, on_escape)
        && some_both(&a.key_layer, key_layer) && some_both(&a.key_layer_up, key_layer_up) && some_both(&a.on_press, on_press)
        && some_both(&a.on_double_press, on_double_press) && some_both(&a.on_secondary_press, on_secondary_press)
        && some_both(&a.on_middle_press, on_middle_press) && some_both(&a.on_any_press, on_any_press)
        && some_both(&a.on_hover, on_hover) && some_both(&a.on_hover_change, on_hover_change)
        && some_both(&a.on_focus_change, on_focus_change) && some_both(&a.on_focus_within_change, on_focus_within_change)
        && some_both(&a.on_pointer_move, on_pointer_move) && some_both(&a.pointer_lock, pointer_lock)
        && some_both(&a.gestures, gestures) && some_both(&a.on_drag, on_drag) && some_both(&a.drag_out, drag_out)
        && some_both(&a.edge_drags, edge_drags) && some_both(&a.on_drag_start, on_drag_start)
        && some_both(&a.on_drag_end, on_drag_end) && some_both(&a.drop, drop)
        && some_both(&a.app_drag, app_drag) && some_both(&a.app_drop, app_drop) && some_both(&a.on_at_bottom, on_at_bottom)
        && some_both(&a.on_growth_settled, on_growth_settled)
        && some_both(&a.on_far_from_bottom, on_far_from_bottom) && some_both(&a.on_visible_rows, on_visible_rows)
        && some_both(&a.on_layout, on_layout) && some_both(&a.on_screen_layout, on_screen_layout)
        && some_both(&a.on_drawn_layout, on_drawn_layout) && some_both(&a.on_visible, on_visible)
        && some_both(&a.on_mount, on_mount) && some_both(&a.drawn_rect, drawn_rect)
        && some_both(&a.on_scroll_offset, on_scroll_offset) && some_both(&a.selection_copy, selection_copy)
        && some_both(&a.selection_copy_html, selection_copy_html) && some_both(&a.on_selection_change, on_selection_change)
        // A modal's own settings, beside its dismissal.
        && match (&a.modal, modal) {
            (Some(x), Some(y)) => {
                let crate::el::ModalSpec { dismiss, outside, wheel_outside, secondary_repost, scope } = y;
                x.outside == *outside && x.wheel_outside == *wheel_outside && some_both(&x.dismiss, dismiss)
                    && some_both(&x.secondary_repost, secondary_repost) && x.scope == *scope
            }
            _ => true,
        }
        && a.hover_delay == *hover_delay && a.hover_tracks_bounds == *hover_tracks_bounds
        && a.drag_threshold == *drag_threshold && a.touch_at_once == *touch_at_once && a.touch_drag_axis == *touch_drag_axis
        && a.claims_drag_axis == *claims_drag_axis && a.press_on_down == *press_on_down && a.cursor == *cursor
        && a.press_scale == *press_scale && a.press_offset == *press_offset && a.local_only == *local_only
}

/// A node's rarely set parts: compared where they are values; live bindings, runs and other
/// shared buffers only when the same one is shared.
fn same_cold(a: &NodeCold, b: &NodeCold) -> bool {
    let NodeCold {
        trace_name,
        trace_namespace,
        ride_bottom,
        label,
        live,
        run_layout,
        tabular_layout,
        live_text_seen,
        live_placeholder,
        looping,
        loop_times,
        frame_motion,
        opacity_motion,
        lead,
        transition,
        transition_motion,
        enter_in_instant,
        matched,
        matched_motion,
        above,
        above_boundary,
        resolved_anchor,
        scroll,
        scroll_axes,
        scroll_edges,
        wheel_scrolls,
        sticky,
        growth,
        glide,
        a11y,
        pixel_aspect,
        aspect_fit,
        material,
        help,
        help_icons,
        help_cut,
        help_side,
        help_delay,
        help_anchor,
        help_open,
        data,
        #[cfg(debug_assertions)]
            scroll_source: _,
    } = b;
    a.live.is_empty()
        && live.is_empty()
        && a.data.is_empty()
        && data.is_empty()
        && a.live_text_seen.is_none()
        && live_text_seen.is_none()
        && a.live_placeholder.is_none()
        && live_placeholder.is_none()
        && opt_rc_ptr(&a.run_layout, run_layout)
        && opt_rc_ptr(&a.tabular_layout, tabular_layout)
        && a.looping.is_none()
        && looping.is_none()
        && a.trace_name == *trace_name
        && a.trace_namespace == *trace_namespace
        && a.ride_bottom.map(f32::to_bits) == ride_bottom.map(f32::to_bits)
        && a.label == *label
        && a.loop_times == *loop_times
        && a.frame_motion == *frame_motion
        && a.opacity_motion == *opacity_motion
        && a.lead == *lead
        && a.transition == *transition
        && a.transition_motion == *transition_motion
        && a.enter_in_instant == *enter_in_instant
        && a.matched == *matched
        && a.matched_motion == *matched_motion
        && a.above == *above
        && a.above_boundary == *above_boundary
        && a.resolved_anchor == *resolved_anchor
        && a.scroll == *scroll
        && a.scroll_axes == *scroll_axes
        && a.scroll_edges == *scroll_edges
        && a.wheel_scrolls == *wheel_scrolls
        && a.sticky == *sticky
        && a.growth == *growth
        && a.glide == *glide
        && a.a11y == *a11y
        && a.pixel_aspect.map(f32::to_bits) == pixel_aspect.map(f32::to_bits)
        && a.aspect_fit == *aspect_fit
        && a.material == *material
        && a.help == *help
        && a.help_icons == *help_icons
        && a.help_cut == *help_cut
        && a.help_side == *help_side
        && a.help_delay.map(f64::to_bits) == help_delay.map(f64::to_bits)
        && a.help_anchor == *help_anchor
        && a.help_open == *help_open
}

#[cfg(test)]
#[path = "same_paint_tests.rs"]
mod tests;
