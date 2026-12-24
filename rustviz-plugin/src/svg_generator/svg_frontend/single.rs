//! Position the explicit marks of each body on the shared page.
use crate::checker::{PlaceId,Point};
use crate::drawing::{self,graph_lines::lines::Falls};
use crate::body_columns::FunctionStart;
use crate::row_space::{ModelRow,SvgRow};
use std::collections::{BTreeMap,BTreeSet};
use super::*;
use super::super::rv_attrs::Identity;

#[path = "single/render.rs"]
mod render;
#[path = "closure_inline.rs"]
pub(crate) mod closure_inline;

pub(crate) struct SingleBody {
    pub function:FunctionStart,
    pub fn_line:usize,
    pub closing_line:usize,
    pub graph:drawing::Picture,
    pub closure_frame:Option<closure_inline::ClosureFrame>,
    pub calls:BTreeMap<Point,ResourceTy>,
    pub rows:Vec<usize>,
}

#[derive(Default)]
struct ModelArrows {
    /// Each with its row; where its ends stand (by its id and the column); and
    /// their height, where that isn't the row's.
    events: Vec<(usize, crate::svg_generator::data::GivenArrow)>,
    ends: BTreeMap<(usize, u64), i64>,
    end_ys: BTreeMap<(usize, u64), i64>,
    /// What each stands for.
    identities: BTreeMap<usize, Identity>,
}

/// Compiler places already assigned by column registration. Holder consumers
/// receive these places; display labels never become loan identities.
pub(super) fn registered_places(vd: &VisualizationData, rap: &ResourceAccessPoint) -> Vec<PlaceId> {
    vd.column_places.get(rap.hash()).cloned().unwrap_or_default()
}

/// The dot events after which a column holds nothing more to state (the
/// invariant checker's `END`, `PASS_END` and temporary drops).
struct SingleDot {
    hash:u64, x:i64, y:i64, owner_key:i64, is_member:bool,
    var:String, row:usize, events:Vec<&'static str>,
    drop:Falls, dead:bool, identity:Identity,
}

pub(super) fn column_extents(bodies: &[SingleBody]) -> BTreeMap<u64, (i64, i64)> {
    bodies.iter().flat_map(|b| &b.graph.columns).map(|c| (c.drawn.hash, (0, c.drawn.lanes.max(1) as i64 - 1))).collect()
}

/// Preserve display labels in ordinary figures. Where two registered
/// columns anywhere in a figure have the same label, serialize their compiler places
/// separately; a scope marker is presentation metadata, not an identity.
pub(super) fn column_identities(vd: &VisualizationData, bodies: &[SingleBody]) -> BTreeMap<u64, String> {
        let mut labels: BTreeMap<String, Vec<(u64, rustc_hir::def_id::DefId, String)>> = BTreeMap::new();
        for (&hash, timeline) in &vd.timelines {
            let Some(start) = vd.fn_source_lines.get(&hash) else { continue };
            let Some(_body) = bodies.iter().find(|body| body.function.body == start.body) else { continue };
            let rap = &timeline.resource_access_point;
            if rap.is_fn() { continue; }
            let static_def = match rap { ResourceAccessPoint::Owner(owner) => owner.static_def, _ => None };
            let key = if let Some(def) = static_def {
                format!("static{}:{}", def.krate.as_u32(), def.index.as_u32())
            } else {
                let ids=registered_places(vd,rap);
                if ids.is_empty() { continue; }
                serde_json::to_string(&ids).unwrap()
            };
            labels.entry(crate::expr_visitor_utils::display_text(rap.name())).or_default().push((hash, start.body, key));
        }
        let mut ids: BTreeMap<u64, String> = labels.into_iter().filter(|(_, columns)| columns.len() > 1).flat_map(|(name, mut columns)| {
            columns.sort_by_key(|(hash, body, places)| (body.krate.as_u32(), body.index.as_u32(), places.clone(), *hash));
            // Compact presentation IDs keep the compiler identity in the
            // registration, without embedding JSON delimiters in SVG IDs.
            columns.into_iter().enumerate().map(move |(index, (hash, body, _))|
                (hash, format!("{name}@b{}_p{index}", body.index.as_u32())))
        }).collect();
        // Preserve the readable field hierarchy in serialization. The
        // parent is selected by compiler-place containment, never by the
        // field's spelling; the suffix below is presentation only.
        let mut registered: Vec<_> = vd.timelines.iter().filter_map(|(&hash, timeline)| {
            let body = vd.fn_source_lines.get(&hash)?.body;
            let places = registered_places(vd, &timeline.resource_access_point);
            let depth = places.iter().map(|p| p.projection.len()).min()?;
            Some((depth, hash, body, places, crate::expr_visitor_utils::display_text(timeline.resource_access_point.name())))
        }).collect();
        registered.sort_by_key(|(depth, hash, ..)| (*depth, *hash));
        for (depth, hash, body, places, name) in &registered {
            let parent = registered.iter().filter(|(d, _, b, parents, _)| d < depth && b == body
                && places.iter().all(|p| parents.iter().any(|parent| parent.contains(p))))
                .max_by_key(|(d, ..)| d);
            let Some((_, parent_hash, _, _, parent_name)) = parent else { continue };
            let Some(parent_id) = ids.get(parent_hash) else { continue };
            if let Some(suffix) = name.strip_prefix(parent_name).filter(|suffix| suffix.starts_with('.')) {
                ids.insert(*hash, format!("{parent_id}{suffix}"));
            }
        }
        ids
}

