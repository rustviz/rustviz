//! The book and playground ship the same small crops of a real timeline.
//! To add a row, give its SVG the mark's data-sample and a viewBox on
//! steps/4/key.rs (or point data-example at another steps fixture).
//! Regenerate just the SVG contents with
//! RV_UPDATE_KEY=1 cargo test -p rustviz-plugin --test steps page::key::key_samples_match_rendered_marks
use super::{draw, Document, Node};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

mod forks;

// A dashed shaft keeps the width of the original loan on the way
// back. Neither width nor left versus right tells us which end this is.
fn shaft<'a>(mark: Node<'a, 'a>) -> Node<'a, 'a> {
    mark.children()
        .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
        .unwrap()
}

fn arrow(mark: Node<'_, '_>) -> &'static str {
    let shaft = shaft(mark);
    let width = shaft.attribute("stroke-width").unwrap();
    let dash = shaft.attribute("stroke-dasharray");
    let event = mark.attribute("data-rv-event").unwrap();
    match (event, width, dash) {
        ("borrow", "4", Some("5 3")) => "borrow_mut",
        ("borrow", "2", Some("5 3")) if mark.children().any(|n| n.has_tag_name("text")) => "field",
        ("borrow", "2", Some("5 3")) => "borrow",
        ("end_borrow", "4", Some("5 3")) => "end_borrow_mut",
        ("end_borrow", "2", Some("5 3")) => "end_borrow",
        ("init_ref_param", "2" | "4", None) => {
            assert_eq!(mark.attribute("data-rv-var"), Some("caller"));
            "from-caller"
        }
        ("move", "4", None) | ("copy" | "slice", "2", None)
            if mark.attribute("data-rv-to") == Some("caller") =>
        {
            "to-caller"
        }
        ("move", "4", None) => "move",
        // A conversion makes a new &str. The thin, solid arrow
        // carries that Copy value. Its caption says how it arose.
        ("copy" | "slice", "2", None) => "copy",
        other => panic!("unrecognized arrow {other:?}"),
    }
}

// Neither part of a store through a reference may hide the other.
// The page reader has already checked the exact path of the star.
fn dot(mark: Node<'_, '_>) -> &'static str {
    let parts: Vec<_> = mark
        .children()
        .filter(Node::is_element)
        .map(|n| n.tag_name().name())
        .collect();
    // A label identifies the selected field independently of
    // the dot, the triangle and the star. Check all four signs.
    let shape = if let [shapes @ .., "text"] = parts.as_slice() {
        let label = mark.last_element_child().unwrap().text().unwrap();
        assert!(
            label.contains('.')
                || label
                    .split_once(" (")
                    .is_some_and(|(owner, field)| !owner.is_empty()
                        && field.len() > 1
                        && field.ends_with(')')),
            "missing field name in {label}"
        );
        shapes
    } else {
        parts.as_slice()
    };
    match (mark.attribute("data-rv-drop"), shape) {
        (None, ["circle"]) => "dot",
        (Some("true"), ["circle", "polygon"]) => "drop",
        (Some("may"), ["circle", "polygon"]) => {
            let triangle = mark.last_element_child().unwrap();
            assert_eq!(triangle.attribute("class"), Some("possible"));
            assert_eq!(triangle.attribute("fill"), Some("none"));
            let visits = forks::ways(mark);
            let drops =
                u64::from_str_radix(mark.attribute("data-rv-drop-ways").unwrap(), 16).unwrap();
            let mixed = mark
                .attribute("data-rv-drop-mixed")
                .map(|v| u64::from_str_radix(v, 16).unwrap())
                .unwrap_or(0);
            assert_eq!(drops & visits, drops);
            assert_eq!(mixed & drops, mixed);
            assert!(drops != 0 && drops & !mixed != visits);
            "possible"
        }
        (None, ["circle", "path"]) => "star",
        (Some("true"), ["circle", "polygon", "path"]) => "star-drop",
        other => panic!("unrecognized dot {other:?}"),
    }
}

// Use both shape and intensity. A sample of an insertion answer
// must itself carry a checked answer on the page.
fn kind<'a>(mark: Node<'a, 'a>) -> &'a str {
    if mark.has_attribute("data-rv-family") {
        assert!(mark.has_tag_name("rect"));
        return "family";
    }
    match mark.attribute("data-rv-kind").unwrap() {
        "line" => {
            assert!(!mark.has_attribute("opacity"));
            let item = &super::details(mark)["items"][0]["fact"];
            assert!(item["Gap"].is_array() || item["Inline"].is_array());
            mark.attribute("data-rv-state").unwrap()
        }
        // Where its state is settled a join looks like an answer. The
        // page check decides where. Only a line answers an edit.
        "connector" | "rail" if !mark.has_attribute("opacity") => {
            mark.attribute("data-rv-state").unwrap()
        }
        "scope" | "connector" | "rail" => {
            assert_eq!(mark.attribute("opacity"), Some("0.32"));
            assert!(!mark.has_attribute("data-rv-state"));
            "faded"
        }
        "leg" if mark.has_attribute("data-rv-control") => "control",
        "leg" => "split",
        "fork" => "ring",
        "stem" => forks::end(mark),
        "header"
            if mark.first_element_child().unwrap().attribute("style")
                == Some("font-style:italic") =>
        {
            let fact = &super::details(mark)["items"][0]["fact"];
            assert!(fact["TestColumn"].is_u64() || fact["ResultColumn"].is_u64());
            "result"
        }
        "dot" => dot(mark),
        "arrow" => arrow(mark),
        // The same lettering is used on temporary columns. Their
        // explicit prefix distinguishes them from a pair like x₁, x₂.
        "temporary" => {
            let label = mark.first_element_child().unwrap().text().unwrap();
            assert!(label.starts_with("the temporary "));
            "header"
        }
        k @ ("header" | "fn" | "build") => k,
        other => panic!("unrecognized mark {other}"),
    }
}

