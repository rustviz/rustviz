//! An early return can end storage for a let before the binding exists.
//! The staging column belongs to a different outcome. Give the exit its
//! own short dashed branch and keep the pending column uninterrupted.
use super::*;
use crate::facts::draw_model::exec::ExecOrder;
use roxmltree::Node;

pub(super) fn exit(
    d: &Dot<'_>,
    tcx: TyCtxt<'_>,
    body: &BodyFacts,
    nodes: &[Node<'_, '_>],
    proofs: &[verify::Proven],
    occupied: &BTreeSet<Point>,
) -> Option<(Point, Leg, String)> {
    let mut shared = proofs.iter().filter(|p| p.node() == d.node);
    let end = shared.next()?;
    let Fact::StorageEnd {
        parameter: false,
        initialized: Some(false),
        place,
    } = end.fact()
    else {
        return None;
    };
    let MarkWitness::Point(Cut::At(dead)) = end.domain().witness else {
        return None;
    };
    if shared.next().is_some() || end.domain().body.def_index() != d.body || end.capture().is_some()
    {
        return None;
    }
    let (test, to) = end.arm()?;
    let arm = body.entered(test, Some(to))?;
    if arm.branch.owner.def_id.local_def_index.as_u32() != d.body {
        return None;
    }
    let hash = d.hash?;
    let h = hash.parse::<u64>().ok()?;
    let base = d.x.parse::<i64>().ok()?;
    // Require a staged receipt before the exit and exactly one later
    // binding. All possible inputs must belong to the same local.
    let mut bind = None;
    let mut stages = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        if n.attribute("data-hash") != Some(hash) {
            continue;
        }
        let Some(events) = n.attribute("data-rv-event") else {
            continue;
        };
        let staged = events.split_whitespace().any(|e| e == "staged_init");
        if !staged && events != "acquire" {
            continue;
        }
        let MarkHandle::Dot {
            body,
            hash,
            leg,
            at,
            ..
        } = MarkHandle::parse(n.attribute("data-rv-mark")?)?
        else {
            return None;
        };
        if body != d.body
            || hash != h
            || !leg.0.is_empty()
            || at.is_empty()
            || n.attribute("cx")?.parse::<i64>().ok()? != base &&
                !(staged && stem(*n).is_some_and(|(h,x,..)|h==hash && x==base))
        {
            return None;
        }
        let y = n.attribute("cy")?.parse::<i64>().ok()?;
        if staged {
            stages.push((i, y, at));
        } else if bind.replace((y, at)).is_some() {
            return None;
        }
    }
    let (finish, binds) = bind?;
    if !stages.iter().any(|(_, y, _)| *y < d.y) || finish <= d.y {
        return None;
    }
    let bwf = crate::portable::get_body_with_borrowck_facts(tcx, body.def_id.expect_local());
    let mir = &bwf.body;
    let order = ExecOrder::build_from_body(mir);
    if !order.can_reach(to, dead) || !body.required_arms(mir).get(&dead.block)?.contains(&arm) {
        return None;
    }
    let separate =
        |at: &rustc_middle::mir::Location| !order.can_reach(*at, dead) && !order.can_reach(to, *at);
    if !binds.iter().all(separate) {
        return None;
    }
    for (node, y, inputs) in stages {
        if y >= finish
            || !inputs
                .iter()
                .all(|at| separate(at) && binds.iter().any(|&b| order.can_reach(*at, b)))
        {
            return None;
        }
        // A reborrow can add a companion operation to the dot. Check
        // every receipt and require at least one proven destination.
        let mut seen = false;
        for p in proofs.iter().filter(|p| p.node() == node) {
            let Some(dest) = p.fact().receipt() else {
                continue;
            };
            if p.domain().body != end.domain().body || dest.id != place.id {
                return None;
            }
            let MarkWitness::Point(Cut::At(at) | Cut::AfterNormal(at)) = p.domain().witness else {
                return None;
            };
            if !inputs.contains(&at) {
                return None;
            }
            seen = true;
        }
        if !seen {
            return None;
        }
    }
    // Match the actual pending owner stroke. Leave other kinds alone.
    let top = d.y - 10;
    let hollow = nodes.iter().find_map(|&n| {
        if n.attribute("data-hash") != Some(hash) {
            return None;
        }
        let (group, (x, a, b)) = strip(n)?;
        if x != base
            || a > top
            || b < d.y
            || group.attribute("data-rv-leg") != Some("")
            || group.attribute("data-rv-kind") != Some("line")
        {
            return None;
        }
        let matches = match group.attribute("data-rv-mark").and_then(MarkHandle::parse) {
            Some(MarkHandle::Stroke {
                body,
                hash,
                leg,
                inactive: None,
                ..
            }) => body == d.body && hash == h && leg.0.is_empty(),
            None => {
                group.attribute("data-rv-prep") == Some("true")
                    && group.attribute("data-rv-state") == Some("full_privilege_uninit")
            }
            _ => false,
        };
        (matches && !group.attribute("data-rv-state")?.ends_with("_gray"))
            .then(|| n.has_tag_name("polygon"))
    })?;
    let width = nodes
        .first()?
        .attribute("width")?
        .trim_end_matches("px")
        .parse::<i64>()
        .ok()?;
    // Reference brackets run down the right of their binding.
    let bracket = nodes.iter().any(|n| {
        n.attribute("data-hash") == Some(hash) && n.attribute("data-rv-kind") == Some("bracket")
    });
    let direction = if arm.index == 0 || bracket { -1 } else { 1 };
    let x = [base + 25 * direction, base - 25 * direction]
        .into_iter()
        .find(|x| {
            (!bracket || *x < base)
                && *x >= 7
                && *x + 7 <= width
                && occupied.iter().all(|&(u, v)| {
                    (u, v) == (base, d.y)
                        || v < top - 10
                        || v > d.y + 10
                        || u < base.min(*x) - 10
                        || u > base.max(*x) + 10
                })
        })?;
    let leg = Leg(vec![(BranchId(arm.branch.local_id.as_u32()), arm.index)]);
    Some(((x, d.y), leg, spur(h, base, x, d.y, hollow)))
}