/// lfF: the columns the single renderer draws nothing for because the
/// model has no place for them (a `static` the facts don't name, D40.3/D34:
/// `let g = GREETING;` states the static on g's own mark). They get no
/// layout slot and no header: a label over an empty column reads as a
/// variable that exists and does nothing.
pub(super) fn placeless_columns(vd: &VisualizationData, bodies: &[SingleBody]) -> BTreeSet<u64> {
        let drawn: BTreeSet<u64> = bodies.iter().flat_map(|b| &b.graph.columns).filter(|c| !c.drawn.pieces.is_empty() || !c.drawn.dots.is_empty()).map(|c| c.drawn.hash).collect();
        vd.timelines.iter().filter(|(h, t)| !t.resource_access_point.is_fn() && !drawn.contains(h)).map(|(h, _)| *h).collect()
}

/// The model's drawn arrows and dot positions from a side-effect-free pre-pass,
/// used by `timeline_panel::plan_arrow_stack_rows` to compute exact blank-row
/// insertions without running `untangle` or Handlebars rendering.
pub(super) struct PlannedArrows {
    pub(super) events: Vec<(usize, crate::svg_generator::data::GivenArrow)>,
    pub(super) ends: BTreeMap<(usize, u64), i64>,
    pub(super) end_ys: BTreeMap<(usize, u64), i64>,
    pub(super) dots: Vec<(u64, i64, i64, usize)>,
    /// Where a triangle says that a value is dropped.
    pub(super) drops: BTreeSet<(i64, i64)>,
    /// The columns' own lines.
    pub(super) strokes: Vec<((f64, f64), (f64, f64))>,
}

/// Plans the model's drawn arrows and dot positions on the current provisional
/// `vd.rows`, with no SVG output.
pub(super) fn plan_arrows(
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    rctx: &mut RenderCtx,
) -> Option<PlannedArrows> {
    if vd.rows.is_none() {
        return None;
    }
    let mut dummy_output = BTreeMap::new();
    let dummy_registry = Handlebars::new();
    let mut planned = None;
    let bodies = std::rc::Rc::clone(&rctx.bodies);
    render_with(&bodies, &mut dummy_output, vd, layout, &dummy_registry, 0, Some(&mut planned), rctx);
    planned
}

/// Renders every column from its model. Returns `(lowest painted y, updated width)`.
pub(super) fn render(
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    width: i32,
    rctx: &mut RenderCtx,
) -> (i64, i32) {
    let bodies = std::rc::Rc::clone(&rctx.bodies);
    render_with(&bodies, output, vd, layout, registry, width, None, rctx)
}