fn numbers(s: &str) -> Vec<usize> {
    s.split([' ', ',']).map(|x| x.parse().unwrap()).collect()
}

fn view_box(sample: Node<'_, '_>) -> [usize; 4] {
    numbers(sample.attribute("viewBox").unwrap())
        .try_into()
        .expect("missing viewBox")
}

fn coord(n: Node<'_, '_>, key: &str) -> usize {
    n.attribute(key).unwrap().parse().unwrap()
}

// An exact copy can still miss the ink after a change of example.
// Keep both strokes of a double line, the whole dot including its
// star, and enough of the shaft to see the dashes behind the head.
fn check_crop(sample: Node<'_, '_>, mark: Node<'_, '_>) {
    let view = view_box(sample);
    let [left, top, width, height] = view;
    assert!(width > 0 && height > 0);
    let (right, bottom) = (left + width, top + height);
    let name = sample.attribute("data-sample").unwrap();
    let point = |x, y| left <= x && x <= right && top <= y && y <= bottom;
    match mark.attribute("data-rv-kind").unwrap() {
        "line" | "scope" | "connector" => {
            for path in mark
                .children()
                .filter(|n| n.attribute("class") != Some("hit"))
            {
                let line = numbers(path.attribute("points").unwrap());
                let [x, y, x2, end] = line[..] else {
                    panic!("expected a vertical line")
                };
                assert!(
                    x == x2 && left < x && x < right && y <= top && bottom <= end,
                    "empty or clipped sample for {name}"
                );
            }
        }
        "dot" => {
            let c = mark.first_element_child().unwrap();
            let (x, y, r) = (coord(c, "cx"), coord(c, "cy"), coord(c, "r"));
            assert!(point(x - r, y + r) && point(x + r, y - r), "clipped {name}");
            if mark.children().any(|n| n.has_tag_name("path")) {
                // Star centred at (+10, -10), with a radius of five including the caps.
                assert!(point(x + 15, y - 15), "clipped star in {name}");
            }
        }
        "arrow" => {
            let shaft = shaft(mark);
            let path = numbers(shaft.attribute("points").unwrap());
            let [from, row, .., x, y] = path[..] else {
                panic!("missing arrowhead")
            };
            assert!(point(x, y), "missing tip ({x}, {y}) in {name} at {view:?}");
            // The head covers nine units and a dash repeats every eight.
            if path.len() == 4 {
                assert!(row == y && top + 5 <= y && y + 5 <= bottom);
                assert!(
                    x.abs_diff(from.clamp(left, right)) >= 9 + 2 * 8,
                    "short {name}"
                );
            } else {
                // Keep both segments of the bend and the whole head.
                assert!(path.len() == 6 && point(from, row) && point(path[2], path[3]));
                assert!(match name {
                    "from-caller" => point(x + 9, y - 5) && point(x + 9, y + 5),
                    "to-caller" => point(x - 5, y + 9) && point(x + 5, y + 9),
                    _ => false,
                });
            }
        }
        "fn" | "build" => {
            let bounds = mark.first_element_child().unwrap();
            assert!(bounds.has_tag_name("rect"));
            let (x, y) = (coord(bounds, "x"), coord(bounds, "y"));
            assert!(point(x, y) && point(x + coord(bounds, "width"), y + coord(bounds, "height")));
        }
        "header" => {
            let text = mark.first_element_child().unwrap();
            assert!(text.has_tag_name("text"));
            assert_eq!(text.text(), sample.attribute("data-label"));
            assert_eq!(coord(text, "x"), left + width / 2);
            assert_eq!(coord(text, "y"), top + height / 2 + 5);
        }
        other => panic!("no sample rule for {other}"),
    }
}

