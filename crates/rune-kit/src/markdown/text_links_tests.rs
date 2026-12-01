use rune::{Cx, Env, Runtime};

use super::super::*;
use super::{RUNS, TextLink, TextLinks};

/// `@block/parcel` mentions, linked to `parcel:block/parcel` and drawn as "Block b, parcel p".
fn mentions(run: &str) -> Vec<TextLink> {
    let mut out = Vec::new();
    for (at, _) in run.match_indices('@') {
        let body = &run[at + 1..];
        let end = body.find(|c: char| !(c.is_ascii_digit() || c == '/')).unwrap_or(body.len());
        if let Some((block, parcel)) = body[..end].split_once('/')
            && !block.is_empty()
            && !parcel.is_empty()
        {
            out.push(
                TextLink::new(at..at + 1 + end, format!("parcel:{block}/{parcel}"))
                    .text(format!("Block {block}, parcel {parcel}")),
            );
        }
    }
    out
}

fn linked(src: &str, key: u64) -> (Rc<Vec<Block>>, Rc<[BlockMap]>) {
    let ((blocks, _, _, _, maps), meta) = doc_cached_with_meta(src, true, Dialect::default());
    let (blocks, maps, ..) = TextLinks::new(key, mentions).apply(blocks, maps, meta);
    (blocks, maps)
}

/// Every inline of `blocks` with its source map, in document order.
fn inlines<'a>(blocks: &'a [Block], maps: &'a [BlockMap]) -> Vec<(&'a Inline, Option<&'a SpanMap>)> {
    let mut out = Vec::new();
    let mut stack: Vec<(&Block, Option<&BlockMap>)> = blocks.iter().zip(maps.iter().map(Some)).rev().collect();
    while let Some((b, m)) = stack.pop() {
        match (b, m) {
            (Block::Para(inl) | Block::Heading(_, inl), Some(BlockMap::Inline(sm))) => out.push((inl, Some(sm))),
            (Block::Para(inl) | Block::Heading(_, inl), _) => out.push((inl, None)),
            (Block::Table(t), Some(BlockMap::Table { head, rows })) => {
                out.extend(t.head.iter().zip(head.iter().map(Some)));
                out.extend(t.rows.iter().flatten().zip(rows.iter().flatten().map(Some)));
            }
            (Block::List { items, .. }, Some(BlockMap::List(im))) => {
                stack.extend(items.iter().zip(im).flat_map(|(item, m)| item.iter().zip(m.iter().map(Some))).rev());
            }
            (Block::Quote(inner), Some(BlockMap::Quote(im))) => {
                stack.extend(inner.iter().zip(im.iter().map(Some)).rev())
            }
            _ => {}
        }
    }
    out
}

fn targets(blocks: &[Block], maps: &[BlockMap]) -> Vec<String> {
    inlines(blocks, maps).into_iter().flat_map(|(inl, _)| inl.links.iter().map(|l| l.2.clone())).collect()
}

/// The links of `inl` with the text drawn for each, checked against its `Style::Link` spans.
fn drawn_links(inl: &Inline) -> Vec<(&str, &str)> {
    let spans: Vec<(usize, usize)> = inl.spans.iter().filter(|s| s.2 == Style::Link).map(|s| (s.0, s.1)).collect();
    let mut ranges: Vec<(usize, usize)> = inl.links.iter().map(|l| (l.0, l.1)).collect();
    ranges.sort_unstable();
    let mut sorted_spans = spans.clone();
    sorted_spans.sort_unstable();
    assert_eq!(sorted_spans, ranges, "a Style::Link span over each link of {:?}", inl.text);
    inl.links.iter().map(|(a, b, t)| (&inl.text[*a..*b], t.as_str())).collect()
}

/// Each piece of `map` that maps byte for byte maps text that reads the same, and nothing maps
/// past the end of `text`.
fn assert_map_reads(src: &str, text: &str, map: &SpanMap) {
    for (s, o) in &map.0 {
        assert!(o.end <= text.len(), "{o:?} past {text:?}");
        if s.len() == o.len() {
            assert_eq!(&src[s.clone()], &text[o.clone()], "{map:?}");
        }
    }
    assert!(map.0.windows(2).all(|w| w[0].1.end <= w[1].1.start), "pieces in order: {map:?}");
}

