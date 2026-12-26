use super::themes::BASE_COLOURS;
use crate::{
    code::{display_text, CodeLines},
    data::VisualizationData,
};
use std::collections::{BTreeMap, BTreeSet};

// The caption's y (35) is the baseline of the timeline panel's column-header
// row for a fn starting on line 1: FIRST_ROW_Y - 5 - LINE_SPACE (see
// `get_y_axis_pos`); the test below keeps them equal.
pub static CODE_PANEL_TEMPLATE : &'static str = 
"<svg width=\"{{tl_width}}px\" height=\"{{height}}px\" xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"{{#if colours}} data-rv-colours=\"{{colours}}\"{{/if}}>

    <desc>{{ visualization_name }}</desc>

    <defs>
        <style type=\"text/css\">
        <![CDATA[
        {{ css }}
        ]]>
        </style>
    </defs>

    <g>
        <text id=\"caption\" x=\"30\" y=\"35\">Hover over the visualization for more information.</text>
    </g>

    {{ code }}

</svg>";

pub static TIMELINE_PANEL_TEMPLATE: &'static str = 
"<svg width=\"{{tl_width}}px\" height=\"{{height}}px\" 
        xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" 
        id=\"{{tl_id}}\"{{#if colours}} data-rv-colours=\"{{colours}}\"{{/if}}>

    <desc>{{ visualization_name }}</desc>

    <defs>
        <style type=\"text/css\">
        <![CDATA[
        {{ css }}
        
        text {
            user-select: none;
            -webkit-user-select: none;
            -moz-user-select: none;
            -ms-user-select: none;
        }
        ]]>
        </style>
        <!-- used when pass to function by ref -->
        <g id=\"functionDot\">
             <circle cx=\"0\" cy=\"0\" r=\"5\" fill=\"transparent\"/>
             <text class=\"functionIcon\" dx=\"-3.5\" dy=\"0\">f</text>
        </g>
        <marker id=\"arrowHead\" viewBox=\"0 0 10 10\"
            refX=\"0\" refY=\"4\"
            markerUnits=\"strokeWidth\"
            markerWidth=\"3px\" markerHeight=\"3px\"
            orient=\"auto\" class=\"arrow-head\">
            <path d=\"M 0 0 L 8.5 4 L 0 8 z\" fill=\"inherit\"/>
        </marker>
        <!-- glow highlight filter -->
        <filter id=\"glow\" x=\"-5000%\" y=\"-5000%\" width=\"10000%\" height=\"10000%\" filterUnits=\"userSpaceOnUse\">
            <feComposite in=\"flood\" result=\"mask\" in2=\"SourceGraphic\" operator=\"in\"></feComposite>
            <feGaussianBlur stdDeviation=\"2\" result=\"coloredBlur\"/>
            <feMerge>
                <feMergeNode in=\"coloredBlur\"></feMergeNode>
                <feMergeNode in=\"coloredBlur\"></feMergeNode>
                <feMergeNode in=\"coloredBlur\"></feMergeNode>
                <feMergeNode in=\"SourceGraphic\"></feMergeNode>
            </feMerge>
            <!-- increase brightness -->
            <feComponentTransfer>
                <feFuncR type=\"linear\" slope=\"2\"/>
                <feFuncG type=\"linear\" slope=\"2\"/>
                <feFuncB type=\"linear\" slope=\"2\"/>
            </feComponentTransfer>
        </filter>
    </defs>

    {{ diagram }}

</svg>";


pub static CSS_TEMPLATE: &'static str = 
"/* general setup */
    svg {
        background-color: var(--rv-bg);
    }
    
    text {
        vertical-align: baseline;
        text-anchor: start;
    }
    
    #heading {
        font-size: 24px;
        font-weight: bold;
    }
    
    #caption {
        fill: var(--rv-caption);
        font-size: 0.875em;
        font-family: \"Open Sans\", sans-serif;
        font-style: italic;
    }
    
    /* code related styling */
    text.code {
        fill: var(--rv-code);
        white-space: pre;
        font-family: \"Source Code Pro\", Consolas, \"Ubuntu Mono\", Menlo, \"DejaVu Sans Mono\", monospace, monospace !important;
        font-size: 0.875em;
    }

    text.code .kw {
        font-weight: bold;
    }

    text.code .comment {
        fill: var(--rv-comment);
        font-style: italic;
    }

    text.code .string {
        fill: var(--rv-string);
    }

    text.code .line-number {
        fill: var(--rv-line-number);
    }

    /* the line under the code a hovered element refers to (helpers.js) */
    .emph {
        stroke: var(--rv-underline);
    }

    text.label {
        font-family: \"Source Code Pro\", Consolas, \"Ubuntu Mono\", Menlo, \"DejaVu Sans Mono\", monospace, monospace !important;
        font-size: 0.875em;
    }
    
    /* timeline/event interaction styling */
    .solid {
        stroke-width: 5px;
    }
    
    .hollow {
        stroke-width: 1.5;
    }
    
    /* a part of the value is left */
    .part {
        stroke-width: 1.8px;
    }

    .dotted {
        stroke-width: 5px;
        stroke-dasharray: \"2 1\";
    }
    
    .extend {
        stroke-width: 1px;
        stroke-dasharray: \"2 1\";
    }

    /* a column while it is mutably lent out (#722): it can't be used
       until the borrow ends. A thin row of round dots, unlike the
       4px dashes of a branch arm that isn't running. */
    .lent {
        stroke-width: 2.5px;
        stroke-dasharray: 0 6;
        stroke-linecap: round;
    }
    
    .functionIcon {
        paint-order: stroke;
        stroke-width: 3px;
        fill: var(--rv-bg);
        font-size: 20px;
        font-family: times;
        font-weight: lighter;
        dominant-baseline: central;
        text-anchor: start;
        font-style: italic;
    }
    
    .functionLogo {
        font-size: 20px;
        font-style: italic;
        paint-order: stroke;
        stroke-width: 3px;
        fill: var(--rv-bg) !important;
    }
    
    /* move, copy and call arrows */
    .arrow-shaft {
        stroke: var(--rv-arrow);
    }

    .arrow-head {
        fill: var(--rv-arrow);
    }

    /* flex related styling */
    .flex-container {
        display: flex;
        flex-direction: row;
        justify-content: flex-start;
        flex-wrap: nowrap;
        flex-shrink: 0;
    }
    
    object.tl_panel {
        flex-grow: 1;
    }
    
    object.code_panel {
        flex-grow: 0;
    }
    
    .tooltip-trigger {
        cursor: default;
    }
    
    .tooltip-trigger:hover{
        filter: url(#glow);
    }

    .tooltip-trigger:hover > .closure-frame {
        stroke: var(--rv-code);
        stroke-width: 1.5;
        stroke-opacity: 1;
        stroke-dasharray: none;
    }

    /* When the cursor is anywhere inside a branch column,
       glow every element grouped under .branch-group: one dashed or
       solid stretch of the arm, not the whole arm (#626).
       Single-element hover otherwise only highlighted one of
       the two parallel sides at a time, with no feedback on
       the transparent gap between them. */
    .branch-group:hover .tooltip-trigger {
        filter: url(#glow);
    }

    /* Hash zero is an unhighlighted function name. */
    [data-hash=\"0\"] { fill: var(--rv-code); }
";

// Keep every original column colour until a spelling needs it twice.
fn usual(hash: u64) -> u64 {
    (hash - 1) % BASE_COLOURS + 1
}

/// Spelling and colour together identify a column. Only store deviations
/// from the usual cycle. The two SVGs get the same choices. The hash stays
/// the link between the panels, independent of this choice.
pub(super) struct Colours(BTreeMap<u64, u64>);

impl Colours {
    pub fn new(code: &CodeLines, data: &VisualizationData) -> Self {
        let mut names = BTreeMap::<u64, BTreeSet<String>>::new();
        for (&hash, t) in &data.timelines {
            names
                .entry(hash)
                .or_default()
                .insert(display_text(t.resource_access_point.name()));
        }
        for line in code.0.values() {
            for word in &line.words {
                if word.function || word.from == word.to {
                    continue;
                }
                if let Some(group) = names.get_mut(&word.hash) {
                    group.insert(display_text(&line.text[word.from..word.to]));
                }
            }
        }
        Self::choose(names)
    }

    fn choose(names: BTreeMap<u64, BTreeSet<String>>) -> Self {
        let mut assigned = BTreeMap::new();
        let mut used = BTreeMap::<String, BTreeSet<u64>>::new();
        let mut recent = BTreeMap::new();
        for (hash, words) in names {
            let free = |c: &u64| {
                words
                    .iter()
                    .all(|word| !used.get(word).is_some_and(|colours| colours.contains(c)))
            };
            // Prefer the original. If it is taken, avoid giving adjacent
            // columns the same colour. Extend the palette for a name with
            // more distinct bindings than there are base colours.
            let colour = if free(&usual(hash)) {
                usual(hash)
            } else {
                (1..=BASE_COLOURS)
                    .filter(free)
                    .min_by_key(|&c| (c == usual(hash + 1), recent.get(&c).copied(), c))
                    .unwrap_or_else(|| (BASE_COLOURS + 1..).find(free).unwrap())
            };
            for word in words {
                used.entry(word).or_default().insert(colour);
            }
            recent.insert(colour, hash);
            if colour != usual(hash) {
                assigned.insert(hash, colour);
            }
        }
        Self(assigned)
    }

    pub fn count(&self) -> u64 {
        self.0.values().copied().max().unwrap_or(BASE_COLOURS).max(BASE_COLOURS)
    }

    // Inline figures share a stylesheet. Qualify each non-default rule
    // with the corresponding assignment on this figure's two roots.
    pub fn attribute(&self) -> String {
        self.0
            .iter()
            .map(|(h, c)| format!("{h}:{c}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn css(&self, max_hash: u64) -> String {
        use std::fmt::Write;
        let mut css = String::new();
        for h in 1..=max_hash.max(BASE_COLOURS) {
            let c = self.0.get(&h).copied().unwrap_or_else(|| usual(h));
            let scope = if c == usual(h) {
                String::new()
            } else {
                format!("[data-rv-colours~=\"{h}:{c}\"] ")
            };
            writeln!(css, "    {scope}[data-hash=\"{h}\"] {{ fill: var(--rv-c{c}); stroke: var(--rv-c{c}); }}").unwrap();
        }
        css
    }
}

/// Give a second view of the same item its own hit target and the
/// same paint. Each figure uses the same palette in the enclosing HTML.
pub fn matching_hash(next: u64, first: u64) -> u64 {
    next + (first % BASE_COLOURS + BASE_COLOURS - next % BASE_COLOURS) % BASE_COLOURS
}

/// Largest hash an SVG fragment refers to, as `data-hash="N"` or as a
/// function name's `hash="N"` (which the hover script copies into
/// `data-hash` to colour the name).
pub fn max_hash_in(svg: &str) -> u64 {
    svg.split("hash=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next()?.parse::<u64>().ok())
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{FIRST_ROW_Y, LINE_SPACE};

    /// The dots of a lent line have the column's full colour, as its other lines.
    #[test]
    fn a_lent_line_is_not_faded() {
        let lent = CSS_TEMPLATE.split_once(".lent {").unwrap().1.split_once('}').unwrap().0;
        assert!(lent.contains("stroke-dasharray: 0 6;") && !lent.contains("opacity"), "{lent}");
    }

    #[test]
    fn caption_is_on_the_column_header_row() {
        let header_y = FIRST_ROW_Y - 5 - LINE_SPACE;
        assert!(CODE_PANEL_TEMPLATE.contains(&format!("y=\"{}\">Hover over the visualization", header_y)));
    }

    #[test]
    fn an_equal_spelling_reserves_an_ink_even_on_later_cycles() {
        let names = (1..=2 * BASE_COLOURS + 1)
            .map(|h| (h, BTreeSet::from(["x".to_owned()])))
            .collect();
        let colours = Colours::choose(names);
        let inks: BTreeSet<_> = (1..=2 * BASE_COLOURS + 1)
            .map(|h| colours.0.get(&h).copied().unwrap_or_else(|| usual(h)))
            .collect();
        assert_eq!(inks.len() as u64, 2 * BASE_COLOURS + 1);
        assert!(colours.attribute().contains(&format!("{}:", BASE_COLOURS + 1)));
        assert!(colours.css(2 * BASE_COLOURS + 1).contains("[data-rv-colours~="));
    }

    #[test]
    fn a_field_can_be_named_differently_in_the_header_and_source() {
        let names = [
            (1, ["p.a", "a"]),
            (BASE_COLOURS + 1, ["q.a", "a"]),
            (2 * BASE_COLOURS + 1, ["r.b", "b"]),
        ]
        .map(|(h, group)| (h, BTreeSet::from(group.map(str::to_owned))));
        let c = Colours::choose(BTreeMap::from(names));
        assert_eq!(c.0.keys().copied().collect::<Vec<_>>(), vec![BASE_COLOURS + 1]);
    }
}