// Keep the drawing's paint and geometry. Leave out tooltip links,
// identities and transparent pointer targets.
fn ink(svg: &str, mark: Node<'_, '_>) -> String {
    let mut group = String::from("<g");
    for attr in ["fill", "stroke", "stroke-width", "opacity"] {
        if let Some(value) = mark.attribute(attr) {
            group.push_str(&format!(r#" {attr}="{value}""#));
        }
    }
    group.push('>');
    for node in mark
        .children()
        .filter(|n| n.attribute("class") != Some("hit"))
    {
        if node.has_tag_name("g") {
            group.push_str(&ink(svg, node));
        } else {
            group.push_str(&svg[node.range()]);
        }
    }
    group.push_str("</g>");
    group
}

fn borrowed_dot<'a>(mark: Node<'a, 'a>, slot: &str, y: usize) -> Node<'a, 'a> {
    let endpoint = mark
        .parent_element()
        .unwrap()
        .children()
        .find(|m| {
            m.attribute("data-rv-kind") == Some("dot")
                && m.attribute("data-rv-var") == Some(slot)
                && coord(m.first_element_child().unwrap(), "cy") == y
        })
        .expect("no dot for this borrow");
    assert_eq!(dot(endpoint), "dot");
    assert_eq!(super::details(endpoint), super::details(mark));
    endpoint
}

// Shorten the span of the bracket for the key. Keep the actual
// two headings at their full size and on the same baseline.
fn group(svg: &str, sample: Node<'_, '_>, frame: Node<'_, '_>) -> String {
    assert_eq!(view_box(sample), [0, 0, 64, 36]);
    let bar = frame.next_sibling_element().unwrap();
    assert!(bar.has_tag_name("path"));
    let x = coord(frame, "x");
    let y = coord(frame, "y");
    let right = x + coord(frame, "width");
    let crop = bar.attribute("d").unwrap();
    assert_eq!(
        crop,
        format!("M {} {} v -5 H {} v 5", x + 12, y + 11, right - 12)
    );
    assert_eq!(bar.attribute("stroke"), frame.attribute("fill"));
    let shade = frame.attribute("opacity").unwrap();
    let radius = coord(frame, "rx");
    let width = bar.attribute("stroke-width").unwrap();
    let mut out = format!(
        r#"<rect width="64" height="36" rx="{radius}" fill="var(--ink)" opacity="{shade}"/><path d="M 7 11 v -5 H 57 v 5" fill="none" stroke="var(--ink)" stroke-width="{width}"/>"#
    );
    let a = bar.next_sibling_element().unwrap();
    let b = a.next_sibling_element().unwrap();
    assert_eq!(
        a.attribute("data-rv-var"),
        frame.attribute("data-rv-family")
    );
    for (mark, label, center) in [(a, "p", 15), (b, "p.x", 44)] {
        assert_eq!(kind(mark), "header");
        let text = mark.first_element_child().unwrap();
        assert_eq!(text.text(), Some(label));
        let at = coord(text, "x");
        assert!(x < at && at < right);
        assert_eq!(coord(text, "y"), y + 27);
        let dx = center - at as isize;
        out.push_str(&format!(
            r#"<g transform="translate({dx} -{y})">{}</g>"#,
            &svg[text.range()]
        ));
    }
    out
}

fn illustration(svg: &str, sample: Node<'_, '_>, mark: Node<'_, '_>) -> String {
    if mark.has_attribute("data-rv-family") {
        return group(svg, sample, mark);
    }
    match sample.attribute("data-sample").unwrap() {
        "split" | "ring" | "control" => return forks::column(svg, sample, mark),
        "result" => return forks::result(svg, sample, mark),
        _ => check_crop(sample, mark),
    }
    let (port, outgoing) = match mark.attribute("data-rv-event") {
        Some("borrow") => ("data-rv-var", true),
        Some("end_borrow") => ("data-rv-to", false),
        _ => return ink(svg, mark),
    };

    // Take the dot from the borrowed column on this very track.
    // In values.push(values.len()) one source line has three such dots.
    let slot = mark.attribute(port).unwrap();
    let path = numbers(shaft(mark).attribute("points").unwrap());
    let [from, y, to, _] = path[..] else {
        panic!("expected a straight arrow")
    };
    let endpoint = borrowed_dot(mark, slot, y);
    check_crop(sample, endpoint);

    // Call arrows point left both going out and coming back. Reflect
    // the entire outgoing sample so the borrowed dot stays on the left.
    let circle = endpoint.first_element_child().unwrap();
    let x = coord(circle, "cx");
    let r = coord(circle, "r");
    let [left, top, width, height] = view_box(sample);
    assert!(from > to);
    let field = sample.attribute("data-sample") == Some("field");
    if field {
        let label = mark.last_element_child().unwrap();
        assert!(outgoing && label.has_tag_name("text"));
        assert_eq!(label.text(), Some("p.x"));
        assert_eq!(coord(label, "y") + 7, y);
        assert_eq!(label.attribute("text-anchor"), Some("end"));
        assert_eq!(coord(label, "x") + 11, x);
        assert!(left + 42 <= coord(label, "x") && coord(label, "x") <= left + width);
        assert!(top + 20 <= y && y + 6 <= top + height);
    } else {
        assert_eq!(y * 2, top * 2 + height);
    }
    let limits = if outgoing {
        assert_eq!(from + r, x);
        (to, x + r)
    } else {
        assert_eq!(to, x + r);
        (x - r, from)
    };
    assert_eq!(limits, (left + 1, left + width - 1));
    let arrow = ink(svg, mark);
    let dot = ink(svg, endpoint);
    // A reflected field name would read backwards. Keep this sample
    // as drawn, with its dot on the right.
    if outgoing && !field {
        let offset = left * 2 + width;
        format!(r#"<g transform="translate({offset} 0) scale(-1 1)">{arrow}{dot}</g>"#)
    } else {
        format!("<g>{arrow}{dot}</g>")
    }
}

// The separately published compiler plugin has no client assets.
fn key_path() -> Option<PathBuf> {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rustviz-lib");
    lib.is_dir().then(|| lib.join("src/key/key.html"))
}

// Check *all* the page examples, including kinds that the sampler
// doesn't yet know how to illustrate.
pub(super) fn check_coverage(timeline: &Document<'_>) {
    let Some(path) = key_path() else { return };
    let html = std::fs::read_to_string(path).unwrap();
    let key = Document::parse(&html).unwrap();
    for mark in timeline
        .descendants()
        .filter(|m| m.has_attribute("data-rv-kind") || m.has_attribute("data-rv-family"))
    {
        let name = kind(mark);
        if matches!(mark.attribute("data-rv-kind"), Some("dot" | "arrow"))
            && mark.children().any(|n| n.has_tag_name("text"))
        {
            assert!(
                key.descendants()
                    .any(|n| n.attribute("data-sample") == Some("field")),
                "no key for the field label"
            );
        }
        assert!(
            key.descendants()
                .any(|n| n.has_tag_name("svg") && n.attribute("data-sample") == Some(name)),
            "no drawing key entry for {name}"
        );
    }
}

#[test]
fn key_samples_match_rendered_marks() {
    let Some(path) = key_path() else { return };
    let mut pages = BTreeMap::from([("4/key", draw("4/key"))]);
    let html = std::fs::read_to_string(&path).unwrap();
    let key = Document::parse(&html).unwrap();
    let mut fresh = html.clone();
    for sample in key.descendants().filter(|n| n.has_tag_name("svg")).rev() {
        let name = sample.attribute("data-sample").unwrap();
        assert!(sample.has_attribute("viewBox"), "missing crop for {name}");
        assert!(sample
            .attribute("aria-label")
            .is_some_and(|s| !s.is_empty()));
        let term = sample.parent_element().unwrap();
        let words = term.next_sibling_element().unwrap();
        assert!(
            term.has_tag_name("dt")
                && words.has_tag_name("dd")
                && words
                    .descendants()
                    .any(|n| n.is_text() && !n.text().unwrap().trim().is_empty()),
            "missing explanation for {name}"
        );

        let example = sample.attribute("data-example").unwrap_or("4/key");
        let page = pages.entry(example).or_insert_with(|| draw(example));
        let svg = page["timeline_panel"].as_str().unwrap();
        let timeline = Document::parse(svg).unwrap();
        let mark = timeline
            .descendants()
            .find(|m| {
                (m.has_attribute("data-rv-kind") || m.has_attribute("data-rv-family"))
                    && kind(*m) == name
                    && match name {
                        "split" | "control" => {
                            m.attribute("data-rv-kind") == Some("leg")
                                && m.has_attribute("data-rv-control") == (name == "control")
                        }
                        "result" => m.attribute("data-rv-kind") == Some("connector"),
                        "faded" => true,
                        _ => !matches!(m.attribute("data-rv-kind"), Some("connector" | "rail")),
                    }
                    && sample.attribute("data-label").is_none_or(|s| {
                        if name == "family" {
                            let binding = m.attribute("data-rv-family");
                            m.parent_element().unwrap().children().any(|h| {
                                h.attribute("data-rv-kind") == Some("header")
                                    && h.attribute("data-rv-var") == binding
                                    && h.attribute("data-rv-label") == Some(s)
                            })
                        } else {
                            m.attribute("data-rv-label") == Some(s)
                        }
                    })
            })
            .unwrap_or_else(|| panic!("{example}.rs has no example of {name}"));

        if name == "faded" {
            let line = mark
                .children()
                .find(|n| n.attribute("class") != Some("hit"))
                .unwrap();
            let label = match (
                super::faded(mark).join(" ").as_str(),
                line.attribute("stroke-dasharray"),
            ) {
                ("5", None) => "Faded thick line",
                ("1.6 1.6", None) => "Faded double line",
                ("4", Some("0 7")) => "Faded dotted line",
                ("1.6 1.6", Some("4 3")) => "Faded short dashes",
                _ => panic!("unrecognized join"),
            };
            assert_eq!(sample.attribute("aria-label"), Some(label));
        }

        let ink = illustration(svg, sample, mark);
        let cut = sample.range();
        assert!(
            html[cut.clone()].ends_with("</svg>"),
            "use an explicit </svg> for {name}"
        );
        let start = cut.start + html[cut.clone()].find('>').unwrap() + 1;
        fresh.replace_range(start..cut.end - "</svg>".len(), &ink);
    }
    if std::env::var("RV_UPDATE_KEY").as_deref() == Ok("1") {
        std::fs::write(path, fresh).unwrap();
    } else {
        assert!(
            html == fresh,
            "outdated illustrations, rerun with RV_UPDATE_KEY=1"
        );
    }
}

#[test]
fn the_key_describes_moving_a_box_and_calls_with_and_without_arrows() {
    // Neither transfer nor destruction requires a String. The borrower
    // needn't be another variable, and a direct call can include the end.
    let page = draw("15/key");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|f| f["drawn"] == true));
    let has = |sample, line, name| {
        doc.descendants()
            .any(|m| super::at(m, line, name) && kind(m) == sample)
    };
    assert!(has("move", "9", "b"));
    assert!(has("drop", "15", "c"));
    assert!(has("borrow", "10", "c") && has("fn", "10", "println!"));
    // next(x) has an input. next(x + 1), next(next(0)) and hello()
    // leave no transfer or call sign on the timeline.
    assert!(has("copy", "11", "x") && has("fn", "11", "next"));
    for line in ["12", "13", "14"] {
        assert!(!doc.descendants().any(|n| {
            matches!(n.attribute("data-rv-kind"), Some("arrow" | "fn"))
                && n.attribute("data-rv-line") == Some(line)
        }));
    }
}