#[test]
fn links_text_runs_and_leaves_code_links_and_fences_alone() {
    let src = "See @410/8 and `@1/1` and ``@2/2`` here.\n\n\
        [about @3/3](https://example.com) **@4/4**\n\n\
        ~~~\n@5/5\n~~~\n\n    @6/6\n\n```\n@7/7\n```\n\n\
        - item @8/8\n\n> quote @9/9\n\n\
        | a | b |\n|---|---|\n| @10/10 | x |\n";
    let (blocks, maps) = linked(src, 0);
    assert_eq!(
        targets(&blocks, &maps),
        ["parcel:410/8", "https://example.com", "parcel:4/4", "parcel:8/8", "parcel:9/9", "parcel:10/10",]
    );
    let all = inlines(&blocks, &maps);
    let (first, _) = all[0];
    let code_spans: Vec<&str> =
        first.spans.iter().filter(|s| s.2 == Style::Code).map(|s| &first.text[s.0..s.1]).collect();
    assert_eq!(code_spans, ["@1/1", "@2/2"], "single- and double-backtick code spans keep their text");
    assert_eq!(drawn_links(first), [("Block 410, parcel 8", "parcel:410/8")]);
    assert_eq!(
        drawn_links(all[1].0),
        [("about @3/3", "https://example.com"), ("Block 4, parcel 4", "parcel:4/4")],
        "no link inside a link"
    );
    let code: Vec<&str> = blocks
        .iter()
        .filter_map(|b| match b {
            Block::Code(c) => Some(c.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(code, ["@5/5", "@6/6", "@7/7"], "tilde fences, indented code and backtick fences keep their text");
}

#[test]
fn replaced_text_keeps_styles_links_and_the_source_map_in_step() {
    let src = "**Hi** @410/8 then [x](https://a.b) and **@1/2** end";
    let (blocks, maps) = linked(src, 0);
    let all = inlines(&blocks, &maps);
    let (inl, map) = all[0];
    assert_eq!(inl.text, "Hi Block 410, parcel 8 then x and Block 1, parcel 2 end");
    assert_eq!(
        drawn_links(inl),
        [("Block 410, parcel 8", "parcel:410/8"), ("x", "https://a.b"), ("Block 1, parcel 2", "parcel:1/2"),]
    );
    let strong: Vec<&str> = inl.spans.iter().filter(|s| s.2 == Style::Strong).map(|s| &inl.text[s.0..s.1]).collect();
    assert_eq!(strong, ["Hi", "Block 1, parcel 2"], "bold around a mention covers its replacement");
    let map = map.expect("a paragraph has a source map");
    assert_map_reads(src, &inl.text, map);
    let label = inl.text.find("Block 410").unwrap();
    let at = src.find("@410/8").unwrap();
    assert!(
        map.0.contains(&(at..at + 6, label..label + "Block 410, parcel 8".len())),
        "the mention maps onto its replacement: {map:?}"
    );
    let then = inl.text.find("then").unwrap();
    assert!(
        map.0
            .iter()
            .any(|(s, o)| o.start <= then && then + 4 <= o.end && &src[s.start + (then - o.start)..][..4] == "then")
    );
}

#[test]
fn a_link_the_function_gets_wrong_is_dropped() {
    let src = "café @1/1 and more";
    let ((blocks, _, _, _, maps), meta) = doc_cached_with_meta(src, true, Dialect::default());
    let (blocks, maps, ..) = TextLinks::new("bad", |run: &str| {
        vec![
            TextLink::new(1..4, "inside a character"),
            TextLink::new(6..10, "kept"),
            TextLink::new(8..12, "overlaps the one before"),
            TextLink::new(12..12, "empty"),
            TextLink::new(15..40, "past the end"),
            TextLink::new(14..18, "no text").text(""),
            TextLink::new(0..run.len().min(3), "fine").text("CAFÉ"),
        ]
    })
    .apply(blocks, maps, meta);
    let all = inlines(&blocks, &maps);
    assert_eq!(drawn_links(all[0].0), [("CAFÉ", "fine"), ("@1/1", "kept")]);
    assert_eq!(all[0].0.text, "CAFÉé @1/1 and more");
    assert_map_reads(src, &all[0].0.text, all[0].1.unwrap());
}

#[test]
fn a_press_on_a_found_link_reaches_on_link_with_its_target() {
    #[derive(Default)]
    struct App {
        opened: Vec<String>,
    }
    fn view(_: &App, _: &mut Cx<App>) -> El {
        Markdown::new("Parcel @410/8 is new. See `@1/1`.")
            .text_links(0u8, mentions)
            .on_link(|s: &mut App, url| s.opened.push(url.to_owned()))
            .render(&MarkdownStyle::neutral(true))
    }
    let mut rt = Runtime::new(App::default(), view, (500.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let links: Vec<Option<String>> = rt.elements().into_iter().filter(|e| e.role == "link").map(|e| e.key).collect();
    assert_eq!(links, [Some("parcel:410/8".to_owned())]);
    let (x, y) = rt.find("parcel:410/8").expect("the link is drawn");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.opened, ["parcel:410/8"]);
}

#[test]
fn links_are_cached_by_key_and_a_new_key_links_again_without_parsing_again() {
    struct App {
        key: u64,
        src: String,
    }
    fn view(s: &App, _: &mut Cx<App>) -> El {
        Markdown::new(&s.src)
            .text_links(s.key, mentions)
            .on_link(|_: &mut App, _| {})
            .render(&MarkdownStyle::neutral(true))
    }
    let src = "One @1/1.\n\nTwo @2/2 and `@3/3`.\n\n- three @4/4".to_owned();
    let runs = || RUNS.with(Cell::get);
    let before = (runs(), PARSES.get().0);
    let mut rt = Runtime::new(App { key: 1, src }, view, (500.0, 400.0), Env::new(true, 1.0));
    rt.frame(0.0);
    // "One @1/1.", "Two @2/2 and " and ".", "three @4/4".
    assert_eq!(runs() - before.0, 4);
    for _ in 0..3 {
        rt.invalidate();
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(runs() - before.0, 4, "drawing the same document again calls nothing");
    rt.update(|s, _| s.key = 2);
    rt.frame(1.0 / 60.0);
    assert_eq!(runs() - before.0, 8, "a new key links every block again");
    assert_eq!(PARSES.get().0 - before.1, 1, "on the parse it had");
}

#[test]
fn a_stream_links_only_the_blocks_still_arriving() {
    struct App {
        src: String,
    }
    fn view(s: &App, _: &mut Cx<App>) -> El {
        Markdown::new(&s.src)
            .streaming(true)
            .text_links(0u8, mentions)
            .on_link(|_: &mut App, _| {})
            .render(&MarkdownStyle::neutral(true))
    }
    let runs = || RUNS.with(Cell::get);
    let mut rt = Runtime::new(
        App { src: "First @1/1.\n\nSecond @2/2.\n\nThird".into() },
        view,
        (500.0, 400.0),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    for (i, more) in [" @3", "/3", " and", " @4/4."].into_iter().enumerate() {
        let before = runs();
        rt.update(move |s, _| s.src.push_str(more));
        rt.frame((i + 1) as f64 / 60.0);
        assert_eq!(runs() - before, 1, "only the last paragraph after {more:?}");
    }
    let links: Vec<Option<String>> = rt.elements().into_iter().filter(|e| e.role == "link").map(|e| e.key).collect();
    assert_eq!(links, ["parcel:1/1", "parcel:2/2", "parcel:3/3", "parcel:4/4"].map(|t| Some(t.to_owned())));
}

#[test]
fn a_document_drawn_again_unchanged_keeps_its_linked_parse() {
    let ((blocks, _, _, _, maps), meta) = doc_cached_with_meta("Plain @1/1 text", true, Dialect::default());
    let links = TextLinks::new(9u8, mentions);
    let a = links.apply(blocks.clone(), maps.clone(), meta.clone());
    let b = links.apply(blocks.clone(), maps.clone(), meta.clone());
    assert!(Rc::ptr_eq(&a.0, &b.0) && Rc::ptr_eq(&a.1, &b.1));
    let none = TextLinks::new(9u8, |_: &str| Vec::new()).apply(blocks.clone(), maps.clone(), meta);
    assert!(
        Rc::ptr_eq(&none.0, &blocks) && Rc::ptr_eq(&none.1, &maps),
        "a function that finds nothing leaves the parse as it is"
    );
}

#[test]
fn a_text_links_style_draws_it_ahead_of_the_apps_look_for_its_target() {
    let soft = Color { r: 0.1, g: 0.2, b: 0.9, a: 0.2 };
    let accent = Color { r: 0.1, g: 0.2, b: 0.9, a: 1.0 };
    let styled = move |run: &str| -> Vec<TextLink> {
        mentions(run)
            .into_iter()
            .map(|l| l.style(Span::new(0, 0).color(accent).bg(soft, 2.0), LinkPaint::new().underline(accent)))
            .collect()
    };
    let src = "See @410/8 and [the site](https://example.com).";
    let ((blocks, sources, tasks, _, maps), meta) = doc_cached_with_meta(src, true, Dialect::default());
    let (blocks, _, _, looks) = TextLinks::new("styled", styled).apply(blocks, maps, meta);
    assert_eq!(looks.len(), 1, "the parcel's look, by its target");
    let app_bg = Color { r: 0.5, g: 0.5, b: 0.5, a: 1.0 };
    let app: LinkLook = Rc::new(move |_| Some((Span::new(0, 0).bg(app_bg, 1.0), LinkPaint::new())));
    let style = MarkdownStyle::neutral(true);
    let r = Renderer {
        s: style.clone(),
        highlights: Vec::new(),
        reveal: 0.0,
        streaming: false,
        on_link: None,
        on_link_secondary: None,
        on_link_hover: None,
        link_menu: true,
        link_look: links::with_looks(Some(app), looks),
        link_help: None,
        link_ring: None,
        link_targets: None,
        code_link: None,
        on_task: None,
        tasks_read_only: false,
        selectable: false,
        scroll_wide: false,
        wrap_anywhere: false,
        hard_breaks: false,
        tentative: None,
        highlighter: Highlighter::builtin(),
        sources,
        next_source: Cell::new(0),
        next_diff: Cell::new(0),
        tasks,
        next_task: Cell::new(0),
        current_block_key: RefCell::new("b0".into()),
        #[cfg(feature = "mermaid")]
        diagram_frame: None,
        #[cfg(feature = "mermaid")]
        diagram_frame_key: None,
        code_frame: None,
        diff_frame: None,
        quote_frame: None,
        link_favicon: None,
        emoji: None,
        images: None,
        on_image: None,
        missing_image: MissingImage::Glyph,
        trailing_last_line: RefCell::new(None),
        flow: Cell::default(),
        justify: false,
        reveal_lines: None,
    };
    let Block::Para(inl) = &blocks[0] else { panic!("a paragraph") };
    let spans = r.spans(inl, style.body);
    let over = |text: &str| {
        let at = inl.text.find(text).unwrap_or_else(|| panic!("{text:?} in {:?}", inl.text));
        spans.iter().find(|s| s.start as usize == at && s.end as usize == at + text.len()).cloned()
    };
    let parcel = over("Block 410, parcel 8").expect("the parcel link's span");
    assert_eq!((parcel.bg, parcel.color, parcel.bg_pad), (Some(soft), Some(accent), 2.0), "the text link's own look");
    let site = over("the site").expect("the written link's span");
    assert_eq!(site.bg, Some(app_bg), "the app's look for every other link");
}

#[test]
fn a_link_the_app_refuses_draws_as_its_text() {
    #[derive(Default)]
    struct S {
        pressed: Vec<String>,
    }
    fn view(_: &S, _: &mut Cx<S>) -> El {
        let k = Kit::neutral(true);
        let src = "[site](https://example.com), [hosts](file:///etc/hosts), [run](javascript:alert(1)) and @410/8.";
        col().w(500.0).child(
            Markdown::new(src)
                .text_links(0u8, mentions)
                .link_targets(|url| url.starts_with("https:") || url.starts_with("parcel:"))
                .on_link(|s: &mut S, url| s.pressed.push(url.to_owned()))
                .build(&k),
        )
    }
    let mut rt = Runtime::new(S::default(), view, (500.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    assert!(rt.find("https://example.com").is_some() && rt.find("parcel:410/8").is_some(), "the links it takes");
    for refused in ["file:///etc/hosts", "javascript:alert(1)"] {
        assert!(rt.find(refused).is_none(), "{refused} is no link");
    }
    let text = rt.elements().into_iter().filter_map(|e| e.text).collect::<String>();
    assert!(text.contains("hosts") && text.contains("run"), "their text stays: {text:?}");
    let (x, y) = rt.find("https://example.com").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    assert_eq!(rt.state.pressed, ["https://example.com"]);
}

#[test]
fn html_kept_as_text_reads_as_written() {
    let html = Dialect { html_text: true, ..Dialect::default() };
    let para = |src: &str, dialect| match &parse_doc_with(src, true, dialect).0[..] {
        [Block::Para(inl)] => inl.text.clone(),
        other => panic!("one paragraph from {src:?}: {other:?}"),
    };
    assert_eq!(para("Replace <name> with **it**.", html), "Replace <name> with it.");
    assert_eq!(para("Replace <name> with **it**.", Dialect::default()), "Replace  with it.", "dropped by default");
    assert_eq!(para("<div>\nhello\n</div>", html), "<div>\nhello\n</div>", "a block as a paragraph of its lines");
    assert!(parse_doc_with("<div>\nhello\n</div>", true, Dialect::default()).0.is_empty(), "dropped by default");
    let code = parse_doc_with("```\n<b>\n```", true, html).0;
    assert!(matches!(&code[..], [Block::Code(c)] if c == "<b>\n" || c == "<b>"), "code stays code: {code:?}");

    fn view(on: &bool, _: &mut Cx<bool>) -> El {
        col().w(400.0).child(Markdown::new("Ask <agent> to run it.").html_as_text(*on).build(&Kit::neutral(true)))
    }
    let shown = |on: bool| {
        let mut rt = Runtime::new(on, view, (400.0, 100.0), Env::new(true, 1.0));
        rt.frame(0.0);
        // Bidi isolates the text element adds around runs are invisible.
        rt.elements().into_iter().filter_map(|e| e.text).collect::<String>().replace(['\u{2066}', '\u{2069}'], "")
    };
    assert!(shown(true).contains("Ask <agent> to run it."), "{:?}", shown(true));
    assert!(!shown(false).contains("<agent>"));
}
