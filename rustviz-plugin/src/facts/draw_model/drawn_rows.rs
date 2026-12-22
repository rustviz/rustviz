//! The one map from a body's observations to the rows they are drawn on
//! (geo6 (a)), read off the order its code runs in (`exec::ExecOrder`).
use super::super::exec::ExecOrder;
use super::super::schema::SegmentPoint;
use super::Leg;
use rustc_middle::mir::BasicBlock;
use std::collections::BTreeMap;

/// One observation the row plan places: a sample on one of its routes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ObservationKey {
    pub sample: usize,
    /// The exit whose tail the observation is on (`ExitId`'s index), or
    /// `None` for the path that runs the sample otherwise.
    pub exit: Option<u16>,
}

/// One observation to place: where it is, the row its code is written on
/// (`preferred`), its route (a label), and how the row rule treats it.
pub(crate) struct RowInput {
    pub key: ObservationKey,
    pub point: SegmentPoint,
    pub preferred: usize,
    pub route: Leg,
    /// An exit tail's row (D47), whatever the floor.
    pub pinned: Option<usize>,
    pub capture: bool,
    pub exempt: bool,
}

/// geo6 (a): the one row authority. Every mark, arrow end, note home and
/// release end of an observation reads its row here.
#[derive(Default, Debug)]
pub(crate) struct DrawnRows {
    rows: BTreeMap<ObservationKey, usize>,
    /// The observations, per route, in execution order whose drawn rows
    /// went up and then down (A1's census, `RV3_ROW_ORDER`).
    pub inversions: Vec<(Leg, ObservationKey, usize, ObservationKey, usize)>,
}

impl DrawnRows {
    /// The row rule: visit observations in execution order; each is drawn
    /// no higher than what ran before it on its route and in the blocks
    /// before it, except an exit tail's (pinned to its exit's row) and a
    /// capture (on the closure's row). A location that shows nothing of
    /// its own (`floor_exempt`) raises no floor. `pin` gives an exit's row
    /// once its departure is placed (`ExitPoint::row`): it is asked in
    /// execution order.
    pub(crate) fn place(order: &ExecOrder, mut inputs: Vec<RowInput>, mut pin: impl FnMut(&RowInput, &BTreeMap<ObservationKey, usize>) -> Option<usize>) -> Self {
        inputs.sort_by_key(|i| (order.key(i.point), i.key));
        let mut floor_out: BTreeMap<BasicBlock, usize> = BTreeMap::new();
        // (An edge's observation, an arm's entry, raises the floor of the
        // path it starts only, not its source block's other ways out.)
        let mut edge_floor: BTreeMap<(BasicBlock, BasicBlock), usize> = BTreeMap::new();
        let mut last_row: BTreeMap<Leg, (ObservationKey, usize)> = BTreeMap::new();
        let mut rows: BTreeMap<ObservationKey, usize> = BTreeMap::new();
        let mut inversions = Vec::new();
        let mut by_block: BTreeMap<BasicBlock, Vec<RowInput>> = BTreeMap::new();
        for i in inputs {
            let at = match i.point { SegmentPoint::Before(l) | SegmentPoint::After(l) => l, SegmentPoint::Edge { from, .. } => from };
            by_block.entry(at.block).or_default().push(i);
        }
        let mut seen_route_rows: BTreeMap<Leg, (ObservationKey, usize)> = BTreeMap::new();
        for block in order.blocks() {
            let mut floor = order.preds(block).iter()
                .map(|p| floor_out.get(p).copied().unwrap_or(0).max(edge_floor.get(&(*p, block)).copied().unwrap_or(0))).max().unwrap_or(0);
            for i in by_block.remove(&block).unwrap_or_default() {
                let route_floor = last_row.get(&i.route).map_or(0, |(_, r)| *r);
                let row = match pin(&i, &rows).or(i.pinned) {
                    Some(row) => row,
                    None if i.capture => i.preferred,
                    None => i.preferred.max(floor).max(route_floor),
                };
                rows.insert(i.key, row);
                // (A location that shows nothing of its own may sit below
                // the code after it: it orders nothing.)
                if !i.exempt {
                    if let Some(&(k, r)) = seen_route_rows.get(&i.route) {
                        if row < r { inversions.push((i.route.clone(), k, r, i.key, row)); }
                    }
                    seen_route_rows.insert(i.route.clone(), (i.key, row));
                    match i.point {
                        SegmentPoint::Edge { from, to } if to.block != from.block => {
                            let e = edge_floor.entry((from.block, to.block)).or_insert(row);
                            *e = (*e).max(row);
                        }
                        _ => floor = floor.max(row),
                    }
                    let e = last_row.entry(i.route.clone()).or_insert((i.key, row));
                    if row >= e.1 { *e = (i.key, row); }
                }
            }
            floor_out.insert(block, floor);
        }
        DrawnRows { rows, inversions }
    }

    pub(crate) fn get(&self, key: ObservationKey) -> Option<usize> {
        self.rows.get(&key).copied()
    }
}