#[test]
fn each_kind_has_its_own_visible_explanation() {
    let Some(path) = key_path() else { return };
    let html = std::fs::read_to_string(path).unwrap();
    let key = Document::parse(&html).unwrap();
    let panel = key.root_element();
    let section = |name| panel.children().find(|n| n.has_tag_name(name)).unwrap();
    // A descendant search also finds text under a template. Read the
    // direct children, allowing only the inline emphasis in the words.
    let text = |node: Node<'_, '_>| {
        let mut s = String::new();
        for n in node.descendants().skip(1) {
            if n.is_text() {
                s.push_str(n.text().unwrap());
            } else {
                assert!(
                    (n.has_tag_name("b") || n.has_tag_name("code")) && n.attributes().len() == 0
                );
            }
        }
        s
    };
    // Every visible word belongs to one of the fields below. A second
    // caption between rows or in a term would escape the comparisons.
    for node in panel.descendants().filter(Node::is_element) {
        assert!(!node.has_tag_name("template") && !node.has_attribute("hidden"));
        if !node.ancestors().skip(1).any(|n| n.has_tag_name("svg")) {
            assert!(!node.has_attribute("style") && !node.has_attribute("aria-hidden"));
        }
        if matches!(node.tag_name().name(), "div" | "dl" | "dt" | "ul") {
            assert!(node.children().filter(Node::is_text).all(|n| n
                .text()
                .unwrap()
                .trim()
                .is_empty()));
        }
    }
    assert_eq!(
        text(section("p")),
        "Read each line for the variable or field named above it. Where you can add a statement, an unfaded line tells you what that one statement can do. Point at that line, a dot or an arrow, or tap it, to read what holds exactly there, and why."
    );
    assert!(section("p")
        .children()
        .any(|n| n.has_tag_name("b") && n.text() == Some("that one statement")));
    let parts: Vec<_> = panel
        .children()
        .filter(Node::is_element)
        .map(|n| n.tag_name().name())
        .collect();
    assert_eq!(parts, ["div", "p", "p", "dl", "strong", "ul"]);
    let follow = section("p").next_sibling_element().unwrap();
    assert_eq!(follow.attribute("id"), Some("rv-drawing-key-follow"));
    assert_eq!(
        panel.attribute("aria-describedby"),
        Some("rv-drawing-key-intro rv-drawing-key-follow")
    );
    assert_eq!(text(follow), "Click or tap a line of a fork to follow that way. Tap again to let go. A ring around a hollow triangle means every selected way drops a value there.");
    assert_eq!(
        text(section("div").first_element_child().unwrap()),
        "How to read a drawing."
    );
    assert_eq!(text(section("strong")), "What isn't drawn");
    let labels: Vec<_> = section("dl")
        .descendants()
        .filter(|n| n.has_tag_name("svg"))
        .map(|n| n.attribute("aria-label").unwrap())
        .collect();
    assert_eq!(
        labels,
        [
            "Thick line",
            "Double line",
            "Dotted line",
            "Short dashes",
            "Faded thick line",
            "Faded double line",
            "Faded dotted line",
            "Faded short dashes",
            "Fork with two legs",
            "Ring on a column",
            "Grey fork with no name",
            "Thin grey line from a dot",
            "Dot",
            "Thick arrow",
            "Thin arrow",
            "Thick dashed arrow from a dot",
            "Thin dashed arrow from a dot",
            "Thick dashed arrow back to a dot",
            "Thin dashed arrow back to a dot",
            "A bracket over p and p.x",
            "The field p.x above an arrow",
            "Dot with a triangle",
            "Dot with a hollow triangle",
            "Star at a dot",
            "Star at a dot with a triangle",
            "Arrow coming in from above",
            "Arrow turning up",
            "Italic f",
            "Numbered diamond, 1",
            "x subscript 1",
            "x subscript 2",
        ]
    );
    let mut rows = section("dl").children().filter(Node::is_element);
    for (samples, words) in [
        ("full_privilege", "You can read it, change it or borrow it mutably."),
        ("partial_privilege", concat!(
            "You can read it, but not borrow it mutably. ",
            "You can't move it while it's borrowed or still needed later. ",
            "Where you can add a statement, the hover says whether you can write through a &mut reference."
        )),
        ("hidden", "The name here means another variable."),
        ("full_privilege_uninit", concat!(
            "You can't use this variable or field as a whole here. Where you can add a statement, the hover says why. ",
            "You may still be able to give it a new value."
        )),
        ("faded faded faded faded", "This just joins the marks. It says nothing about what you can do here."),
        ("split", "One line for each way through an if or match, left to right in code order. In an if without else, the right leg skips the block."),
        ("ring", "The ways part or meet here."),
        ("control", "A grey fork with no name shows the ways through the code. It carries no value."),
        ("result", "A thin grey line from a dot carries the result of an expression."),
        ("dot", "Something happens here."),
        ("move", "A value moves, for example a String."),
        ("copy", "A value that can be copied, such as a number, is passed on."),
        ("borrow_mut", "A mutable borrow starts here, or is reserved for a call. The arrow leads away from what was borrowed."),
        ("borrow", "A variable, a field or what a reference points to is borrowed immutably. The arrow leads away from it."),
        ("end_borrow_mut end_borrow", "That borrow ends. The arrow leads back to what was borrowed. If a call's borrow has no arrow back, it ends by the time the call returns."),
        ("family", "A group shows the whole variable first, then the fields you use."),
        ("field", "A field name by a mark identifies the field in use. On an enum, x (Some) means the value inside Some. x (Letter/to) names the to field of Letter."),
        ("drop", "A value is dropped, for example a String."),
        ("possible", "Dropped here on some paths. This can depend on the variant."),
        ("star star-drop", "With a reference r, a star means reading or writing through it, as in *r or r.name."),
        ("from-caller to-caller", "A value comes from the caller or goes back to it."),
        ("fn", "A function call. One call can have several signs. A ƒ without an arrow means the result isn't kept."),
        ("build", "A value that's being put together, for example a struct or a tuple."),
        ("header header", "Two variables with the same name, numbered in the order of their declarations."),
    ] {
        let term = rows.next().unwrap();
        let explanation = rows.next().unwrap();
        assert!(term.has_tag_name("dt") && explanation.has_tag_name("dd"));
        assert_eq!(explanation.attributes().len(), 0);
        let illustrations: Vec<_> = term.children().filter(Node::is_element).map(|n| {
            assert!(n.has_tag_name("svg"));
            assert_eq!(n.attribute("role"), Some("img"));
            assert!(n.attributes().all(|a| matches!(a.name(),
                "role" | "aria-label" | "viewBox" | "data-sample" | "data-example" | "data-label"
            )));
            n.attribute("data-sample").unwrap()
        }).collect();
        assert_eq!(illustrations.join(" "), samples);
        assert_eq!(term.attribute("class"), (samples == "end_borrow_mut end_borrow").then_some("rv-key-back"));
        if samples.starts_with("faded") {
            assert_eq!(term.attribute("aria-label"), Some("Faded line"));
        }
        assert_eq!(text(explanation), words, "{samples}");
    }
    assert!(rows.next().is_none());
    let omissions: Vec<_> = section("ul")
        .children()
        .filter(Node::is_element)
        .map(|n| {
            assert!(n.has_tag_name("li"));
            text(n)
        })
        .collect();
    assert_eq!(
        omissions,
        [
            concat!(
                "An arrow for a number, bool or char read only in a calculation or comparison: ",
                "next(x) has an arrow from x, next(x + 1) has none."
            ),
            concat!(
                "An arrow when a value leaves on one row and arrives on a later one. You see two dots; ",
                "point at each to read where the value goes. The same happens on one row in ",
                "let b = &a; a = *b;: first the copy, then the borrow ends, then the write."
            ),
            "Numbers, bool, char and () that go straight from one call into another.",
            "A call that neither takes nor gives back anything the drawing shows, such as hello().",
        ]
    );
}