// Meet the outside rail without crossing the inside of the hollow
// column. Finish at the rim of the existing end dot.
fn spur(hash: u64, base: i64, x: i64, y: i64, hollow: bool) -> String {
    let dx = (x - base) as f64;
    let len = dx.hypot(10.);
    let u = dx / len;
    let v = 10. / len;
    if !hollow {
        let a = y - 10;
        let b = x as f64 - 4.5 * u;
        let c = y as f64 - 4.5 * v;
        return format!(
            r#"<path class="solid" data-hash="{hash}" d="M {base} {a} L {b} {c}" style="pointer-events: none; fill: none; stroke-dasharray: 4 4;"/>"#
        );
    }
    let mut d = String::new();
    for side in [-1.75, 1.75] {
        let a = base as f64 + dx.signum() * 1.75;
        let b = y as f64 - 10. + (a - base as f64) * v / u - side / u;
        let c = x as f64 - 4.5 * u + side * v;
        let e = y as f64 - 4.5 * v - side * u;
        write!(d, "M {a} {b} L {c} {e} ").unwrap();
    }
    format!(
        r#"<path class="hollow" data-hash="{hash}" d="{d}" style="pointer-events: none; fill: none; stroke-dasharray: 4 4;"/>"#
    )
}

// A deferred binding keeps its ordinary waiting line. Attach only a
// receipt which the model's execution order placed on an incoming spur.
fn stem(n:Node<'_, '_>)->Option<(u64,i64,i64,i64,bool)> {
    let (stem,paint)=n.attribute("data-rv-v2-stem")?.split_once(':')?;
    let base=stem.parse::<i64>().ok()?;
    let x=n.attribute("cx")?.parse::<i64>().ok()?;
    let y=n.attribute("cy")?.parse::<i64>().ok()?;
    let MarkHandle::Dot{hash,at,..}=MarkHandle::parse(n.attribute("data-rv-mark")?)? else{return None};
    if at.is_empty() || x.abs_diff(base)!=18 || n.attribute("data-hash")?.parse::<u64>().ok()?!=hash ||
        !n.attribute("data-rv-event")?.split_whitespace().any(|s|s=="staged_init"){return None}
    let hollow=match paint {"hollow"=>true,"solid"=>false,_=>return None};
    Some((hash,base,x,y,hollow))
}

pub(super) fn inputs(nodes:&[Node<'_, '_>],new:&mut String){
    for (h,base,x,y,hollow) in nodes.iter().copied().filter_map(stem){
        // End both dashed sides against the near edge of the waiting
        // stem. Travel down into it, opposite to an outgoing exit.
        let dx=(base-x) as f64;
        let dy=13.;
        let u=dx/dx.hypot(dy);
        let v=dy/dx.hypot(dy);
        let offsets:&[f64]=if hollow {&[-1.75,1.75]}else{&[0.]};
        let class=if hollow{"hollow"}else{"solid"};
        for &s in offsets{
            let a=x as f64+4.5*u-s*v;
            let b=y as f64+4.5*v+s*u;
            let c=base as f64-if hollow{1.75*dx.signum()}else{0.};
            let e=y as f64+dy+(c-base as f64)*v/u+s/u;
            write!(new,r#"<line class="{class}" data-hash="{h}" x1="{a}" y1="{b}" x2="{c}" y2="{e}" style="pointer-events: none; stroke-dasharray: 4 4;"/>"#).unwrap();
        }
    }
}
