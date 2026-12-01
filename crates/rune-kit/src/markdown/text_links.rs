//! [`Markdown::text_links`]: links an app finds in the plain text of a parsed document.
//!
//! The parse is the cached one; linking runs over it, so a document's parse is shared however
//! many link functions draw it. A linked block is kept by the function's id and the block's
//! content digest, so a stream that grows reruns the function only on the blocks still
//! arriving, and a document drawn again unchanged is kept whole. Replacing a link's text moves
//! the source map with it, so highlights and copied selections stay on the text drawn.

use std::any::TypeId;

use super::autolink::add_links;
use super::cache::Meta;
use super::memo::{PreBlock, precompute_block};
use super::*;

/// Estimated bytes of linked blocks, and of linked documents, kept beyond those on screen.
const CACHE_BYTES: usize = 4 << 20;

/// A link [`Markdown::text_links`] finds in a run of text: a byte range of the run, the target
/// [`Markdown::on_link`] hears when it's pressed, and optionally the text drawn in its place and
/// its own look.
///
/// ```
/// # use rune::{Color, LinkPaint, Span};
/// # use rune_kit::markdown::TextLink;
/// # let (accent, soft) = (Color::WHITE, Color::BLACK);
/// let run = "see @410/8 and @12/3";
/// let link = TextLink::new(4..10, "parcel:410/8")
///     .text("Block 410, parcel 8")
///     .style(Span::new(0, 0).color(accent).bg(soft, 2.0), LinkPaint::new().underline(accent));
/// # assert_eq!(&run[4..10], "@410/8");
/// # let _ = link;
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct TextLink {
    range: Range<usize>,
    target: String,
    text: Option<String>,
    look: Option<(Span, LinkPaint)>,
}

impl TextLink {
    /// Links `range` (UTF-8 bytes of the run) to `target`.
    pub fn new(range: Range<usize>, target: impl Into<String>) -> TextLink {
        TextLink { range, target: target.into(), text: None, look: None }
    }

    /// Draws `text` in place of the run's text in the range. Selecting and copying it copies
    /// `text`; a highlight over any of the range covers all of it. Empty text drops the link.
    pub fn text(mut self, text: impl Into<String>) -> TextLink {
        self.text = Some(text.into());
        self
    }

    /// Draws the link with `resting`, the [`Span`] over its text (colour, weight, a `bg` with
    /// its padding, an underline; its range is ignored), and `hover` over that while the
    /// pointer is on it: the look [`Markdown::link_style`] gives a destination, for this link,
    /// ahead of that one. A background follows the text onto each line it wraps to, rounded by
    /// [`MarkdownStyle::span_radius`]. Links to the same target share the look the function gave
    /// last.
    pub fn style(mut self, resting: Span, hover: LinkPaint) -> TextLink {
        self.look = Some((resting, hover));
        self
    }
}

/// The looks [`TextLink::style`] gave, by target.
pub(super) type Looks = Rc<std::collections::HashMap<String, (Span, LinkPaint)>>;

type LinkFn = dyn Fn(&str) -> Vec<TextLink>;

/// [`Markdown::text_links`]' function and the id its output is cached under.
#[derive(Clone)]
pub(super) struct TextLinks {
    f: Rc<LinkFn>,
    pub(super) id: u64,
}

/// A replaced range of an inline's text, before linking: `(start, end, length of the new text)`.
type Edit = (usize, usize, usize);

/// A block the function linked something in.
struct Linked {
    block: Block,
    meta: Rc<PreBlock>,
    /// The text replacements of each inline that has any, by the inline's place in [`visit`]'s
    /// order, for moving the block's source map.
    edits: Vec<(usize, Vec<Edit>)>,
    /// The looks of its links that have one, by target.
    looks: Vec<(String, (Span, LinkPaint))>,
}