#[test]
fn the_same_double_line_can_allow_or_forbid_a_write_through_r() {
    let page = draw("19/same_place");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    // Before and after the last use of q, r is an immutable binding
    // of type &mut i32. The permission for *r changes here.
    for (row, words) in [
        (
            "13",
            "You can read through r, but you can’t write through it or move it here.",
        ),
        ("14", "You can read or write through r."),
    ] {
        let line = super::marks(&doc, "line")
            .find(|&n| super::at(n, row, "r"))
            .unwrap();
        assert_eq!(kind(line), "partial_privilege");
        assert!(line
            .attribute("data-tooltip-text")
            .unwrap()
            .ends_with(words));
    }
}

#[test]
fn a_call_can_reserve_a_borrow_or_end_two_with_one_arrow_back() {
    let page = draw("19/activation");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let arrows: Vec<_> = super::marks(&doc, "arrow")
        .filter(|n| ["33", "34", "35", "36"].contains(&n.attribute("data-rv-line").unwrap()))
        .map(|n| (kind(n), n.attribute("data-tooltip-text").unwrap()))
        .collect();
    assert_eq!(
        arrows.iter().map(|a| a.0).collect::<Vec<_>>(),
        [
            "borrow_mut",
            "borrow",
            "copy",
            "end_borrow",
            "end_borrow_mut"
        ]
    );
    assert!(arrows[0].1.contains("reserves a mutable borrow of v"));
    assert!(arrows[1].1.contains("borrows v immutably"));

    let page = draw("16/change");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for row in ["26", "30"] {
        let ends: Vec<_> = super::marks(&doc, "arrow")
            .filter(|n| n.attribute("data-rv-line") == Some(row))
            .map(|n| {
                (
                    kind(n),
                    n.attribute("data-rv-label").unwrap(),
                    n.attribute("data-rv-to-label").unwrap(),
                )
            })
            .collect();
        assert_eq!(
            ends,
            [
                ("borrow_mut", "x", "two"),
                ("borrow_mut", "y", "two"),
                ("end_borrow_mut", "two", "x")
            ]
        );
        let y = super::marks(&doc, "dot")
            .find(|&n| super::at(n, row, "y"))
            .unwrap();
        assert!(super::details(y)["items"][0]["fact"]["Direct"].is_array());
    }
}

