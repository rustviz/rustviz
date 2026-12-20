//! Keep the proved receipt, the source restriction and the retained
//! destructor. Only a transfer into the constructed value precedes its
//! receipt. The success of a later argument is a separate condition.
use super::super::{component_label, variant_label, Component};
use super::verify::constructed_members::{Detail, Home, Input, Members, Product, Source};

fn target(mut name: String, path: &[Component]) -> String {
    for part in path {
        name = match part {
            Component::Array { index, .. } if name.contains(' ') => {
                format!("element {index} of {name}")
            }
            Component::Array { index, .. } => format!("{name}[{index}]"),
            Component::Tuple(i) if name.contains(' ') => component_label(i, &name),
            Component::Tuple(i) => format!("{name}.{i}"),
            Component::Field { field, .. } if name.contains(' ') => component_label(field, &name),
            Component::Field { field, .. } => format!("{name}.{field}"),
            Component::Variant {
                variant_name,
                arity: 1,
                ..
            } => format!("the {variant_name} payload of {name}"),
            Component::Variant {
                field,
                variant_name,
                ..
            } => variant_label(field, variant_name, &name),
        }
    }
    name
}

// The unqualified Brief drop used to start the reading. It now
// starts a new sentence after the construction.
fn subject(brief: String) -> String {
    if let Some(rest) = brief
        .strip_prefix("the ")
        .filter(|s| s.contains(" field of "))
    {
        return format!("The {rest}");
    }
    if let Some(rest) = brief.strip_prefix("this temporary ") {
        return format!("This temporary {rest}");
    }
    brief
}

fn moves(m: &Members) -> String {
    if let [a, b] = &m.moves[..] {
        if let (
            Home::TemporaryTuple,
            Source::Constructor(left),
            Source::Constructor(right),
            [Component::Tuple(i)],
            [Component::Tuple(j)],
        ) = (&m.home, &a.source, &b.source, &a.into[..], &b.into[..])
        {
            return format!(
                "{left} and {right} move into temporary tuple fields {i} and {j}, respectively."
            );
        }
    }
    if let (Home::Binding(name), [a, b, x, y]) = (&m.home, &m.moves[..]) {
        if let (
            Source::Constructor(left),
            Source::Constructor(right),
            Source::Tuple(1),
            Source::Tuple(1),
            [Component::Tuple(i), Component::Tuple(0)],
            [Component::Tuple(j), Component::Tuple(0)],
            [Component::Tuple(k)],
            [Component::Tuple(l)],
        ) = (
            &a.source,
            &b.source,
            &x.source,
            &y.source,
            &a.into[..],
            &b.into[..],
            &x.into[..],
            &y.into[..],
        ) {
            if i == k && j == l && i != j {
                return format!(
                    "{left} moves into {name}.{i}.0. {right} moves into {name}.{j}.0. \
                                Their tuples move into {name}.{i} and {name}.{j}, respectively."
                );
            }
        }
    }
    if matches!(m.home, Home::Vector { .. }) {
        if let Some(content) = vector(m) {
            return content;
        }
    }
    if let (Home::Binding(name), [a, b, c]) = (&m.home, &m.moves[..]) {
        if let (
            Source::Constructor(left),
            Source::Variant(variant),
            Source::Constructor(right),
            [Component::Tuple(i), Component::Variant {
                variant_name,
                arity: 1,
                ..
            }],
            [Component::Tuple(j)],
            [Component::Tuple(k)],
        ) = (
            &a.source,
            &b.source,
            &c.source,
            &a.into[..],
            &b.into[..],
            &c.into[..],
        ) {
            if i == j && i != k && variant == variant_name {
                return format!("{left} moves into {variant}. The {variant} value moves into {name}.{i}. {right} moves into {name}.{k}.");
            }
        }
    }
    let mut clauses = Vec::new();
    for step in &m.moves {
        let from = match &step.source {
            Source::Constructor(value) => value.clone(),
            Source::StringCall(value) | Source::CloneCall(value) => format!("{value}’s result"),
            Source::EmptyVector => "The empty vector".into(),
            Source::Absent => "None".to_owned(),
            Source::Tuple(_) => "The tuple".to_owned(),
            Source::Variant(variant) => format!("The {variant} value"),
        };
        let to = match &m.home {
            Home::Binding(name) => target(name.clone(), &step.into),
            Home::Vector { .. } => target("the vector".into(), &step.into),
            Home::TemporaryVector => target("this temporary vector".into(), &step.into),
            Home::TemporaryVariant(v) => target(format!("the temporary {v}"), &step.into),
            Home::TemporaryTuple => match step.into.as_slice() {
                [Component::Tuple(i)] => format!("temporary tuple field {i}"),
                _ => target("the temporary tuple".into(), &step.into),
            },
            Home::InitialVector { number, callee } => {
                let to = target(
                    format!("the vector borrowed for argument {number}"),
                    &step.into,
                );
                clauses.push(format!("Before calling {callee}, {from} moved into {to}."));
                continue;
            }
            Home::Argument => match &step.into[..] {
                [Component::Field { field, .. }] => format!("field {field}"),
                _ => target("this argument".into(), &step.into),
            },
        };
        clauses.push(format!("{from} moves into {to}."));
    }
    clauses.join(" ")
}