struct LinkedDoc {
    /// The parse it was linked from, held so its address isn't reused while this is kept.
    from: (Rc<Vec<Block>>, Rc<[BlockMap]>),
    out: (Rc<Vec<Block>>, Rc<[BlockMap]>, Meta, Looks),
}

/// A function's id and a block's content digest.
type BlockKey = (u64, (u64, u64));

struct Caches {
    /// `None` for a block the function found nothing in.
    blocks: Budget<BlockKey, Option<Rc<Linked>>>,
    docs: Budget<(u64, usize), LinkedDoc>,
}

impl Caches {
    fn new() -> Self {
        rune::register_thread_rest_hook(rest);
        Caches { blocks: Budget::new(CACHE_BYTES), docs: Budget::new(CACHE_BYTES) }
    }
}

fn rest() {
    CACHES
        .try_with(|c| {
            if let Ok(mut c) = c.try_borrow_mut() {
                c.blocks.rest();
                c.docs.rest();
            }
        })
        .ok();
}

thread_local! {
    static CACHES: RefCell<Caches> = RefCell::new(Caches::new());
}

#[cfg(test)]
thread_local! {
    /// Runs the link functions were called with.
    pub(super) static RUNS: Cell<usize> = const { Cell::new(0) };
}

impl TextLinks {
    pub(super) fn new<F: Fn(&str) -> Vec<TextLink> + 'static>(key: impl Hash, f: F) -> TextLinks {
        TextLinks { f: Rc::new(f), id: hash_of((TypeId::of::<F>(), key)) }
    }

    /// The parse `(blocks, maps, meta)` with the function's links in it, and their looks.
    pub(super) fn apply(
        &self,
        blocks: Rc<Vec<Block>>,
        maps: Rc<[BlockMap]>,
        meta: Meta,
    ) -> (Rc<Vec<Block>>, Rc<[BlockMap]>, Meta, Looks) {
        if meta.len() != blocks.len() {
            return (blocks, maps, meta, Looks::default());
        }
        let doc_key = (self.id, Rc::as_ptr(&blocks) as usize);
        if let Some(out) = CACHES.with_borrow_mut(|c| {
            c.docs
                .get(&doc_key)
                .filter(|d| Rc::ptr_eq(&d.from.0, &blocks) && Rc::ptr_eq(&d.from.1, &maps))
                .map(|d| d.out.clone())
        }) {
            return out;
        }
        let linked: Vec<Option<Rc<Linked>>> =
            blocks.iter().enumerate().map(|(i, b)| self.block(b, maps.get(i), &meta[i])).collect();
        let looks: Looks = Rc::new(linked.iter().flatten().flat_map(|l| l.looks.iter().cloned()).collect());
        let out = if linked.iter().all(Option::is_none) {
            (blocks.clone(), maps.clone(), meta, looks)
        } else {
            let new_blocks: Vec<Block> = blocks
                .iter()
                .zip(&linked)
                .map(|(b, l)| l.as_ref().map_or_else(|| b.clone(), |l| l.block.clone()))
                .collect();
            let new_maps: Rc<[BlockMap]> = maps
                .iter()
                .enumerate()
                .map(|(i, map)| {
                    let mut map = map.clone();
                    if let Some(Some(l)) = linked.get(i)
                        && !l.edits.is_empty()
                    {
                        remap(&blocks[i], &mut map, &l.edits);
                    }
                    map
                })
                .collect();
            let new_meta: Meta = meta
                .iter()
                .zip(&linked)
                .map(|(m, l)| l.as_ref().map_or_else(|| m.clone(), |l| l.meta.clone()))
                .collect();
            (Rc::new(new_blocks), new_maps, new_meta, looks)
        };
        let bytes = 64 * blocks.len() + 2 * out.0.iter().map(text_bytes).sum::<usize>() + 128;
        CACHES.with_borrow_mut(|c| c.docs.insert(doc_key, LinkedDoc { from: (blocks, maps), out: out.clone() }, bytes));
        out
    }

    /// Block `b` linked, or `None` when the function finds nothing in it.
    fn block(&self, b: &Block, map: Option<&BlockMap>, meta: &PreBlock) -> Option<Rc<Linked>> {
        let key = (self.id, meta.digest);
        if let Some(hit) = CACHES.with_borrow_mut(|c| c.blocks.get(&key).cloned()) {
            return hit;
        }
        let mut block = b.clone();
        let (mut any, mut edits, mut looks) = (false, Vec::new(), Vec::new());
        visit(&mut block, map, |at, inl| {
            let e = self.inline(inl, &mut any, &mut looks);
            if !e.is_empty() {
                edits.push((at, e));
            }
        });
        let linked = any.then(|| {
            let meta = precompute_block(&block, map);
            Rc::new(Linked { block, meta, edits, looks })
        });
        let bytes = linked
            .as_ref()
            .map_or(0, |l| 2 * text_bytes(&l.block) + l.meta.heap_bytes() + 24 * l.edits.len() + 64 * l.looks.len())
            + 128;
        CACHES.with_borrow_mut(|c| c.blocks.insert(key, linked.clone(), bytes));
        linked
    }

    /// Links what the function finds in `inl`'s runs, setting `any` when it finds something and
    /// adding the looks it gives to `looks`, and returns the replaced ranges, in order.
    fn inline(&self, inl: &mut Inline, any: &mut bool, looks: &mut Vec<(String, (Span, LinkPaint))>) -> Vec<Edit> {
        let mut found: Vec<(Range<usize>, String, Option<String>)> = Vec::new();
        for run in runs(inl) {
            #[cfg(test)]
            RUNS.with(|n| n.set(n.get() + 1));
            let text = &inl.text[run.clone()];
            let mut links = (self.f)(text);
            links.sort_by_key(|l| l.range.start);
            let mut end = 0;
            for l in links {
                let r = l.range;
                if r.start < end
                    || r.start >= r.end
                    || r.end > text.len()
                    || !text.is_char_boundary(r.start)
                    || !text.is_char_boundary(r.end)
                    || l.text.as_deref() == Some("")
                {
                    continue;
                }
                end = r.end;
                if let Some(look) = l.look {
                    looks.push((l.target.clone(), look));
                }
                found.push((run.start + r.start..run.start + r.end, l.target, l.text));
            }
        }
        if found.is_empty() {
            return Vec::new();
        }
        *any = true;
        let edits: Vec<Edit> =
            found.iter().filter_map(|(r, _, t)| t.as_ref().map(|t| (r.start, r.end, t.len()))).collect();
        if !edits.is_empty() {
            let mut text = String::with_capacity(inl.text.len());
            let mut at = 0;
            for (r, _, t) in &found {
                if let Some(t) = t {
                    text.push_str(&inl.text[at..r.start]);
                    text.push_str(t);
                    at = r.end;
                }
            }
            text.push_str(&inl.text[at..]);
            inl.text = text;
            inl.spans.retain_mut(|sp| {
                (sp.0, sp.1) = (moved(sp.0, &edits, false), moved(sp.1, &edits, true));
                sp.0 < sp.1
            });
            for l in &mut inl.links {
                (l.0, l.1) = (moved(l.0, &edits, false), moved(l.1, &edits, true));
            }
        }
        let found = found
            .into_iter()
            .map(|(r, target, _)| (moved(r.start, &edits, false), moved(r.end, &edits, true), target))
            .collect();
        add_links(inl, found);
        edits
    }
}