#[test]
fn a_read_in_a_calculation_can_have_a_dot_without_an_input_arrow() {
    for (example, row, label, sample) in [
        ("17/obstacles", "6", "x", "dot"),
        ("18/compare", "33", "score", "star"),
    ] {
        let page = draw(example);
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        assert!(super::marks(&doc, "dot").any(|n| super::at(n, row, label) && kind(n) == sample));
        // compare also takes a borrow on this row.
        assert!(!super::marks(&doc, "arrow").any(|n| super::at(n, row, label) && kind(n) == "copy"));
    }
}

#[test]
fn a_borrow_and_its_end_can_both_point_left() {
    let page = draw("15/key");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (event, from, to) in [("borrow", "price", "view"), ("end_borrow", "last", "price")] {
        let arrow = super::marks(&doc, "arrow")
            .find(|n| {
                n.attribute("data-rv-event") == Some(event)
                    && n.attribute("data-rv-label") == Some(from)
            })
            .unwrap();
        assert_eq!(arrow.attribute("data-rv-to-label"), Some(to));
        let shaft = shaft(arrow);
        let xy = numbers(shaft.attribute("points").unwrap());
        assert!(xy[0] > xy[xy.len() - 2]);
    }
}

#[test]
fn the_triangle_counts_only_visits_to_its_own_dot() {
    // Never initialized on one leg, moved on one leg, and replaced
    // after a possible move. The hollow triangle covers all three.
    for (example, row, dropped) in [
        ("21/refill", "10", "1"),
        ("21/perhaps", "9", "2"),
        ("21/refill", "26", "2"),
    ] {
        let page = draw(example);
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let mark = super::marks(&doc, "dot")
            .find(|&n| super::at(n, row, "s"))
            .unwrap();
        assert_eq!(kind(mark), "possible");
        assert_eq!(forks::ways(mark), 3);
        assert_eq!(mark.attribute("data-rv-drop-ways"), Some(dropped));
    }
    // On an if let, only one of two endings is visited each time.
    // Both triangles are filled. Compare the common end on a match.
    for (example, row, visits) in [
        ("32/two_endings", "8", vec![1, 2]),
        ("32/one_ending", "11", vec![3]),
    ] {
        let page = draw(example);
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let dots = super::marks(&doc, "dot")
            .filter(|&n| super::at(n, row, "get result"))
            .map(|n| {
                assert_eq!(kind(n), "drop");
                assert_eq!(
                    n.attribute("data-rv-ways"),
                    n.attribute("data-rv-drop-ways")
                );
                forks::ways(n)
            })
            .collect::<Vec<_>>();
        assert_eq!(dots, visits);
    }
}