pub(super) fn describe(detail: &Detail, full: String, brief: String) -> (String, String) {
    match detail {
        Detail::Input(i) => input(i, full, brief),
        Detail::LoopInput { first, second } => {
            let steps = format!("{first} and {second} move into vector elements 0 and 1, respectively. The vector moves to into_iter.");
            (format!("{steps} {full}"), format!("{steps} {brief}"))
        }
        Detail::ReferencedVariant {
            from,
            field,
            variant,
            callee,
        } => {
            let steps = format!("{from} moves into {field} of {variant}. {callee} receives an immutable reference to that {variant} value.");
            (format!("{steps} {full}"), format!("{steps} {brief}"))
        }
        Detail::ClonePayload {
            source,
            payload,
            element,
            variant,
        } => {
            let text = format!(
                "{source}’s result moves into {payload}. The {variant} value moves into {element}."
            );
            (text.clone(), text)
        }
        Detail::ComparedTuple {
            operand,
            callee,
            argument,
            fields: [first, second],
        } => {
            let side = if *operand == 0 { "left" } else { "right" };
            let receipt = format!(
                "For the {side} operand, {callee} receives ({first}, {second}) as argument {argument}."
            );
            (format!("{receipt} {full}"), format!("{receipt} {brief}"))
        }
        Detail::Members(m) => {
            let steps = moves(m);
            let brief = subject(brief);
            let full = subject(full);
            (format!("{steps} {full}"), format!("{steps} {brief}"))
        }
        Detail::Discard {
            maker,
            payload,
            variant,
            owner,
        } => (
            format!(
                "The {payload} returned by {maker} moves into {variant} in a temporary \
                 {owner}. {full}"
            ),
            format!(
                "{maker}’s result moves into {variant} in a temporary {owner}. {}",
                subject(brief)
            ),
        ),
        Detail::Empty { from } => (
            format!(
                "The String from {from} moves into a temporary for the empty array. \
                 {full}"
            ),
            format!(
                "Move from {from} into a temporary for the empty array. {}",
                subject(brief)
            ),
        ),
        Detail::Single { from, array } => (
            format!("The String moves from {from} to {array}[0]. {full}"),
            format!("Move from {from} to {array}[0]. {brief}"),
        ),
        Detail::ReplacedVariant {
            from,
            variant,
            owner,
            dest,
        } => {
            let transfer = format!(
                "Before the write, {from} moved into {variant}. The {owner} moves to \
                 {dest}."
            );
            (format!("{transfer} {full}"), format!("{transfer} {brief}"))
        }
        Detail::ReplacedArray { first, second } => {
            let transfer =
                format!("{first} and {second} move into array elements 0 and 1, respectively.");
            (format!("{transfer} {full}"), format!("{transfer} {brief}"))
        }
        Detail::Prepared {
            question,
            parameter,
            callee,
        } => (
            format!(
                "{full} A temporary holds it before the test. If {question} succeeds, \
                 the String moves to {parameter} in {callee}."
            ),
            format!(
                "{brief} String in a temporary before the test. If {question} succeeds, \
                 it moves to {parameter} in {callee}."
            ),
        ),
        Detail::Abandoned { from } => (
            format!("{full} It held the String moved from {from}."),
            format!("{brief} It held the String from {from}."),
        ),
    }
}