/// The ranges of `inl.text` outside inline code, links and math.
fn runs(inl: &Inline) -> Vec<Range<usize>> {
    let mut excluded: Vec<(usize, usize)> = inl
        .spans
        .iter()
        .filter(|(_, _, st)| matches!(st, Style::Code | Style::CodePad | Style::Link | Style::Math))
        .map(|&(a, b, _)| (a, b))
        .chain(inl.links.iter().map(|&(a, b, _)| (a, b)))
        .collect();
    excluded.sort_unstable_by_key(|&(a, _)| a);
    let mut out = Vec::new();
    let mut at = 0;
    for (a, b) in excluded {
        if at < a {
            out.push(at..a);
        }
        at = at.max(b);
    }
    if at < inl.text.len() {
        out.push(at..inl.text.len());
    }
    out
}

/// Where byte `pos` of an inline's text lands once `edits` replace ranges of it. A position
/// inside a replaced range goes to the replacement's start, or its end when `end` is set, so a
/// style over part of a replaced range covers all of what replaces it.
fn moved(pos: usize, edits: &[Edit], end: bool) -> usize {
    let mut shift = 0isize;
    for &(a, b, n) in edits {
        if pos >= b {
            shift += n as isize - (b - a) as isize;
        } else if pos > a {
            return (a as isize + shift) as usize + if end { n } else { 0 };
        } else {
            break;
        }
    }
    (pos as isize + shift) as usize
}