#[test]
fn the_result_can_wait_in_an_ordinary_column() {
    let page = draw("29/first_receipt");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let header = super::marks(&doc, "header")
        .find(|&n| super::at(n, "11", "s"))
        .unwrap();
    assert_eq!(kind(header), "header");
    let slot = header.attribute("data-rv-var").unwrap();
    let rails = super::marks(&doc, "rail")
        .filter(|n| n.attribute("data-rv-var") == Some(slot))
        .map(|n| (kind(n), forks::ways(n)))
        .collect::<Vec<_>>();
    // The right leg passes the first block before its own body.
    // These dashes are pale even at the closing brace. Only the
    // right leg carries a question above the next line.
    let faded = super::marks(&doc, "rail")
        .find(|n| n.attribute("data-rv-var") == Some(slot) && kind(*n) == "faded")
        .unwrap();
    assert_eq!(
        faded
            .descendants()
            .filter(|n| n.attribute("stroke-dasharray") == Some("4 3"))
            .count(),
        2
    );
    assert!(super::marks(&doc, "line").any(|n| {
        n.attribute("data-rv-var") == Some(slot)
            && n.attribute("data-rv-line-end") == Some("17")
            && kind(n) == "full_privilege_uninit"
            && forks::ways(n) == 2
    }));
    assert_eq!(rails, [("faded", 2), ("result", 1), ("result", 2)]);
    assert!(super::marks(&doc, "connector").any(|n| {
        n.attribute("data-rv-var") == Some(slot) && kind(n) == "result" && forks::ways(n) == 3
    }));
}