#[allow(clippy::too_many_arguments)]
fn render_with(
    bodies: &[SingleBody],
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    width: i32,
    plan_out: Option<&mut Option<PlannedArrows>>,
    rctx: &mut RenderCtx,
) -> (i64, i32) {
    render::render_with(bodies, output, vd, layout, registry, width, plan_out, rctx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_body(index:u32,_name:&str)->rustc_hir::def_id::DefId {
        use rustc_hir::def_id::{DefId, DefIndex, LOCAL_CRATE};
        DefId { index:DefIndex::from_u32(index),krate:LOCAL_CRATE }
    }
    #[test]
    fn body_identity_does_not_depend_on_its_diagnostic_label() {
        assert_eq!(test_body(1, "first"), test_body(1, "renamed"));
        assert_ne!(test_body(1, "value"), test_body(2, "value"));
    }

    #[test]
    fn mark_effects_retain_body_identity() {
        // identity_figure_columns.rs has independent moves of _1 in two
        // bodies. Attribute tokens are body-relative; they cannot be used
        // as the identity of an effect before serialization.
        let effect=|index:u32,name:&str| {
            let body=test_body(index,name);
            use rustviz_words::{Fact,Event,Passage,Method,Located,To};
            let site=drawing::Evidence { fact:drawing::Key::Access(crate::checker::Input {at:0,index:0}),
                at:0,way:None,arms:vec![],row:1,jump:None };
            let reason=drawing::Reason {site,data:Fact::Event {when:None,may:false,what:Event::Transfer(
                Passage::Give {from:Located::new(drawing::Tip::Column(1,0),"v".into()),
                    to:Located::new(drawing::Tip::Call(0),To::Into("drop".into())),method:Method::Move})}};
            Identity::of(body.index.as_u32(),&drawing::Mark { causes:vec![reason],..Default::default() })
        };
        let (a,b)=(effect(1,"first"),effect(2,"second"));
        let both=Identity::merge([a,b.clone(),b]);
        assert_eq!(both.parts.iter().map(|(id,m)|(*id,m.causes.len())).collect::<Vec<_>>(),[(1,1),(2,1)]);
    }
}

/// The picture before layout, for a comparison against the actual SVG
/// elements. No captions or layout coordinates are used in this inventory.
pub(crate) fn inventory(bodies:&[SingleBody]) -> serde_json::Value {
    use serde_json::json;
    use drawing::End;
    let keys=|m:&drawing::Mark| m.causes.iter().map(|r|r.fact).collect::<Vec<_>>();
    let list=bodies.iter().map(|b| {
        let end=|tip| match tip {
            End::Caller=>json!("Caller"),
            End::Expression{..}=>json!("Returned"),
            End::Call(n)=>json!({"Function":b.calls[&n].name()}),
            End::Dot(c,_)=>json!({"Column":b.graph.columns[c].drawn.hash}),
        };
        let columns=b.graph.columns.iter().map(|c| {
            let dots=c.dots.iter().map(&keys).collect::<Vec<_>>();
            let lines=c.lines.iter().flatten().map(|l| l.site.fact).collect::<Vec<_>>();
            (c.drawn.hash,dots,lines)
        }).collect::<Vec<_>>();
        let transfers=b.graph.arrows.iter().map(|a|
            (end(a.from),end(a.to),a.what,keys(&a.mark))
        ).collect::<Vec<_>>();
        (b.function.body.index.as_u32(),columns,transfers)
    }).collect::<Vec<_>>();
    json!(list)
}

/// Sections of the outside reference strand and all the points
/// supporting the target printed in each section.
pub(crate) fn strands(bodies:&[SingleBody]) -> serde_json::Value {
    let sections=bodies.iter().flat_map(|b|b.graph.columns.iter().flat_map(move |c|
        c.strand.iter().map(move |part|(
            b.function.body.index.as_u32(),c.drawn.hash,part.line.site.fact,&part.points
        )))).collect::<Vec<_>>();
    serde_json::to_value(sections).unwrap()
}