/// Calls `f(ordinal, inline)` on every inline of `block` in document order (paragraphs,
/// headings, list items, quotes and table cells). A deep tail, the source lines past the
/// nesting bound kept as they were written (`map` says which paragraph is one), has no runs.
fn visit(block: &mut Block, map: Option<&BlockMap>, mut f: impl FnMut(usize, &mut Inline)) {
    let mut at = 0;
    let mut stack = vec![(block, map)];
    while let Some((b, m)) = stack.pop() {
        match b {
            Block::Para(inl) | Block::Heading(_, inl) => {
                if !matches!(m, Some(BlockMap::DeepTail { .. })) {
                    f(at, inl);
                    at += 1;
                }
            }
            Block::Table(t) => {
                for inl in t.head.iter_mut().chain(t.rows.iter_mut().flatten()) {
                    f(at, inl);
                    at += 1;
                }
            }
            Block::List { items, .. } => {
                let maps = match m {
                    Some(BlockMap::List(maps)) => maps.as_slice(),
                    _ => &[],
                };
                for (k, item) in items.iter_mut().enumerate().rev() {
                    for (j, child) in item.iter_mut().enumerate().rev() {
                        stack.push((child, maps.get(k).and_then(|im| im.get(j))));
                    }
                }
            }
            Block::Quote(inner) => {
                let maps = match m {
                    Some(BlockMap::Quote(maps)) => maps.as_slice(),
                    _ => &[],
                };
                for (j, child) in inner.iter_mut().enumerate().rev() {
                    stack.push((child, maps.get(j)));
                }
            }
            Block::Code(_) | Block::Rule | Block::Diff(_) | Block::Mermaid(_) | Block::Image { .. } => {}
        }
    }
}