#[test]
fn a_call_can_lose_its_base_before_it_releases_the_original_variable() {
    let page = draw("19/braces");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let arrows = super::marks(&doc, "arrow")
        .filter(|a| matches!(a.attribute("data-rv-line"), Some("29" | "30" | "31" | "32")))
        .map(|a| {
            (
                kind(a),
                a.attribute("data-rv-label").unwrap(),
                a.attribute("data-rv-to-label").unwrap(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        arrows,
        [("borrow_mut", "r", "add"), ("end_borrow_mut", "add", "x")]
    );
    let close = super::marks(&doc, "dot")
        .find(|&n| super::at(n, "30", "r"))
        .unwrap();
    assert_eq!(
        close.attribute("data-tooltip-text"),
        Some("r goes out of scope. x stays borrowed. add still needs the reference.")
    );
    assert_eq!(
        super::details(close)["items"][1]["pieces"],
        serde_json::json!([2, 3, 4])
    );
}

#[test]
fn the_three_copies_in_a_swap_carry_values_between_the_right_dots() {
    use super::{at, center, details, marks};
    let page = draw("19/swap");
    assert!(page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["drawn"] == true));
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, from, to, left, right) in [
        ("4", "a", "t", "star", "dot"),
        ("5", "b", "a", "star", "star"),
        ("6", "t", "b", "dot", "star"),
        ("13", "b", "a", "star", "star"),
        ("19", "b", "a", "star", "star"),
        ("35", "b", "a", "star", "star"),
    ] {
        let mut copies = marks(&doc, "arrow")
            .filter(|n| n.attribute("data-rv-line") == Some(row) && kind(*n) == "copy");
        let arrow = copies.next().unwrap();
        assert!(copies.next().is_none());
        assert!(at(arrow, row, from));
        assert_eq!(arrow.attribute("data-rv-to-label"), Some(to));
        let endpoint = |s, sample| {
            let n = marks(&doc, "dot")
                .find(|&d| at(d, row, s) && kind(d) == sample)
                .unwrap();
            assert_eq!(details(n), details(arrow));
            center(n)
        };
        assert_eq!(endpoint(from, left), endpoint(to, right));
        let info = details(arrow);
        match row {
            "5" | "19" => {
                assert_eq!(
                    info["items"][0]["text"],
                    "What b points to is copied into what a points to."
                );
            }
            "13" => {
                assert_eq!(
                    info["items"][0]["text"],
                    "y is copied through b into x through a."
                );
                assert_eq!(
                    info["pieces"],
                    serde_json::json!([[[13, 10, 11]], [[13, 5, 6]], [[9, 25, 26]], [[9, 13, 14]]])
                );
            }
            "35" => assert_eq!(
                info["items"][0]["text"],
                "x₁ is copied through b into what a points to."
            ),
            _ => {}
        }
    }
    for row in ["24", "29"] {
        assert!(!marks(&doc, "arrow")
            .any(|a| a.attribute("data-rv-line") == Some(row) && kind(a) == "copy"));
        let mut stars = marks(&doc, "dot")
            .filter(|d| d.attribute("data-rv-line") == Some(row) && kind(*d) == "star")
            .map(center)
            .collect::<Vec<_>>();
        stars.sort();
        assert_eq!(stars.len(), 2);
        assert!(stars[0] < stars[1]);
        if row == "29" {
            let end = marks(&doc, "dot")
                .find(|&n| at(n, row, "a") && details(n)["items"][0]["fact"]["Release"].is_number())
                .unwrap();
            assert!(stars[0] < center(end) && center(end) < stars[1]);
        }
    }
}

#[test]
fn a_double_line_with_no_borrow_can_still_forbid_a_move() {
    let p = draw("17/obstacles");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let checked = super::super::checked("17/obstacles");
    let h = &checked[0]["values"]["Ok"];
    for (above, can_move) in [(5, false), (6, true)] {
        let row = (above - 1).to_string();
        let mark = super::marks(&doc, "line")
            .find(|&n| super::at(n, &row, "r"))
            .unwrap();
        assert_eq!(kind(mark), "partial_privilege");
        let fact = &super::details(mark)["items"][0]["fact"]["Gap"];
        let g = &h["gaps"][fact[0].as_u64().unwrap() as usize];
        assert_eq!(g["first"], above);
        assert_eq!(fact[1], 1);
        let r = &super::super::gap(h, above)[1];
        assert!(r.get("demands").is_none());
        assert_eq!(r["through"]["write"], true);
        assert_eq!(r["take"], can_move);
        super::super::check_edit(
            include_str!("../17/obstacles.rs"),
            h,
            above,
            1,
            "take",
            "    let other = r;",
            if can_move { &[] } else { &[("E0382", 6, 5)] },
        );
    }
}

#[test]
fn full_ink_inside_a_call_cannot_repeat_either_neighbouring_answer() {
    use super::{ends, last_tracks, marks};
    let page = draw("15/joins");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    let lasts = last_tracks(&code);
    let above = |row: usize| {
        let y = lasts[row - 1];
        let mut on_name = marks(&doc, "line")
            .chain(marks(&doc, "connector"))
            .filter(|&n| {
                let (top, bottom) = ends(n);
                n.attribute("data-rv-label") == Some("name") && top <= y && y < bottom
            });
        let stroke = on_name.next().unwrap();
        assert!(on_name.next().is_none());
        (kind(stroke), stroke.attribute("data-tooltip-text"))
    };
    // keep has taken name, but the assignment hasn't put it back.
    // a_join_keeps_its_ink_exactly_where_rustc_agrees tries the edits.
    let full = ("full_privilege", Some("name owns a String."));
    assert_eq!(above(139), full);
    assert_eq!(
        above(141),
        (
            "full_privilege_uninit",
            Some("name moved into keep on L140. It has no value here.")
        )
    );
    assert_eq!(above(143), full);
}
