//! A temporary for a call argument is a transport, not a second read.
//! Keep the actual source access (its projection and branch, including
//! a break value on another row) and both compiler records.
use super::*;
use crate::facts::effects::EffectSlot;
use crate::facts::draw_model::ArrowRecord;

type Instance = (InstanceArrow, Vec<usize>, bool, Option<(usize, usize)>);

fn stages(first: &ArrowRecord, call: &ArrowRecord) -> bool {
    let (source, via, callee) = match (&first.arrow, &call.arrow) {
        (
            Arrow::Copy {
                from: Endpoint::Place(p),
                to: a,
                ..
            },
            Arrow::Copy {
                from: Endpoint::Place(q),
                to: b,
                ..
            },
        ) if p != q && q.contains(p) && a == b => (p, q, a),
        (
            Arrow::Move {
                from: Endpoint::Place(p),
                to: a,
                row: s,
            },
            Arrow::Move {
                from: Endpoint::Place(q),
                to: b,
                row: t,
            },
        ) if p == q && a == b && s != t => (p, q, a),
        _ => return false,
    };
    let (Some(at), Some(e)) = (first.at, call.effect.as_ref()) else {
        return false;
    };
    let EffectSlot::Operand(slot) = e.slot else {
        return false;
    };
    // Projected copies have both the endpoint's column and the
    // precise field or dereference read. Compare the MIR operand,
    // never just the name of the caller or the y coordinate.
    let call_at = e.occurrence.at;
    if first.call.is_some()
        || call.call.is_none()
        || callee.call_at() != Some(call_at)
        || call.at != Some(call_at)
        || at == call_at
        || source.local != via.local
    {
        return false;
    }
    let direct = first.operand_of.contains(&(e.occurrence, slot));
    let reaches = call.source_stores.contains(&at);
    first.source_place.as_ref() == Some(source)
        && call.source_place.as_ref() == Some(source)
        && reaches
        && (direct || source == via)
}

pub(super) fn combine(body: &SingleBody, instances: &mut Vec<Instance>) {
    let mut fold = BTreeMap::new();
    let mut inputs = Vec::new();
    let mut calls = Vec::new();
    for (index, instance) in instances.iter().enumerate() {
        let (InstanceArrow::Model(_), [i], false, _) =
            (&instance.0, instance.1.as_slice(), instance.2, instance.3)
        else {
            continue;
        };
        let rec = &body.model.arrow_records[*i];
        if !matches!(&rec.arrow,Arrow::Move{to,..}|Arrow::Copy{to,..}if to.is_call()) {
            continue;
        }
        if rec.call.is_some() {
            calls.push((index, rec));
        } else {
            inputs.push((index, rec));
        }
    }
    for (index, operand) in calls {
        let mut paths = inputs.iter().filter(|(_, rec)| stages(rec, operand));
        if let (Some(&(src, _)), None) = (paths.next(), paths.next()) {
            fold.insert(index, src);
        }
    }
    for (&call, &source) in &fold {
        let rec = instances[call].1[0];
        instances[source].1.push(rec);
    }
    let mut i = 0;
    instances.retain(|_| {
        let keep = !fold.contains_key(&i);
        i += 1;
        keep
    });
}