/// Moves `map`, the source map of `block` before linking, by the text replacements `edits`
/// made, visiting the inlines in [`visit`]'s order.
fn remap(block: &Block, map: &mut BlockMap, edits: &[(usize, Vec<Edit>)]) {
    let mut at = 0;
    let mut next = edits.iter().peekable();
    let mut stack = vec![(block, Some(map))];
    while let Some((b, m)) = stack.pop() {
        let mut take = |maps: Vec<Option<&mut SpanMap>>| {
            for sm in maps {
                if let Some((_, e)) = next.next_if(|(k, _)| *k == at)
                    && let Some(sm) = sm
                {
                    for &edit in e.iter().rev() {
                        replace_out(sm, edit);
                    }
                }
                at += 1;
            }
        };
        match b {
            Block::Para(_) | Block::Heading(..) => match m {
                Some(BlockMap::DeepTail { .. }) => {}
                Some(BlockMap::Inline(sm)) => take(vec![Some(sm)]),
                _ => take(vec![None]),
            },
            Block::Table(t) => match m {
                Some(BlockMap::Table { head, rows }) => {
                    let mut maps: Vec<Option<&mut SpanMap>> = Vec::new();
                    let mut head = head.iter_mut();
                    maps.extend(t.head.iter().map(|_| head.next()));
                    let mut rows = rows.iter_mut();
                    for row in &t.rows {
                        let mut cells = rows.next().map(|r| r.iter_mut());
                        maps.extend(row.iter().map(|_| cells.as_mut().and_then(Iterator::next)));
                    }
                    take(maps);
                }
                _ => take((0..t.head.len() + t.rows.iter().map(Vec::len).sum::<usize>()).map(|_| None).collect()),
            },
            Block::List { items, .. } => {
                let mut maps = match m {
                    Some(BlockMap::List(maps)) => {
                        maps.iter_mut().map(|im| im.iter_mut().map(Some).collect::<Vec<_>>()).collect::<Vec<_>>()
                    }
                    _ => Vec::new(),
                };
                let mut children = Vec::new();
                for (k, item) in items.iter().enumerate() {
                    for (j, child) in item.iter().enumerate() {
                        children.push((child, maps.get_mut(k).and_then(|im| im.get_mut(j)).and_then(Option::take)));
                    }
                }
                stack.extend(children.into_iter().rev());
            }
            Block::Quote(inner) => {
                let mut maps = match m {
                    Some(BlockMap::Quote(maps)) => maps.iter_mut().map(Some).collect::<Vec<_>>(),
                    _ => Vec::new(),
                };
                let children: Vec<_> = inner
                    .iter()
                    .enumerate()
                    .map(|(j, child)| (child, maps.get_mut(j).and_then(Option::take)))
                    .collect();
                stack.extend(children.into_iter().rev());
            }
            Block::Code(_) | Block::Rule | Block::Diff(_) | Block::Mermaid(_) | Block::Image { .. } => {}
        }
    }
}

/// Moves `map` past the replacement of its drawn text `a..b` by `n` bytes: what maps into the
/// range maps, as one piece, onto the replacement.
fn replace_out(map: &mut SpanMap, (a, b, n): Edit) {
    let shift = |r: Range<usize>| r.start - (b - a) + n..r.end - (b - a) + n;
    let (mut lo, mut hi) = (usize::MAX, 0);
    let mut out = Vec::with_capacity(map.0.len() + 1);
    for (src, o) in map.0.drain(..) {
        if o.end <= a {
            out.push((src, o));
            continue;
        }
        if o.start >= b {
            out.push((src, shift(o)));
            continue;
        }
        let even = src.len() == o.len();
        if o.start < a && even {
            out.push((src.start..src.start + (a - o.start), o.start..a));
        }
        let (s0, s1) = if even {
            (src.start + (a.max(o.start) - o.start), src.start + (b.min(o.end) - o.start))
        } else {
            (src.start, src.end)
        };
        (lo, hi) = (lo.min(s0), hi.max(s1));
        if o.end > b && even {
            out.push((src.start + (b - o.start)..src.end, shift(b..o.end)));
        }
    }
    if lo < hi {
        out.push((lo..hi, a..a + n));
    }
    out.sort_by_key(|(_, o)| o.start);
    map.0 = out;
}

/// The bytes of text in `b`'s inlines.
fn text_bytes(b: &Block) -> usize {
    let mut n = 0;
    let mut stack = vec![b];
    while let Some(b) = stack.pop() {
        match b {
            Block::Para(inl) | Block::Heading(_, inl) => n += inl.text.len(),
            Block::Table(t) => n += t.head.iter().chain(t.rows.iter().flatten()).map(|c| c.text.len()).sum::<usize>(),
            Block::List { items, .. } => stack.extend(items.iter().flatten()),
            Block::Quote(inner) => stack.extend(inner.iter()),
            Block::Code(s) | Block::Diff(s) | Block::Mermaid(s) => n += s.len(),
            Block::Rule | Block::Image { .. } => {}
        }
    }
    n
}

#[cfg(test)]
#[path = "text_links_tests.rs"]
mod tests;