// The existing receipt names the vector's destination. Keep enough
// information in both styles to identify each element, even when two
// constructors share a line, type, variant or spelling.
fn vector(m: &Members) -> Option<String> {
    if m.moves
        .iter()
        .any(|s| matches!(s.source, Source::Constructor(_)))
    {
        return None;
    }
    let mut elements = vec![];
    for step in &m.moves {
        let Source::StringCall(call) = &step.source else {
            continue;
        };
        let [Component::Array { index, .. }, rest @ ..] = &step.into[..] else {
            return None;
        };
        elements.push((call, index, rest));
    }
    Some(match &elements[..] {
        [(call, i, [])] => format!("{call}’s result moves into vector element {i}."),
        [(call, i, [Component::Variant { variant_name, arity: 1, .. }])] =>
            format!("{call}’s result moves into {variant_name} in vector element {i}."),
        [(call, i, [Component::Tuple(field)])] =>
            format!("{call}’s result moves into tuple field {field}. The tuple moves into \
                 vector element {i}."),
        [(call, i, [Component::Tuple(0), Component::Variant {
            variant_name, arity: 1, option_string: true, ..
        }])] if
            m.moves.iter().any(|s| matches!(&s.source, Source::Tuple(2)) &&
                matches!(&s.into[..], [Component::Array { index, .. }] if index == *i)) &&
            m.moves.iter().any(|s| matches!(&s.source, Source::Absent) &&
            matches!(&s.into[..], [Component::Array { index, .. }, Component::Tuple(1)] if index == *i)) =>
            format!("{call}’s result moves into {variant_name}. The tuple \
                 ({variant_name}(…), None) moves into vector element {i}."),
        [(a, i, []), (b, j, [])] if matches!(m.home, Home::Vector { only_input: true }) =>
            format!("{a}’s and {b}’s results move to elements {i} and {j}, respectively."),
        [(a, i, []), (b, j, [])] =>
            format!("The results of {a} and {b} move into vector elements {i} and {j}, \
                 respectively."),
        [
            (a, i, [Component::Variant { variant_name: left, arity: 1, .. }]),
            (b, j, [Component::Variant { variant_name: right, arity: 1, .. }]),
        ] if left == right && i != j =>
            format!("The results of {a} and {b} move into {left} in elements {i} and {j}, \
                 respectively."),
        _ => return None,
    })
}

fn input(i: &Input, full: String, brief: String) -> (String, String) {
    let callee = &i.callee;
    let (preparation, what) = match &i.product {
        Product::Value(value) => (String::new(), value.clone()),
        Product::LiteralStruct { value, receipt } => {
            (format!("{value} moves as a whole. "), receipt.clone())
        }
        Product::Tuple { inputs, in_array } => {
            let mut members = match &inputs[..] {
                [a, b] => format!("{a} and {b} move into tuple fields 0 and 1, respectively. "),
                [a, b, c] => {
                    format!("{a}, {b} and {c} move into tuple fields 0, 1 and 2, respectively. ")
                }
                _ => unreachable!("verified tuple arity"),
            };
            if *in_array {
                members.push_str("The tuple moves into element 0. ");
            }
            (
                members,
                if *in_array {
                    "the array".into()
                } else {
                    "the tuple".into()
                },
            )
        }
        Product::Record { name, fields } => {
            let moves = fields
                .iter()
                .map(|(field, value)| format!("{value} moves into field {field}. "))
                .collect::<String>();
            (moves, format!("the {name}"))
        }
    };
    if i.inner_box {
        let sentence = format!("{preparation}The tuple moves to the inner {callee}.");
        return (sentence.clone(), sentence);
    }
    if i.moved
        && i.receiver
        && i.caption
        && matches!(i.product, Product::Tuple { in_array: true, .. })
    {
        let sentence = format!("{preparation}The array moves as {callee}’s receiver.");
        return (sentence.clone(), sentence);
    }
    let slot = match (i.receiver, i.number) {
        (true, _) => " as its receiver".to_owned(),
        (_, Some(n)) => format!(" as argument {n}"),
        _ => String::new(),
    };
    let sentence = if i.moved && !matches!(i.product, Product::LiteralStruct { .. }) {
        let mut what = what;
        if what.starts_with("the ") {
            what[..1].make_ascii_uppercase()
        }
        format!("{preparation}{what} moves to {callee}{slot}.")
    } else {
        format!("{preparation}{callee} receives {what}{slot}.")
    };
    if i.caption {
        // The function name was the entire label. It is now the name
        // in the parameter receipt.
        (sentence.clone(), sentence)
    } else {
        (format!("{sentence} {full}"), format!("{sentence} {brief}"))
    }
}

// The original fact can begin with an article even though its new
// first word is a type, a function, or an expression. Only change the
// case of openings generated here.
pub(super) fn after_condition(mut text: String) -> String {
    if [
        "The results of ",
        "The tuple ",
        "The array ",
        "The empty vector ",
        "The String ",
        "The range ",
        "Before calling ",
        "Before the write, ",
        "Move from ",
        "For the left operand, ",
        "For the right operand, ",
    ]
    .iter()
    .any(|s| text.starts_with(s))
    {
        text[..1].make_ascii_lowercase();
    }
    text
}

pub(super) fn new_opening(detail: &Detail) -> bool {
    !matches!(detail, Detail::Abandoned { .. } | Detail::Prepared { .. })
}
