//! Each pair is exhaustive over the proof catalog. No arbitrary text
//! argument or optional unchecked suffix. Names are checker-owned.
use super::*;

pub(super) fn prefix(proof: &verify::Proven) -> Option<String> {
    if matches!(
        proof.fact(),
        Fact::Drop {
            decision: DropDecision::Unwind { .. }
                | DropDecision::Runtime {
                    cleanup: Some(_),
                    ..
                },
            ..
        }
    ) {
        return Some("If the call unwinds, ".into());
    }
    if proof.both.is_some() && matches!(proof.fact(), Fact::Reserve { .. }) {
        return Some("In either arm, ".into());
    }
    if proof.capture().is_some() {
        return Some("Inside the closure, ".into());
    }
    if proof.arm().is_none()
        && !matches!(
            proof.cue(),
            Some(Cue::Frontier { .. } | Cue::AfterJoin { .. })
        )
    {
        return None;
    }
    Some(match proof.cue() {
        Some(Cue::LoopExit { .. }) => "After the loop, ".into(),
        Some(Cue::AfterJoin { .. }) => "After the paths rejoin, ".into(),
        Some(Cue::Frontier {
            label: Some(ArmLabel::Else),
            ..
        }) => "In the else arm, ".into(),
        Some(Cue::Frontier {
            label: Some(ArmLabel::Wildcard),
            ..
        }) => "In the _ arm, ".into(),
        Some(Cue::Frontier { label: None, .. }) => "On this path, ".into(),
        Some(Cue::LiteralTest { value, .. }) => {
            format!("When the Boolean constant tests {value}, ")
        }
        Some(Cue::Wildcard { .. }) => "In the _ arm, ".into(),
        Some(Cue::All(terms)) => conjunction(terms).unwrap_or_else(|| "On this path, ".into()),
        Some(Cue::AssertFailure { mac }) => format!("If this {mac}! fails, "),
        Some(Cue::AssertSuccess { mac, .. }) => format!("After the preceding {mac}! succeeds, "),
        Some(Cue::Enum {
            choice: Choice::Variant(v),
            ..
        }) => format!("In the {v} arm, "),
        Some(Cue::Enum {
            choice:
                Choice::Tuple {
                    first: Some((a, ..)),
                    variant,
                    ..
                },
            ..
        }) => format!("In the ({a}, {variant}) arm, "),
        Some(Cue::Enum {
            choice: Choice::Tuple { variant, input, .. },
            ..
        }) => format!("When {} is {variant}, ", input.name),
        Some(Cue::Enum {
            choice: Choice::Next(v),
            ..
        }) => format!("When next returns {v}, "),
        Some(Cue::Enum {
            choice: Choice::Continue,
            ..
        }) if matches!(
            proof.fact(),
            Fact::Relay {
                mode: RelayMode::QuestionMark(_),
                ..
            }
        ) =>
        {
            "When the earlier ? succeeds, ".into()
        }
        Some(Cue::Enum {
            choice: Choice::Continue,
            ..
        }) => "When ? succeeds, ".into(),
        Some(Cue::Enum {
            choice: Choice::Residual,
            ..
        }) => "On the early return from ?, ".into(),
        Some(Cue::Boolean { tested, value }) => format!("When {} is {value}, ", tested.name),
        Some(Cue::Comparison {
            condition: Some((x, op, n)),
            ..
        }) => format!("When {} {op} {n}, ", x.name),
        Some(Cue::Comparison { value, .. }) => format!("When the comparison is {value}, "),
        Some(Cue::Pattern {
            number,
            otherwise: false,
            ..
        }) => format!("In the {number} arm, "),
        Some(Cue::Pattern {
            number,
            otherwise: true,
            ..
        }) => format!("For values other than {number}, "),
        None | Some(Cue::Route { .. }) => "On this path, ".into(),
    })
}
fn conjunction(terms: &[(String, String, Cue)]) -> Option<String> {
    if terms.len() == 2 {
        let (a, b) = (&terms[0].2, &terms[1].2);
        match (a, b) {
            (
                Cue::Enum {
                    choice: Choice::Variant(x),
                    ..
                },
                Cue::Enum {
                    choice: Choice::Variant(y),
                    ..
                },
            ) => {
                return Some(if x == y {
                    format!("When both tests match {x}, ")
                } else {
                    format!("When matching {x} then {y}, ")
                })
            }

            (
                Cue::Enum {
                    choice: Choice::Continue,
                    ..
                },
                Cue::Enum {
                    choice: Choice::Continue,
                    ..
                },
            ) => return Some("After two ? operations succeed, ".into()),
            (
                Cue::Enum {
                    choice: Choice::Next(a),
                    source: x,
                    ..
                },
                Cue::Enum {
                    choice: Choice::Next(b),
                    source: y,
                    ..
                },
            ) if x != y => {
                return Some(format!(
                    "When next returns {a} and a later next returns {b}, "
                ))
            }
            (
                Cue::Enum {
                    choice: Choice::Continue,
                    ..
                },
                Cue::Enum {
                    choice: Choice::Residual,
                    ..
                },
            ) => return Some("When one ? succeeds and the next fails, ".into()),
            (Cue::AssertSuccess { mac: a, .. }, Cue::AssertSuccess { mac: b, .. }) if a == b => {
                return Some(format!("After both {a}! checks succeed, "))
            }
            (Cue::AssertSuccess { mac: a, .. }, Cue::AssertFailure { mac: b }) if a == b => {
                return Some(format!("If the first {a}! succeeds and the second fails, "))
            }
            _ => (),
        }
    }
    // Never describe two different tests as if they were one.
    if terms
        .iter()
        .filter(|(_, _, t)| {
            matches!(
                t,
                Cue::Enum {
                    choice: Choice::Next(_),
                    ..
                }
            )
        })
        .count()
        > 1
        || terms
            .iter()
            .filter(|(_, _, t)| {
                matches!(
                    t,
                    Cue::Enum {
                        choice: Choice::Residual | Choice::Continue,
                        ..
                    }
                )
            })
            .count()
            > 1
    {
        return None;
    }
    let mut parts = Vec::new();
    let mut anonymous = false;
    for (_, _, term) in terms {
        let part = match term {
            Cue::LiteralTest { value, .. } => format!("the Boolean constant tests {value}"),
            Cue::Boolean { tested, value } => format!("{} is {value}", tested.name),
            Cue::Comparison {
                condition: Some((x, op, n)),
                ..
            } => format!("{} {op} {n}", x.name),
            Cue::Comparison { value, .. } if !anonymous => {
                anonymous = true;
                format!("the comparison is {value}")
            }
            Cue::Enum {
                choice: Choice::Variant(v),
                ..
            } => format!("matching {v}"),
            Cue::Enum {
                choice: Choice::Next(v),
                ..
            } => format!("next returns {v}"),
            Cue::Enum {
                choice: Choice::Continue,
                ..
            } => "? succeeds".to_owned(),
            Cue::Enum {
                choice: Choice::Residual,
                ..
            } => "? fails".to_owned(),
            Cue::Pattern {
                number,
                tested: Some(p),
                otherwise: false,
                ..
            } => format!("{} == {number}", p.name),
            Cue::Pattern {
                number,
                otherwise: false,
                ..
            } => format!("{number} matches"),
            Cue::AssertFailure { mac } => format!("this {mac}! fails"),
            Cue::AssertSuccess { mac, .. } => format!("{mac}! succeeds"),
            _ => return None,
        };
        parts.push(part);
    }
    let condition = parts.join(" and ");
    (condition.split_whitespace().count() <= 9).then(|| format!("When {condition}, "))
}

pub(super) fn render(proof: &verify::Proven) -> (String, String) {
    let (mut explain, mut brief) = pair(proof);
    // The clause is scoped to this operation, including its path.
    let binding = match proof.fact() {
        Fact::Reserve { loan, .. }
        | Fact::Borrow {
            loan,
            to:
                None
                | Some(Destination::Invocation {
                    kind: InvocationKind::Closure,
                    ..
                }),
            ..
        } => loan.needs_mut.as_ref(),
        Fact::Store {
            origin: Some(StoreOrigin::StringAgain { needs_mut, .. }),
            ..
        } => needs_mut.as_ref(),
        _ => None,
    };
    if let Some(name) = binding {
        let words = prefix(proof).map_or(0, |s| s.split_whitespace().count());
        let extra = format!(" (requires mut on {name}).");
        if words
            + explain
                .split_whitespace()
                .count()
                .max(brief.split_whitespace().count())
            + extra.split_whitespace().count()
            <= 25
        {
            for sentence in [&mut explain, &mut brief] {
                if sentence.ends_with(").") {
                    sentence.truncate(sentence.len() - 2);
                    sentence.push_str(&format!(", requires mut on {name})."));
                } else if sentence.ends_with('.') {
                    sentence.pop();
                    sentence.push_str(&extra);
                }
            }
        }
    }
    if let Fact::Borrow {
        loan,
        usage: Some(BorrowUse::AfterDivergence { definitions, .. }),
        ..
    } = proof.fact()
    {
        let p = &loan.source.name;
        if definitions.is_empty() {
            explain.push_str(" The other branch diverges and cannot reach this borrow.");
            brief.push_str(" The other branch diverges.");
        } else {
            explain.push_str(&format!(" Every arm reaching this borrow initializes {p}. The diverging arm never gets here."));
            brief.push_str(&format!(
                " All arriving arms initialize {p}. One arm diverges."
            ));
        }
    }
    let Some(path) = prefix(proof) else {
        // Only generated descriptions contain an article and space.
        // Preserve the spelling of user identifiers.
        let capitalize = |mut s: String| {
            if s.starts_with("the ") || s.starts_with("this ") || s.starts_with("parameter ") {
                s[..1].make_ascii_uppercase();
            }
            s
        };
        return (capitalize(explain), capitalize(brief));
    };
    // Never change the case of a user identifier.
    let qualify = |s: String, word: bool| {
        let mut text = s;
        if word {
            if let Some(first) = text.get_mut(..1) {
                first.make_ascii_lowercase();
            }
        }
        format!("{path}{text}")
    };
    let lower = match proof.fact() {
        Fact::Move {
            to: Destination::Unspecified,
            ..
        }
        | Fact::Copy {
            to: Destination::Unspecified,
            ..
        } => true,
        Fact::Move { source, .. } | Fact::Copy { source, .. } => {
            source.ty != Category::Value || source.name.starts_with("the ")
        }
        Fact::Borrow {
            usage:
                Some(
                    BorrowUse::Loop { .. }
                    | BorrowUse::Argument {
                        second: Some(_), ..
                    },
                ),
            ..
        } => false,
        Fact::Borrow {
            loan: Loan { via: Some(_), .. },
            ..
        } => false,
        Fact::Handoff { delivery: d }
            if !d.source_side
                && !d.receipt
                && !explain.starts_with("This ")
                && !explain.starts_with("Moving ") =>
        {
            match &d.destination {
                Recipient::Argument { .. } => true,
                Recipient::Binding { dest, .. } => {
                    dest.name.starts_with("the ")
                        || dest.name.starts_with("field ")
                        || dest.name.starts_with("element ")
                }
            }
        }
        Fact::Borrow { loan, to, .. } => {
            loan.receiver.is_none() && !matches!(to, Some(Destination::Place(_)))
        }
        Fact::Result {
            via:
                ResultPath::Portion { .. }
                | ResultPath::Staged { .. }
                | ResultPath::Prepared { .. }
                | ResultPath::Scratch
                | ResultPath::Temporary
                | ResultPath::ForFormatting { .. },
            ..
        } => true,
        Fact::Result { dest, .. }
            if dest.id.local == rustc_middle::mir::RETURN_PLACE
                || dest.name.starts_with("the ") =>
        {
            true
        }
        Fact::Yielded { .. }
        | Fact::Result { .. }
        | Fact::Store { .. }
        | Fact::Parameter { .. } => false,
        Fact::Drop { .. } | Fact::Reserve { .. } | Fact::HeldThrough { .. } => false, // Rust
        _ => true,
    };
    (
        qualify(explain, lower),
        qualify(brief, !matches!(proof.fact(), Fact::Signature { .. })),
    )
}

// Both outcomes are part of one proposition, without an arm
// qualifier that would restrict the mark to one of the outcomes.
fn outcome(cue: &Cue) -> String {
    match cue {
        Cue::Boolean { tested, value } => format!("when {} is {value}", tested.name),
        Cue::Comparison { value, .. } => format!("when the comparison is {value}"),
        Cue::Enum {
            choice: Choice::Variant(v),
            ..
        } => format!("for {v}"),
        Cue::Enum {
            choice: Choice::Next(v),
            ..
        } => format!("when next returns {v}"),
        Cue::Enum {
            choice: Choice::Continue,
            ..
        } => "on success".into(),
        Cue::Enum {
            choice: Choice::Residual,
            ..
        } => "on ? failure".into(),
        _ => unreachable!("checked contrast"),
    }
}

fn pair(proof: &verify::Proven) -> (String, String) {
    use Fact::*;
    let noun = |k| match k {
        LoanKind::Shared => "shared",
        LoanKind::Unique => "unique",
        LoanKind::Mutable => "mutable",
    };
    let what = |t| match t {
        Category::Value => "value",
        Category::SharedRef => "shared reference",
        Category::MutRef => "mutable reference",
    };
    match proof.fact(){
        NoPayload{place,variant:Some(v),..}=>(
            format!("For the {v} variant of {}, cleanup skips the payload drop and runs the Box destructor.",place.name),
            format!("For {}’s {v} variant, drop the Box without dropping the payload.",place.name)),
        NoPayload{place,variant:None,..}=>(
            format!("Each arm moves {} or all its fields. Nothing remains to drop there.",place.name),
            format!("No value remains to drop in {}.",place.name)),
        Handoff{delivery}=>handoff(delivery),
        Move{source,to:Destination::Unspecified,..}=>(
            format!("This moves the {} out of {}.",what(source.ty),source.name),
            format!("Move out of {}.",source.name)),
        Copy{source,to:Destination::Unspecified,..} if source.ty==Category::Value && source.name.starts_with("the ")=>(
            format!("This copies {}.",source.name),format!("Copy {}.",source.name)),
        Copy{source,to:Destination::Unspecified,..}=>(
            format!("This copies the {} in {}.",what(source.ty),source.name),
            format!("Copy {}.",source.name)),
        Move{source,to,..}|Copy{source,to,..}=>{
            let (verb,imperative)=if matches!(proof.fact(),Move{..}){("moves","Move")}else{("is copied","Copy")};
            let from=&source.name;
            let subject=match source.ty{
                Category::Value=>from.strip_prefix("the ").map_or_else(||from.clone(),|rest|format!("The {rest}")),
                t=>format!("The {} in {from}",what(t)),
            };
            let target=match to{
                Destination::Unspecified=>unreachable!(),
                Destination::Invocation{kind,..}=>match kind {
                    InvocationKind::Closure=>"the closure call",
                    InvocationKind::FnOnce=>"the FnOnce call",
                    InvocationKind::FnMut=>"the FnMut call",
                    InvocationKind::Fn=>"the Fn call",
                }.into(),
                Destination::CapturedArgument{callee,static_bound:Some(_),..}=>format!("the closure passed to {callee}, which requires a 'static closure"),
                Destination::CapturedArgument{callee,..}=>format!("the closure passed to {callee}"),
                Destination::Call{callee,argument,..}=>format!("parameter {argument} of {callee}"),
                Destination::Capture{closure,..}=>format!("the closure in {}",closure.name),
                Destination::Place(p)=>p.name.clone(),
                Destination::Return=>"the return value".into(),
            };
            let prefix=if source.ty==Category::MutRef{"mutable reference "}else{""};
            let restriction=if matches!(to,Destination::Call{explicit_drop:true,..}){
                " Rust forbids calling Drop::drop directly."
            }else{""};
            (format!("{subject} {verb} to {target}.{restriction}"),format!("{imperative} {prefix}{from} to {target}.{restriction}"))
        }
        Parameter{dest,part:Some(field),..}=>{
            let p=if field.indirect{"behind"}else{"of"};
            let arg=if field.index{format!("{} of argument {}",field.field,field.arg)}else{format!("field {} {p} argument {}",field.field,field.arg)};
            let action=if field.borrowed{format!("a {} to ",what(dest.ty))}else{String::new()};
            (format!("{} receives {action}{arg} from the caller.",dest.name),
                format!("Bind {} from the caller’s {arg}.",dest.name))
        }
        Parameter{dest,part:None,wild:true}=>(
            format!("The caller passes a {} as {}. The _ pattern binds no name.",what(dest.ty),dest.name),
            format!("Pass a {} as {} (_ binds no name).",what(dest.ty),dest.name)),
        Parameter{dest,part:None,..} if dest.name.starts_with("parameter ")=>(
            format!("The caller passes a {} as {}.",what(dest.ty),dest.name),
            format!("Pass a {} as {}.",what(dest.ty),dest.name)),
        Parameter{dest,part:None,..}=>(
            format!("{} receives a {} from the caller.",dest.name,what(dest.ty)),
            format!("Pass a {} into {}.",what(dest.ty),dest.name)),
        Yielded{source,dest,kind_of_input,adapter,..}=>{
            let over=match adapter{
                Some(name)=>format!("{name}’s result for {}",source.name),
                None=>format!("{}{}",if *kind_of_input==LoanKind::Mutable {"&mut "}else{"&"},source.name),
            };
            (format!("{} receives the {} yielded by the iterator over {over}.",dest.name,what(dest.ty)),
             format!("Bind the {} from iterating over {over} to {}.",what(dest.ty),dest.name))
        }
        MacroInput{mac,purpose,loan,producer,arg,..}=>{
            let src=producer.as_ref().map_or_else(||loan.source.name.clone(),|s|format!("{s}’s result"));
            let side=if *arg==0{"left"}else{"right"};
            match purpose{
                MacroUse::Formatting=>(
                    format!("The {mac}! macro borrows {src} by shared reference for formatting."),
                    format!("Borrow {src} for {mac}! (shared).")),
                MacroUse::Comparison=>(
                    format!("The {side} input to the {mac}! comparison receives a shared reborrow of {src}."),
                    format!("Pass a shared reborrow of {src} as the {side} comparison input.")),
                MacroUse::Failure=>(
                    format!("The failure report takes another shared reborrow of {src}."),
                    format!("Reborrow {src} for the failure report (shared).")),
            }
        }
        Relay{mode,callee,receiver,argument,..}=>{
            let target=format!("parameter {argument} of {receiver}");
            match mode{
                RelayMode::Tested{literal,..}=>(
                    format!("The comparison with {literal:?}, if reached, reborrows {callee}’s result."),
                    format!("Reborrow {callee}’s result if testing against {literal:?}.")),
                RelayMode::Compared{mac,side,failure,..}=>{
                    let which=if *side==0{"left"}else{"right"};
                    if *failure{
                        (format!("If {mac}! fails, its report reborrows {callee}’s result on the {which}."),
                        format!("On failure, reborrow {callee}’s result for the {which} operand."))
                    }else{
                        (format!("The {which} side of {mac}! uses a shared reborrow of {callee}’s result."),
                        format!("Reborrow {callee}’s result for the {which} side of {mac}!."))
                    }
                }
                RelayMode::Invoked{kind,..}=>(
                    format!("The closure call uses a {} reborrow of {callee}’s result.",noun(*kind)),
                    format!("Reborrow {callee}’s result for the closure call ({}).",noun(*kind))),
                RelayMode::ForLoop(how)|RelayMode::QuestionMark(how)=>{
                    let where_to=if matches!(mode,RelayMode::ForLoop(..)){"the for loop’s into_iter call"}else{"the ? operator"};
                    let (verb,action)=match how{
                        Pass::Move=>("moves","Move"),
                        Pass::Copy=>("is copied","Copy"),
                        Pass::ByValue=>("goes","Pass"),
                    };
                    (format!("The result of {callee} {verb} to {where_to}."),
                     format!("{action} {callee}’s result to {where_to}."))
                }
                RelayMode::Reborrow{source,kind,target:Some(ty)}=>{
                    let recipient=if callee==receiver{format!("the next {receiver} call")}else{receiver.clone()};
                    (format!("Parameter {argument} of {recipient} receives a {} reborrow of the {ty} from {callee} on {}.",noun(*kind),source.name),
                     format!("Reborrow {ty} through {} for parameter {argument} of {recipient} ({}).",source.name,noun(*kind)))
                }
                RelayMode::Reborrow{source,kind,target:None}=>(
                    format!("Parameter {argument} of {receiver} gets a {} reborrow of the reference {callee} returns for {}.",noun(*kind),source.name),
                    format!("Reborrow {callee}’s result for {} as argument {argument} to {receiver}.",source.name)),
                RelayMode::Method{source,how}=>{
                    let (verb,action)=match how{
                        Pass::Copy=>("is copied","Copy"),
                        Pass::Move=>("moves","Move"),
                        Pass::ByValue=>("goes","Pass"),
                    };
                    (format!("The {callee} result for {} {verb} to {target}.",source.name),
                     format!("{action} {callee}’s result for {} to {target}.",source.name))
                }
                RelayMode::Lent{kind,deref}=>{
                    let via=if *deref{"reborrow"}else{"borrow"};
                    (format!("Parameter {argument} of {receiver} receives a {} {via} of {callee}’s result.",noun(*kind)),
                     format!("Pass a {} {via} of {callee}’s result to {target}.",noun(*kind)))
                }
                RelayMode::Packed{parts,how}=>{
                    let mut at=target.clone();
                    for part in parts{
                        at=match part{
                            Component::Variant{arity:1,variant_name,..}=>format!("the {variant_name} payload of {at}"),
                            Component::Variant{field,variant_name,..}=>format!("field {field} of {variant_name} in {at}"),
                            Component::Tuple(i)=>format!("field {i} of {at}"),
                            Component::Array{index,..}=>format!("element {index} of {at}"),
                            Component::Field{field,..}=>format!("field {field} of {at}"),
                        };
                    }
                    let (verb,action)=match how{Pass::Move=>("moves","Move"),Pass::Copy=>("is copied","Copy"),Pass::ByValue=>("goes","Pass")};
                    (format!("The result of {callee} {verb} into {at}."),format!("{action} {callee}’s result into {at}."))
                }
                RelayMode::Direct(Pass::Move)=>(
                    format!("The result of {callee} moves to {target}."),
                    format!("Move {callee}’s result to {target}.")),
                RelayMode::Direct(Pass::Copy)=>(
                    format!("The result of {callee} is copied to {target}."),
                    format!("Copy {callee}’s result to {target}.")),
                RelayMode::Direct(Pass::ByValue)=>(
                    format!("The result of {callee} goes to {target}."),
                    format!("Pass {callee}’s result to {target}.")),

            }
        }
        Constant{dest,..}=>(
            format!("A constant goes into {}.",dest.name),
            format!("Put a constant in {}.",dest.name)),
        Result{via:ResultPath::FormattedReturn,..}=>(
            "This function returns the String that format! builds.".into(),
            "Return the formatted String.".into()),
        Result{via:ResultPath::VectorReturn,..}=>(
            "This function returns the Vec that vec! builds.".into(),
            "Return the new Vec.".into()),
        Result{callee,via:ResultPath::IntegerCast{ty,..},..}=>(
            format!("The return value is the result of {callee} cast to {ty}."),
            format!("Return {callee}’s result as {ty}.")),
        Result{callee,dest,via:ResultPath::ForFormatting{formatting,..}}=>(
            format!("This temporary receives the {} returned by {callee} for {}! to borrow by shared reference.",what(dest.ty),formatting.mac),
            format!("Store {callee}’s result in this temporary for {}! to borrow by shared reference.",formatting.mac)),
        Result{callee,dest,via:ResultPath::Prepared{..}}=>(
            format!("This call prepares the {} for {} in a temporary.",what(dest.ty),dest.name),
            format!("Prepare {callee}’s {} for {}.",what(dest.ty),dest.name)),
        Result{callee,dest,via:ResultPath::Scratch}=>(
            format!("The {} returned by {callee} goes into a temporary.",what(dest.ty)),
            format!("Store {callee}’s {} in a temporary.",what(dest.ty))),
        Result{callee,dest,via:ResultPath::Temporary}=>(
            format!("This temporary receives the {} returned by {callee}.",what(dest.ty)),
            format!("Store {callee}’s result in this temporary.")),
        Result{callee,dest,via:ResultPath::WithInputs{producer,how,first,second}}=>{
            let (verb,action)=match how{
                Pass::Move=>("moved into","move"),
                Pass::ByValue=>("passed to","pass"),
                Pass::Copy=>("copied to","copy"),
            };
            let (what_from,args)=if let Some(second)=second{
                (format!("separate {producer} results"),format!("parameters {} and {}",first.argument,second.argument))
            }else{
                let input=if callee==producer{format!("another {producer} result")}else{format!("{producer}’s result")};
                (input,format!("parameter {}",first.argument))
            };
            let output=if dest.ty==Category::Value{"return value"}else{what(dest.ty)};
            (format!("{} receives {callee}’s {output}, with {what_from} {verb} {args}.",dest.name),
             format!("Store {callee}’s result in {} ({action} {what_from} to {args}).",dest.name))
        }
        Result{callee,dest,via:ResultPath::Staged{assignment:Some(Reassignment::Replaced{..}),..}}=>(
            format!("The replacement String returned by {callee} moves to {}.",dest.name),
            format!("Move {callee}’s result to {} as a replacement.",dest.name)),
        Result{callee,dest,via:ResultPath::Staged{assignment:Some(Reassignment::Restored{..}),..}}=>(
            format!("The String returned by {callee} moves to {}, reinitializing it.",dest.name),
            format!("Reinitialize {} by moving {callee}’s result.",dest.name)),
        Result{callee,dest,via:ResultPath::Staged{copy,..}}=>{
            let (verb,action)=if *copy{("is copied","Copy")}else{("moves","Move")};
            (format!("The {} returned by {callee} {verb} to {}.",what(dest.ty),dest.name),
                format!("{action} {callee}’s result to {}.",dest.name))
        }
        Result{dest,via:ResultPath::Portion{source,mode,..},..}=>{
            let (verb,noun,action,prep)=match mode{
                Extraction::Move=>("moves","".into(),"Move","to"),
                Extraction::Copy=>("copies","".into(),"Copy","to"),
                Extraction::Borrow=>("stores",format!("a {} to ",what(dest.ty)),"Borrow","for"),
            };
            let into=if *mode==Extraction::Borrow{"in"}else{"to"};
            (format!("This {verb} {noun}{} {into} {}.",source.name,dest.name),
                format!("{action} {} {prep} {}.",source.name,dest.name))
        }
        Result{dest,callee,via:ResultPath::Projection{path,mode,..}}=>{
            let mut part=format!("{callee}’s result");
            for p in path{
                part=match p{
                    Part::Deref=>format!("the value behind {part}"),
                    Part::Field(field)=>format!("field {field} of {part}"),
                    Part::Element(index)=>format!("element {index} of {part}"),
                };
            }
            let (taken,action)=match mode {
                Extraction::Borrow=>(format!("a {} to",what(dest.ty)),"Borrow"),
                Extraction::Move=>("ownership of".to_owned(),"Move"),
                Extraction::Copy=>("a copy of".to_owned(),"Copy"),
            };
            let prep=if *mode==Extraction::Borrow{"for"}else{"to"};
            (format!("{} gets {taken} {part}.",dest.name),
             format!("{action} {part} {prep} {}.",dest.name))
        }
        Result{dest,callee,via:ResultPath::Payload{field,arity,copy,inner,..}}=>{
            let mut payload=if *arity==1 {"the payload".to_owned()}else{format!("field {field}")};
            for f in inner {payload=format!("field {f} of {payload}")}
            let (verb,action)=if *copy {("a copy of ","Copy")}else{("ownership of ","Move")};
            (format!("{} receives {verb}{payload} from {callee}’s result.",dest.name),
                format!("{action} {payload} from {callee}’s result to {}.",dest.name))
        }
        Result{dest,via:ResultPath::Selection(s),..}=>{
            let action=match s.operation {ProjectionCall::Index=>"indexing",ProjectionCall::Deref=>"dereferencing"};
            let p=&s.input.name;
            let d=&dest.name;
            if s.reborrow && dest.id.local==rustc_middle::mir::RETURN_PLACE{
                (format!("This function returns a {} by reborrowing the result of {action} {p}.",what(dest.ty)),
                 format!("Return a reborrow of the result of {action} {p}."))
            }else if s.reborrow {
                (format!("{d} gets a {} by reborrowing the result of {action} {p}.",what(dest.ty)),
                 format!("Reborrow the result of {action} {p} for {d}."))
            } else {
                (format!("{d} gets a copy of the value selected by {action} {p}."),
                 format!("Copy the value selected by {action} {p} to {d}."))
            }
        }
        Result{callee,dest,via:ResultPath::Whole} if dest.id.local==rustc_middle::mir::RETURN_PLACE && dest.components.is_empty()=>(
            format!("The call to {callee} supplies this function’s return value."),
            format!("Return {callee}’s result.")),
        Result{callee,dest,via:ResultPath::Whole} if !dest.components.is_empty() && dest.name.contains(' ')=>(
            format!("The result of {callee} goes into {}.",dest.name),
            format!("Store {callee}’s result in {}.",dest.name)),
        Result{callee,dest,via:ResultPath::Reborrow}=>(
            format!("{} gets a {} by reborrowing {callee}’s result.",dest.name,what(dest.ty)),
            format!("Reborrow {callee}’s result for {}.",dest.name)),
        Result{callee,dest,via:ResultPath::Whole}=>(
            format!("{} receives the {} returned by {callee}.",dest.name,what(dest.ty)),
            format!("Store {callee}’s result in {}.",dest.name)),
        Borrow{loan:Loan{via:Some(via),..},..}=>(
            format!("Rust reborrows {} through the temporary shared reference.",via.base.name),
            format!("Reborrow {} through the temporary (shared).",via.base.name)),
        Borrow{loan,usage:Some(BorrowUse::Assertion{mac,operand,reborrow,..}),..}=>{
            let side=if *operand==0 {"left"}else{"right"};
            let p=&loan.source.name;
            if *reborrow {
                (format!("The {mac}! macro borrows {p} by shared reference and reborrows it for the {side} operand of the comparison."),
                    format!("Borrow {p} for {mac}! (shared), reborrow for the {side} operand."))
            }else{
                (format!("The {mac}! macro borrows {p} by shared reference and copies its value for the {side} operand."),
                    format!("Borrow {p} for {mac}! (shared), copy the {side} operand."))
            }
        }
        Borrow{loan,usage:Some(BorrowUse::Index(v)),to:Some(Destination::Call{callee,argument,..}),..}=>(
            format!("For {}, parameter {argument} of {callee} receives a {} reference to {}.",v.recipient.name,noun(loan.kind),loan.source.name),
            format!("Borrow {} for {} via {callee} ({}).",loan.source.name,v.recipient.name,noun(loan.kind))),
        Borrow{loan,usage:Some(BorrowUse::Loop{..}),..}=>(
            format!("Rust takes a {} reference to {} for this loop’s iterator.",noun(loan.kind),loan.source.name),
            format!("Start {} borrow of {} for iteration.",noun(loan.kind),loan.source.name)),
        Borrow{loan,usage:Some(BorrowUse::Argument{second:Some(_),kind,..}),to:Some(Destination::Call{callee,argument,..}),..}=>{
            let (first,next)=(noun(loan.kind),noun(*kind));
            let p=&loan.source.name;
            (format!("Rust takes a {first} reference to {p} and passes a {next} reborrow to parameter {argument} of {callee}."),
             format!("Borrow {p} ({first}), reborrow for parameter {argument} of {callee} ({next})."))
        }
        Borrow{loan,usage:Some(BorrowUse::Return{second:Some(_),kind,..}),..}=>{
            let (first,next)=(noun(loan.kind),noun(*kind));
            let p=&loan.source.name;
            (format!("This function takes a {first} reference to {p} and returns a {next} reborrow."),
             format!("Borrow {p} ({first}), return a {next} reborrow."))
        }
        Borrow{loan,usage:Some(BorrowUse::Argument{kind,..}),to:Some(Destination::Call{callee,argument,..}),..}=>{
            let k=noun(*kind);
            let first=if loan.kind==LoanKind::Shared{"&"}else{"&mut "};
            let p=&loan.source.name;
            (format!("Parameter {argument} of {callee} receives a {k} reborrow of {first}{p}."),
             format!("Reborrow {first}{p} for parameter {argument} of {callee} ({k})."))
        }
        Borrow{loan,usage:Some(BorrowUse::Return{kind,..}),..}=>{
            let k=noun(*kind);
            let first=if loan.kind==LoanKind::Shared{"&"}else{"&mut "};
            let p=&loan.source.name;
            (format!("This function returns a {k} reference by reborrowing {first}{p}."),
             format!("Return a {k} reborrow of {first}{p}."))
        }
        Borrow{loan,usage:Some(BorrowUse::Environment{closure,kind,..}),..}=>{
            let p=&loan.source.name;
            let who=closure.as_ref().map_or_else(||"the closure".into(),|c|format!("the closure in {}",c.name));
            let k=noun(loan.kind);
            let by=if loan.kind==LoanKind::Unique{"by unique borrow".into()}else{format!("by {k} reference")};
            (format!("Creating {who} borrows {p} for its environment ({k} borrow)."),
             format!("Capture {p} {by} for {who} ({kind})."))
        }
        Borrow{loan:Loan{kind:LoanKind::Unique,source,..},..}=>(
            format!("The closure takes a unique borrow of {}.",source.name),
            format!("Borrow {} uniquely for the closure.",source.name)),
        Borrow{loan,to:Some(to),..}=>{
            let k=noun(loan.kind);
            let p=&loan.source.name;
            let target=match to{
                Destination::Invocation{kind:InvocationKind::Closure,..}=>return (
                    format!("The call takes a {k} reference to the closure in {p}."),
                    format!("Borrow {p} for the call ({k}).")),
                Destination::Invocation{kind,..}=>{
                    let name=match kind{
                        InvocationKind::Closure=>unreachable!(),
                        InvocationKind::Fn=>"Fn",
                        InvocationKind::FnMut=>"FnMut",
                        InvocationKind::FnOnce=>"FnOnce",
                    };
                    return (
                        format!("The {name} call takes a {k} reference to {p}."),
                        format!("Borrow {p} for the {name} call ({k})."))
                }
                Destination::Call{callee,argument,..}=>format!("Parameter {argument} of {callee}"),
                Destination::Capture{closure,..}=>return (
                    format!("The closure in {} captures a {k} reference to {p}.",closure.name),
                    format!("Capture a {k} reference to {p} in {}.",closure.name)),
                Destination::Return=>"The return value".into(),
                Destination::Place(d)=>d.name.clone(),
                _=>unreachable!(),
            };
            let brief_target=match to {
                Destination::Call{callee,argument,..}=>format!("parameter {argument} of {callee}"),
                Destination::Return=>"the return value".into(),
                _=>target.clone(),
            };
            (format!("{target} receives a {k} reference to {p}."),format!("Borrow {p} for {brief_target} ({k})."))
        }
        Borrow{loan,to:None,formatting:Some(fmt),..}=>(
            format!("The {}! macro borrows {} by shared reference for formatting.",fmt.mac,loan.source.name),
            format!("Borrow {} for {}! (shared).",loan.source.name,fmt.mac)),
        Borrow{loan,to:None,formatting:None,..}=>{
            let k=noun(loan.kind);
            let p=&loan.source.name;
            if let Some(h)=&loan.receiver{
                (format!("{} receives a {k} reference to {p}.",h.name),
                 format!("Borrow {p} for {} ({k}).",h.name))
            }else{
                (format!("A {k} borrow of {p} starts here."),format!("Start {k} borrow of {p}."))
            }
        }
        Reserve{loan,aggregate:Some(_),..}=>(
            format!("Rust reserves a mutable borrow of {} before storing the reference in a new value.",loan.source.name),
            format!("Reserve a mutable borrow of {} for the new value.",loan.source.name)),
        Reserve{loan,slice_coercion:true,..}=>(
            format!("Rust reserves a mutable borrow of {} before converting the reference to a slice reference.",loan.source.name),
            format!("Reserve mutable borrow of {} before slice coercion.",loan.source.name)),
        Reserve{loan,..}=>(
            format!("Rust reserves a mutable borrow of {} before the call.",loan.source.name),
            format!("Reserve mutable borrow of {}.",loan.source.name)),
        Activate{loan,..} if proof.both.is_some()=>{
            let pair=proof.both.as_ref().unwrap();
            let (a,b)=(&pair.first_method.method,&pair.second_method.method);
            let name=&loan.source.name;
            if a==b {
                (format!("The mutable borrow of {name} becomes active at {a}."),
                 format!("Activate mutable borrow of {name} at {a}."))
            } else {
                (format!("The mutable borrow of {name} becomes active at {a} or {b}."),
                 format!("Activate mutable borrow of {name} at {a} or {b}."))
            }
        }
        End{loan,..} if proof.contrast.is_some()=>{
            let c=proof.contrast.as_ref().unwrap();
            let (a,b)=(outcome(&c.ended),outcome(&c.continues));
            let (k,p)=(noun(loan.kind),&loan.source.name);
            (format!("The {k} borrow of {p} ends {a} and continues {b}."),
                format!("End {k} borrow of {p} {a}, keep it {b}."))
        }
        CallerBoundary{holder,..} if proof.contrast.is_some()=>{
            let c=proof.contrast.as_ref().unwrap();
            let (a,b)=(outcome(&c.ended),outcome(&c.continues));
            let h=&holder.name;
            if let Some((target,_))=&c.recipient {
                let dest=&target.name;
                (format!("At this test, {dest} gets a reborrow through {h} {b}, while the other arm skips that use."),
                 format!("Reborrow through {h} into {dest} {b}, skip that use otherwise."))
            } else {
                (format!("The arm taken {b} uses {h} directly, while the other arm skips that use."),
                 format!("Use {h} directly {b}, skip that use {a}."))
            }
        }
        End{loan,..} if proof.both.is_some()=>(
            format!("The mutable borrow of {} ends when the method returns.",loan.source.name),
            format!("End mutable borrow of {} on method return.",loan.source.name)),
        Activate{site:ActivationSite::Aggregate,loan,..}=>(
            format!("The mutable borrow of {} takes effect as the reference enters the new value.",loan.source.name),
            format!("Activate the mutable borrow of {} during construction.",loan.source.name)),
        Activate{site:ActivationSite::Slice,loan,..}=>(
            format!("The mutable borrow of {} takes effect at the conversion to a slice reference.",loan.source.name),
            format!("Activate the mutable borrow of {} at the slice conversion.",loan.source.name)),
        Activate{site:ActivationSite::Direct,loan,method}=>{
            let name=&loan.source.name;
            let call=method.as_ref().map_or_else(||"the call".to_owned(),|m|format!("the {} call",m.method));
            (format!("At {call}, the mutable borrow of {name} blocks direct access until it ends."),
             format!("Activate the mutable borrow of {name} at {call}, blocking direct access."))
        }
        Activate{loan,method:Some(m),..}=>{
            let call=if let Some(n)=m.constant {format!("{}({n})",m.method)}else{m.method.clone()};
            (format!("The reserved mutable borrow of {} becomes active at the call to {call}.",loan.source.name),
             format!("Activate mutable borrow of {} at {call}.",loan.source.name))
        }
        Activate{loan,method:None,..}=>(
            format!("The reserved mutable borrow of {} becomes active at the call.",loan.source.name),
            format!("Activate mutable borrow of {}.",loan.source.name)),
        Duration{loan,holder,..}=>{
            let k=noun(loan.kind);
            let h=&holder.name;
            (format!("The inferred lifetime of the {k} reborrow created for {h} ends here on every path reaching this point."),
             format!("End the {k} reborrow for {h} on every path here."))
        }
        End{loan,link:Some(EndLink::Analysis{unreachable,..}),..}=>{
            let p=&loan.source.name;
            let k=noun(loan.kind);
            if *unreachable{
                (format!("The borrow checker stops tracking the {k} borrow of {p} from the unreachable alternative."),
                 format!("End tracking of the unreachable alternative’s {k} borrow of {p}."))
            }else{
                (format!("The borrow checker stops tracking a possible {k} borrow of {p} from another path."),
                 format!("Stop tracking the other path’s possible {k} borrow of {p}."))
            }
        }
        End{loan,link:Some(EndLink::Demand{region_after,region_before,..}),..}=>{
            let p=&loan.source.name;
            let k=noun(loan.kind);
            if *region_after{
                (format!("Local use of this {k} borrow of {p} ends here. Its inferred lifetime continues."),
                 format!("End local use of the {k} borrow of {p}. Its lifetime continues."))
            }else if *region_before{
                (format!("The {k} borrow of {p} ends here if present."),
                 format!("End the {k} borrow of {p} if present."))
            }else{
                (format!("Local use of the reference derived from the {k} borrow of {p} ends here."),
                 format!("End local use through the {k} borrow of {p}."))
            }
        }
        End{loan,link:Some(EndLink::Departure{..}),..}=>{
            let k=noun(loan.kind);
            let p=&loan.source.name;
            (format!("The {k} borrow of {p} ends after this cleanup step."),
             format!("End {k} borrow of {p} after cleanup here."))
        }
        End{loan,link:Some(EndLink::Tracked{replacement,conditional,..}),..}=>{
            let k=noun(loan.kind);
            if let Some(base)=replacement{
                let h=&base.name;
                if *conditional{
                    (format!("Reassigning {h} ends tracking of a possible {k} reborrow through it. Its inferred lifetime continues."),
                     format!("Stop tracking a possible {k} reborrow through {h}. Its lifetime continues."))
                }else{
                    (format!("Reassigning {h} ends tracking of this {k} reborrow. Its inferred lifetime continues."),
                     format!("Stop tracking the {k} reborrow through {h}. Its lifetime continues."))
                }
            }else{
                let p=&loan.source.name;
                if *conditional{
                    (format!("Where still tracked, the {k} borrow of {p} ends here."),
                     format!("End the {k} borrow of {p} where still tracked."))
                }else{
                    (format!("The {k} borrow of {p} ends here."),
                     format!("End the {k} borrow of {p}."))
                }
            }
        }
        End{loan,link:Some(EndLink::Unused{holder,..}),..}=>{
            let k=noun(loan.kind);
            let p=&loan.source.name;
            let h=&holder.name;
            (format!("The {k} borrow of {p} ends with the reference stored in {h} unused."),
                format!("End {k} borrow of {p} with {h} unused."))
        }
        End{loan,link:Some(EndLink::Unwind{..}),..}=>{
            let k=noun(loan.kind);
            let p=&loan.via.as_ref().map_or(&loan.source,|v|&v.base).name;
            let action=if loan.via.is_some(){"reborrow"}else{"borrow"};
            (format!("If this call unwinds, the {k} {action} of {p} ends."),
                format!("On unwind, end the {k} {action} of {p}."))
        }
        End{link:Some(EndLink::Repointed{base}),..}=>{
            let q=&base.name;
            (format!("Reassigning {q} ends tracking of this loan through the old reference. The reborrow’s inferred lifetime continues."),
             format!("Stop tracking this loan through the old {q}. The reborrow’s lifetime continues."))
        }
        End{link:Some(EndLink::Retired{base,..}),..}=>{
            let q=&base.name;
            (format!("Rust stops tracking this loan through {q} when its storage ends. The reborrow’s inferred lifetime continues."),
             format!("End loan tracking through {q}. The reborrow’s lifetime continues."))
        }
        End{loan:Loan{via:Some(via),..},possible,..}=>{
            let name=&via.base.name;
            if possible.is_some(){
                (format!("On paths that reborrowed {name} through the temporary, that shared reborrow ends here."),
                 format!("End the temporary’s shared reborrow of {name} where present."))
            }else{
                (format!("The shared reborrow of {name} through the temporary ends here."),
                 format!("End the temporary’s shared reborrow of {name}."))
            }
        }
        End{loan:Loan{index:None,source,..},possible:Some(_),..}=>(
            format!("Where present, the shared borrow of {} ends here.",source.name),
            format!("End the shared borrow of {} where present.",source.name)),
        End{loan,possible:Some(_),..}=>{
            let k=noun(loan.kind);
            let p=&loan.source.name;
            let holder=loan.receiver.as_ref().map_or(String::new(),|r|format!(" created for {}",r.name));
            (format!("The checker stops tracking a possible {k} borrow of {p}{holder} here."),
                format!("End possible {k} borrow of {p}{holder}."))
        }
        End{loan,guard_end:Some(g),..}=>{
            let guard=if g.guard.exclusive{"RefMut"}else{"Ref"};
            let k=noun(loan.kind);
            let p=&loan.source.name;
            (format!("The {k} borrow of {p} ends when Rust drops the {guard} guard."),
             format!("End {k} borrow of {p} at the {guard} drop."))
        }
        End{link:Some(EndLink::Shared{input,prepared:Some(arg),..}),loan,secondary:Some(_),..}=>{
            let from=&input.source.name;
            let via=&loan.source.name;
            let goal=format!("argument {} of {}",arg.argument,arg.callee);
            (format!("Both shared reborrows of {via} ({from}) used to prepare {goal} end here."),
             format!("End both shared reborrows of {via} ({from}) for {goal}."))
        }
        End{link:Some(EndLink::Shared{input,prepared:Some(arg),..}),loan,..}=>{
            let from=&input.source.name;
            let via=&loan.source.name;
            let goal=format!("argument {} of {}",arg.argument,arg.callee);
            (format!("The shared reborrow of {via} ({from}) used to prepare {goal} ends here."),
             format!("End shared reborrow of {via} ({from}) for {goal}."))
        }
        End{link:Some(EndLink::Shared{input,..}),loan,..}=>{
            let from=&input.source.name;
            let via=&loan.source.name;
            let for_whom=loan.receiver.as_ref().map_or(String::new(),|r|format!(" for {}",r.name));
            (format!("The shared reborrow of {via} (the value in {from}){for_whom} ends here."),
             format!("End shared reborrow of {via} ({from}){for_whom}."))
        }
        End{loan,secondary:Some(SecondaryEnd{prepared:Some(arg),..}),..}=>{
            let p=&loan.source.name;
            let goal=format!("argument {} of {}",arg.argument,arg.callee);
            (format!("The shared borrow of {p} and its reborrow used to prepare {goal} end here."),
             format!("End shared borrow of {p} and its reborrow for {goal}."))
        }
        End{loan,returning,purpose,secondary,operand,..}=>{
            let k=noun(loan.kind);
            let p=&loan.source.name;
            let which=if let Some(v)=purpose {format!(" used for {}",v.recipient.name)}
                else if let Some(arg)=operand{match arg{
                    EndOperand::Reborrow(input)=>format!(" used for parameter {} of {}",input.argument,input.callee),
                    EndOperand::Component{dest,..}=>format!(" for {}",dest.name),
                    EndOperand::Formatting(_)=>" for formatting".to_owned(),
                    EndOperand::Parameter(i)=>format!(" for parameter {i}"),
                }}
                else {loan.receiver.as_ref().map_or(String::new(),|r|format!(" created for {}",r.name))};
            let (when,brief)=match returning{
                Some(CallEnd::Named(call))=>(format!("when {call} returns"),format!(" on return from {call}")),
                Some(CallEnd::InMacro(mac))=>(format!("when the call in {mac}! returns"),format!(" on return in {mac}!")),
                Some(CallEnd::Anonymous)=>("when the call returns".into()," on return".into()),
                None if matches!(proof.domain().witness, MarkWitness::Union(_))=>("here on both paths".into()," on both paths".into()),
                None=>("here".into(),String::new()),
            };
            let long = prefix(proof).is_some_and(|s|
                format!("{s}The {k} borrow of {p}{which} ends {when}.").split_whitespace().count()>25);
            if let Some(holder)=loan.receiver.as_ref().filter(|_|long && purpose.is_none() && operand.is_none() && secondary.is_none()) {
                let when=match returning{
                    Some(CallEnd::InMacro(mac))=>format!("on return in {mac}!"),
                    _=>when
                };
                let h=&holder.name;
                if prefix(proof).is_some_and(|s|format!("{s}The {k} borrow of {p} for {h} ends {when}.").split_whitespace().count()>25){
                    return (format!("The {k} borrow created for {h} ends {when}."),
                        format!("End the {k} borrow made for {h}{brief}."))
                }
                return (format!("The {k} borrow of {p} for {h} ends {when}."),
                    format!("End {k} borrow of {p} for {h}{brief}."))
            }
            if secondary.is_some(){
                let goal=if matches!(operand,Some(EndOperand::Component{..})){which}else{String::new()};
                if !goal.is_empty() && matches!(returning,Some(CallEnd::InMacro(_))){
                    return (format!("The shared borrow of {p} and its shared reborrow{goal} end{brief}."),
                      format!("End shared borrow of {p} and its shared reborrow{goal}{brief}."))
                }
                (format!("The shared borrow of {p} and its shared reborrow{goal} end {when}."),
                 format!("End shared borrow of {p} and its shared reborrow{goal}{brief}."))
            }else{
                (format!("The {k} borrow of {p}{which} ends {when}."),format!("End {k} borrow of {p}{which}{brief}."))
            }
        }
        CallerBoundary{holder,boundary,..} if proof.last_read.is_some()=>{
            let name=&holder.name;
            match boundary{
                Boundary::Alias{alias,..}=>(
                    format!("This is the last direct use of {}, and the function no longer needs {name} directly.",alias.name),
                    format!("Last direct use of {}, no further use of {name} itself.",alias.name)),
                Boundary::Staged{callee,..}=>(
                    format!("The copy passed to {callee} is the last direct use of {name}."),
                    format!("Last direct use of {name} for {callee}.")),
                Boundary::Reborrow{..}=>(
                    format!("This reborrow is the last direct use of parameter {name}."),
                    format!("Last direct use of {name} for this reborrow.")),
                Boundary::BorrowSlot{..}=>(
                    format!("Borrowing the reference slot is the last direct use of parameter {name}."),
                    format!("Last direct use of {name} for this borrow.")),
                _=>unreachable!("only a paired final read"),
            }
        }
        CallerBoundary{holder,boundary,..}=>{
            let h=&holder.name;
            match boundary {
                Boundary::Unwind{..}=>(
                    format!("If this call unwinds, cleanup needs no further direct use of {h}."),
                    format!("On unwind, no further direct use of {h}.")),
                Boundary::Slot{unwind:true,..}=>(
                    format!("If this call unwinds, cleanup needs no direct read of parameter {h}."),
                    format!("On unwind, no direct read of {h} remains.")),
                Boundary::Slot{..}=>(
                    format!("This function needs no further direct read of the current reference in {h}."),
                    format!("No more direct reads of the current reference in {h}.")),
                Boundary::Reassigned{..}=>(
                    format!("The local need for the incoming reference ends here. Parameter {h} already holds its replacement."),
                    format!("Finish using the incoming reference. {h} has been reassigned.")),
                Boundary::Demand{..}=>(
                    format!("This function needs no more direct uses of the reference originally passed as {h}."),
                    format!("No more direct uses of the incoming reference in {h}.")),
                Boundary::Carried{via,region,..}=>{
                    let q=&via.name;
                    if via.id==holder.id {
                        (format!("The function needs no further direct use of the reference originally passed as {h}."),
                         format!("Finish direct uses of the incoming reference in {h}."))
                    }else if region.is_some(){
                        (format!("This reborrow through {q} ends here, with no further direct use of the incoming reference in {h}."),
                         format!("End this reborrow through {q} (no more direct uses of the incoming {h})."))
                    }else{
                        (format!("After this use through {q}, the function needs no further direct use of the incoming reference in {h}."),
                         format!("Finish using the incoming {h} directly by this use of {q}."))
                    }
                }
                Boundary::ThroughTry(_)=>(
                    format!("This is the last direct use of parameter {h}, whose reborrow ends here if ? fails and continues on success."),
                    format!("Last direct use of {h} (reborrow ends on ? failure and continues on success).")),
                Boundary::Direct=>(
                    format!("This is the last direct use of the caller’s reference in {h}."),
                    format!("Last direct use of parameter {h}.")),
                Boundary::Leg=>(
                    format!("No further direct use of the reference parameter {h} is needed."),
                    format!("No further direct use of {h}.")),
                Boundary::Both=>(
                    format!("By the end of either branch, this function has finished using parameter {h} directly."),
                    format!("Direct uses of {h} stop on both branches.")),
                Boundary::UnusedReturn{..}=>(
                    format!("The function returns without using the incoming reference in {h}."),
                    format!("Return without using the reference in {h}.")),
                Boundary::Unused=>(
                    format!("This function returns without using the caller’s reference in {h}."),
                    format!("Leave {h} unused.")),
                Boundary::Alias{alias,..}=>(
                    format!("This function needs no further direct use of {h} or {}.",alias.name),
                    format!("No more direct uses of {h} or {}.",alias.name)),
                Boundary::Staged{callee,..}=>(
                    format!("By the time {callee} returns, this function has finished using {h} directly."),
                    format!("No more direct uses of {h} after {callee}.")),
                Boundary::BorrowSlot{..}=>(
                    format!("This function stops using parameter {h} directly by the end of this borrow."),
                    format!("No more direct uses of {h} after this borrow.")),
                Boundary::Reborrow{..}=>(
                    format!("This function needs no further direct use of parameter {h} after this reborrow."),
                    format!("No further direct use of {h} after this reborrow.")),
            }
        }
        LastUse{holder,..}=>(
            format!("This is the last direct use of the reference in {}.",holder.name),
            format!("Last direct use of {}.",holder.name)),
        Store{dest,origin:Some(StoreOrigin::Element{literal:true,..}),..}=>(
            format!("{} now holds a copyable value from a constant.",dest.name),
            format!("Set {} from a copyable constant.",dest.name)),
        Store{dest,stored:Some(s),origin,..}=>{
            let here=&dest.name;
            let item=match origin{
                Some(StoreOrigin::StringAgain{assignment:Reassignment::Replaced{..},..})=>"the replacement String",
                Some(StoreOrigin::StringAgain{assignment:Reassignment::Restored{..},..})=>"a new String",
                Some(StoreOrigin::OwnedString|StoreOrigin::Member{string:true,..}|StoreOrigin::Element{string:true,..})=>"a String",
                _=>match dest.ty{ Category::Value=>"a value",Category::SharedRef=>"a shared reference",Category::MutRef=>"a mutable reference" }
            };
            match &s.source{
                Supply::Shared{through}=>(
                    format!("{here} now holds a shared reborrow through {}.",through.name),
                    format!("Store a shared reborrow through {} in {here}.",through.name)),
                Supply::Selection(proof)=>{
                    let by=match proof.operation{ProjectionCall::Index=>"indexing",ProjectionCall::Deref=>"dereferencing"};
                    (format!("{here} now holds a copy of the value selected by {by} {}.",proof.input.name),
                     format!("Initialize {here} with a copy from {by} {}.",proof.input.name))
                }
                Supply::Payload{variant,callee,question,iterator,..}=>{
                    let from=if *question{"the success payload of ?".to_owned()}else if *iterator{"the iterator’s next item".to_owned()}
                        else{format!("the {variant} payload of {callee}’s result")};
                    let supplied=match (dest.ty,&s.mode){
                        (Category::SharedRef,_)=>"the shared reference copied",
                        (Category::MutRef,_)=>"the mutable reference moved",
                        (_,Pass::Move)=>"the value moved",
                        _=>"a copy"
                    };
                    (format!("{here} now holds {supplied} from {from}."),format!("Store {supplied} from {from} in {here}."))
                }
                Supply::Produced{callee,..}=>{
                    let verb=if item.ends_with("String"){"owns"}else{"holds"};
                    if matches!(origin,Some(StoreOrigin::StringAgain{assignment:Reassignment::Restored{..},..})){
                        (format!("{here} owns a String from {callee} again after the move."),format!("Reinitialize {here} with a String from {callee}."))
                    }else{
                        let label=match s.mode{Pass::Move=>"moved",Pass::Copy=>"copied",Pass::ByValue=>"received"};
                        (format!("{here} now {verb} {item} {label} from {callee}’s result."),format!("Store {item} from {callee} in {here} ({label})."))
                    }
                }
                Supply::Binding(from)=>{
                    let source=&from.name;
                    match s.mode{
                        Pass::Copy|Pass::ByValue=>{
                            let what=match dest.ty{Category::SharedRef=>"the shared reference in ",_=>""};
                            (format!("{here} now holds a copy of {what}{source}."),format!("Initialize {here} with a copy of {what}{source}."))
                        }
                        Pass::Move=>(format!("{here} now holds {item} moved from {source}."),format!("Store {item} moved from {source} in {here}.")),
                    }
                }
            }
        }
        Store{dest,origin:Some(StoreOrigin::Aggregate{form,arity,constants,record_copy}),..}=>{
            let d=&dest.name;
            let suffix=if *arity==1 {""} else {"s"};
            let (form,member)=match form{
                Construction::Array=>("an array".into(),"element"),
                Construction::Tuple=>("a tuple".into(),"field"),
                Construction::Struct(name)=>{
                    let qualifier=match record_copy{Some(true)=>"Copy ",Some(false)=>"non-Copy ",None=>""};
                    (format!("a {qualifier}struct of type {name}"),"field")
                },
                Construction::Variant{name,..}=>(format!("the {name} variant"),"field"),
            };
            let inputs=if *constants {
                if *arity==1 {" initialized from a copyable constant"} else {" initialized from copyable constants"}
            }else{""};
            let brief=if *constants{format!("Build {form} in {d} from {arity} copyable constant{suffix}.")}
                else{format!("Build {form} in {d} ({arity} {member}{suffix}).")};
            (format!("{d} now holds {form} with {arity} {member}{suffix}{inputs}."),brief)
        }
        Store{dest,origin:Some(StoreOrigin::ReturnedAdt{type_name,copy,no_lifetimes,no_deref_mut,..}),..}=>{
            let mode=if *copy{"Copy"}else{"non-Copy"};
            let life=if *no_lifetimes{" with no lifetime arguments"}else{""};
            let restriction=if *no_deref_mut{format!(" {type_name} lacks DerefMut, so you can’t assign through it.")}else{String::new()};
            let brief=if *no_deref_mut{" No assignment through it."}else{""};
            (format!("{} now holds a {mode} value of type {type_name}{life}.{restriction}",dest.name),
             format!("Store a {mode} {type_name}{life} in {}.{brief}",dest.name))
        }
        Store{dest,origin:Some(StoreOrigin::Update{binding}),..}=>(
            format!("This assignment changes {} and requires mut on {binding}.",dest.name),
            format!("Update {} (requires mut on {binding}).",dest.name)),
        Store{dest,origin:Some(StoreOrigin::StaticStr),..}=>(
            format!("{} now holds a shared reference to text in static storage.",dest.name),
            format!("Store a static string slice in {}.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::NamedConstant{item}),..}=>(
            format!("{} now holds the copyable value of the constant {item}.",dest.name),
            format!("Set {} from constant {item}.",dest.name)),
        Output{source,dest,mode,operation, ..}=>{
            let name=&source.name;
            let what=match mode{
                Pass::Move=>format!("ownership of {name}"),
                Pass::Copy=>format!("a copy of {name}"),
                Pass::ByValue=>format!("the value of {name}"),
            };
            if let Some(op)=operation{
                let part=match dest.components.as_slice(){
                    [Component::Variant{variant_name,arity:1,..}]=>format!(" inside {variant_name}"),
                    []=>String::new(),
                    _=>format!(" in {}",dest.name),
                };
                (format!("The caller gets the {op}{part}, computed with a copy of {name}."),
                    format!("Return the {op}{part} using a copy of {name}."))
            }else if dest.components.is_empty(){
                (format!("The caller receives {what} on return."),format!("Give the caller {what}."))
            }else{
                (format!("The caller receives {what} in {}.",dest.name),format!("Return {what} in {}.",dest.name))
            }
        }
        StaticCopy{item,dest,..}=>(
            format!("Copying the {} into {} leaves the static {item} intact.",what(dest.ty),dest.name),
            format!("Copy into {} without moving out of static {item}.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::StaticRead{item,..}),..}=>(
            format!("{} now holds a copy of the {} in the static {item}.",dest.name,what(dest.ty)),
            format!("Set {} from a copy of static {item}.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::Closure),..}=>(
            format!("{} now holds a closure.",dest.name),
            format!("Store a closure in {}.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::Scalar|StoreOrigin::Member{constant:true,..}),..}=>(
            format!("{} now holds a copyable value from a constant.",dest.name),
            format!("Set {} from a copyable constant.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::StringAgain{assignment:Reassignment::Replaced{..},..}),..}=>(
            format!("{} now owns the replacement String.",dest.name),
            format!("Store the replacement String in {}.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::StringAgain{assignment:Reassignment::Restored{..},..}),..}=>(
            format!("{} owns a String again after the move.",dest.name),
            format!("Reinitialize {} with a String.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::OwnedString|StoreOrigin::Member{string:true,..}),..}=>(
            format!("{} now owns a String.",dest.name),
            format!("Store a String in {}.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::Member{copy:true,..}),..} if dest.ty==Category::Value=>(
            format!("{} now holds a copyable value.",dest.name),
            format!("Initialize {} with a copyable value.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::Formatted{..}),..}=>(
            format!("{} now holds the string that format! creates.",dest.name),
            format!("Store the format! result in {}.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::Vector{list:Some(list),..}),..}=>{
            let n=list.arity;
            let (elements,constants)=if n==1{("element","a copyable constant")}else{("elements","copyable constants")};
            (format!("{} gets a vector from vec! with {n} {elements} initialized from {constants}.",dest.name),
                format!("Store the vec! result in {} ({n} {elements} from {constants}).",dest.name))
        }
        Store{dest,origin:Some(StoreOrigin::Vector{..}),..}=>(
            format!("{} now holds the vector that vec! creates.",dest.name),
            format!("Store the vec! result in {}.",dest.name)),
        Store{iterator:true,..}=>(
            "Rust initializes this iterator.".into(),"Initialize this iterator.".into()),
        Store{dest,..}=>(
            format!("{} now holds a {}.",dest.name,what(dest.ty)),
            format!("Store a {} in {}.",what(dest.ty),dest.name)),
        WriteThrough{closure:Some((_,name)),..}=>(
            format!("The FnMut closure writes to {name} through its captured mutable reference."),
            format!("Write to {name} through the FnMut closure’s mutable capture.")),
        WriteThrough{dest,..}=>(
            format!("This assignment writes a new {} to {}.",what(dest.ty),dest.name),
            format!("Write to {}.",dest.name)),
        Drop{place,decision:DropDecision::Inside{frame,..},..}=>(
            format!("Inside {frame}, Rust drops {} here.",place.name),
            format!("Drop {} inside {frame}.",place.name)),
        Drop{place,decision:DropDecision::Runtime{how,..},..}=>{
            let p=&place.name;
            match how{
                Lowering::Member{owner}=>(format!("Rust drops {p} as part of {}.",owner.name),format!("Drop {p} with {}.",owner.name)),
                Lowering::Whole=>(format!("Rust drops {p} here."),format!("Drop {p}.")),
                Lowering::Flag=>(format!("Rust checks a drop flag before dropping {p}."),format!("Drop {p} if its flag is set.")),
                Lowering::Discriminant=>(format!("Whether Rust drops {p} here depends on its variant."),format!("Check the variant before dropping {p}.")),
                Lowering::Parts=>(format!("Rust drops the remaining initialized parts of {p} separately."),format!("Drop the initialized parts of {p}.")),
                Lowering::ConditionalParts=>(format!("Rust checks which parts of {p} still need dropping."),format!("Check which parts of {p} to drop.")),
                Lowering::Allocation=>(format!("Rust runs the Box destructor for {p} here."),format!("Run the Box destructor for {p}.")),
                Lowering::ConditionalAllocation=>(format!("Rust checks a drop flag before running the Box destructor for {p}."),format!("Drop the Box in {p} if its flag is set.")),
            }
        }
        Drop{place,decision:DropDecision::Variant{..},flag:false,..}=>(
            format!("Rust checks the variant of {} to decide what to drop.",place.name),
            format!("Check the variant of {} before dropping.",place.name)),
        Drop{place,decision:DropDecision::Variant{..},flag:true,..}=>(
            format!("Rust drops {} only if its drop flag is set.",place.name),
            format!("Drop {} if its flag is set.",place.name)),
        Drop{place,flag,..} if *flag=>(
            format!("Rust checks a drop flag and drops {} only if it still holds a value.",place.name),
            format!("Drop {} if initialized.",place.name)),
        Drop{place,decision:DropDecision::BoxDestructor,..}=>(
            format!("Rust runs the Box destructor for {} here.",place.name),
            format!("Run the Box destructor for {}.",place.name)),
        Drop{place,decision:DropDecision::Replacement{..},..}=>(
            format!("Rust drops the old value in {} before replacing it.",place.name),
            format!("Drop the old value in {}.",place.name)),
        Drop{place,decision:DropDecision::Unwind{..},..}=>(
            format!("Rust drops {} during cleanup.",place.name),
            format!("Drop {}.",place.name)),
        Drop{place,decision:DropDecision::Fields{..},..}=>(
            format!("Rust drops the initialized fields of {} separately.",place.name),
            format!("Drop initialized fields of {}.",place.name)),
        Drop{place,decision:DropDecision::ConditionalFields{..},..}=>(
            format!("Rust checks a drop flag to drop only the initialized parts of {}.",place.name),
            format!("Drop only the initialized parts of {}.",place.name)),
        Drop{decision:DropDecision::Partial{parts},temporary:true,..}=>(
            format!("Rust skips {} and drops the remaining initialized fields.",parts.skipped.name),
            format!("Drop initialized fields, skipping {}.",parts.skipped.name)),
        Drop{place,decision:DropDecision::Partial{parts},..}=>(
            format!("Rust drops the initialized fields of {} and skips uninitialized {}.",place.name,parts.skipped.name),
            format!("Drop initialized fields of {}, skipping {}.",place.name,parts.skipped.name)),
        Drop{decision:DropDecision::Guard{guard:g},..}=>{
            let kind=if g.exclusive{"RefMut"}else{"Ref"};
            (format!("Rust drops the temporary {kind} guard here."),format!("Drop the {kind} guard."))
        }
        Drop{decision:DropDecision::Alongside{other,call,assertion,index,..},..}=>{
            let which=if let Some(mac)=assertion{
                let side=if *index==1{"left"}else{"right"};
                format!("the temporary used as the {side} operand of {mac}!")
            }else if let Some(name)=call{
                format!("the temporary lent to parameter {index} of {name}")
            }else{
                format!("the temporary borrowed alongside {}",other.name)
            };
            (format!("Rust drops {which}."),format!("Drop {which}."))
        }
        Drop{place,temporary:true,..}=>(
            format!("Rust drops {} here.",place.name),format!("Drop {}.",place.name)),
        Drop{place,..}=>(
            format!("Rust drops the value in {} here.",place.name),
            format!("Drop {}.",place.name)),
        StorageEnd{place}=>(
            format!("Storage for {} ends here.",place.name),
            format!("End storage for {}.",place.name)),
        Access{place,access,..}=>{
            let p=&place.name;
            match access {
                super::Access::Refilled{part,partial}=>{
                    let needed=part.as_ref().map_or(p.as_str(),|q|q.name.as_str());
                    if *partial {
                        (format!("Part of {p} may have been moved out. You can’t use {p} as a whole until {needed} is definitely initialized again."),
                         format!("Partial move. Reading all of {p} requires reinitializing {needed}."))
                    }else{
                        (format!("{p} may have been moved out. You can’t read it until it’s definitely initialized again."),
                         format!("Possible move of {p}. Reads require definite initialization."))
                    }
                }
                super::Access::UntilDead=>(
                    format!("{p} may have been moved out. You can’t read this binding again before its storage ends."),
                    format!("Possible move of {p}. No further read of this binding.")),
                super::Access::ReferenceSlot=>{
                    let kind=if place.ty==Category::MutRef{"a mutable"}else{"an immutable"};
                    (format!("{p} holds {kind} reference. Reading through it requires a live borrow."),format!("{p} holds {kind} reference."))
                }
                super::Access::Moved{possible:true}=>(
                    format!("{p} may have been moved out, so Rust can’t prove it is initialized. You can’t read it here."),
                    format!("Possible move. No read of {p} without definite initialization.")),
                super::Access::Moved{possible:false}=>(
                    format!("{p} was moved out, so you can’t read it here."),
                    format!("{p} moved, no read here.")),
                super::Access::BoxContents{possible}=>{
                    let verb=if *possible{"may have been"}else{"were"};
                    (format!("The contents of {p} {verb} moved out. You can’t read {p}, but it still owns its allocation."),
                     format!("Contents {verb} moved out of {p}. No whole use. Allocation still owned."))
                }
                super::Access::PartMoved{missing,readable}=>{
                    let tail=readable.as_ref().map_or(String::new(),|r|format!(" You can still read {}.",r.name));
                    let short=readable.as_ref().map_or(String::new(),|r|format!(" {} readable.",r.name));
                    let part=missing.as_ref().map_or_else(||format!("Part of {p}"),|m|m.name.clone());
                    (format!("{part} may have been moved out. You can’t use {p} as a whole.{tail}"),
                    if missing.is_some(){format!("Possible move of {part}. No whole use of {p}.{short}")}else{format!("Possible partial move. No whole use of {p}.{short}")})
                }
                super::Access::Partial{missing:part,readable:Some(other)}=>(
                    format!("{} is uninitialized, so you can’t use {p} as a whole, but you can still read {}.",part.name,other.name),
                    format!("{} missing, {} readable.",part.name,other.name)),
                super::Access::Partial{missing:part,readable:None}=>(
                    format!("{} is uninitialized, so you can’t use {p} as a whole.",part.name),
                    format!("{p} lacks a value for {}.",part.name)),
                super::Access::SharedLoan=>(
                    format!("While this shared borrow lasts, you can read {p} but cannot move it, assign to it or borrow it mutably."),
                    format!("Shared borrow of {p} permits reads, blocks moves, assignments and mutable borrows.")),
                super::Access::ExclusiveLoan=>(
                    format!("A mutable borrow prevents direct access to {p} here."),
                    format!("No direct access to {p}.")),
                super::Access::Unavailable=>(
                    format!("{p} may have no value here. Rust requires definite initialization before a read."),
                    format!("No read of {p} without definite initialization.")),
                super::Access::Read=>(
                    format!("You can read the {} in {p} here.",what(place.ty)),
                    format!("{p} is readable.")),
            }
        }
        FieldsMoved{place,..}=>(
            format!("All fields moved. Neither {} nor any of its fields can be used as a value.",place.name),
            format!("All fields moved out of {}. No value left to read.",place.name)),
        Join{place,moved:Some(parent),..} if parent.id!=place.id=>(
            format!("At the join, {} may have been moved out. You can’t read {} through it.",parent.name,place.name),
            format!("At the join, a possible move of {} prevents reading {}.",parent.name,place.name)),
        Join{place,moved:Some(_),..}=>(
            format!("At the join, {} may have been moved out. Only some incoming paths leave it initialized, so you can’t read it.",place.name),
            format!("At the join, {} isn’t initialized on every path because of a possible move.",place.name)),
        Join{place,..}=>(
            format!("At the join, only some incoming paths leave {} fully initialized, so you can’t use it as a whole.",place.name),
            format!("At the join, {} isn’t initialized on every path.",place.name)),
        HeldThrough{loan,holder,second:Some(other),..}=>(
            format!("Rust keeps {} and {} borrowed through the last direct use of {}.",loan.source.name,other.source.name,holder.name),
            format!("Keep {} and {} borrowed through {}’s last direct use.",loan.source.name,other.source.name,holder.name)),
        HeldThrough{loan,holder,..}=>(
            format!("Rust keeps {} borrowed through the last direct use of {}.",loan.source.name,holder.name),
            format!("Keep {} borrowed through {}’s last direct use.",loan.source.name,holder.name)),
        Signature{callee,input:Some(a),second:Some((_,b)),..}=>(
            format!("In {callee}’s signature, both parameters (from {} and {}) share a lifetime with the return type.",a.name,b.name),
            format!("{callee} ties both inputs (from {} and {}) to its result by lifetime.",a.name,b.name)),
        Signature{callee,argument,input,receiver,..}=>{
            let slot=if *receiver{"the receiver".to_owned()}else{format!("parameter {argument}")};
            let name=input.as_ref().map_or(String::new(),|p|format!(" (from {})",p.name));
            (format!("In {callee}’s signature, {slot}{name} shares a lifetime with the return type."),
             format!("{callee} ties {slot}{name} to its result by lifetime."))
        }
    }
}

fn handoff(d: &Delivery) -> (String, String) {
    let mut target = match &d.destination {
        Recipient::Binding { root, dest } => match dest.components.as_slice() {
            [Component::Variant {
                variant_name: outer,
                arity: 1,
                ..
            }, Component::Variant {
                variant_name: inner,
                field,
                arity,
                ..
            }] if root.local == rustc_middle::mir::RETURN_PLACE
                && root.projection.is_empty()
                && *arity > 1 =>
            {
                format!("field {field} of {inner} inside the returned {outer}")
            }
            _ => dest.name.clone(),
        },
        Recipient::Argument { callee, slot } => {
            let (mut name, parts) = match (callee.as_str(), *slot, d.components.as_slice()) {
                ("vec!", 0, parts) if matches!(d.parcel, Some(Parcel::Vector { .. })) => {
                    let Some(Parcel::Vector { index, .. }) = d.parcel else {
                        unreachable!()
                    };
                    (format!("element {index} of the new vector"), parts)
                }
                ("assert_eq!" | "assert_ne!", _, parts)
                    if matches!(d.parcel, Some(Parcel::Assertion { .. })) =>
                {
                    let Some(Parcel::Assertion { operand, .. }) = d.parcel else {
                        unreachable!()
                    };
                    let side = if operand == 0 { "left" } else { "right" };
                    (format!("{callee}’s {side} operand"), parts)
                }
                ("write!" | "writeln!", 0, parts) => (format!("the receiver in {callee}"), parts),
                ("the panic! message", 0, parts) => (callee.clone(), parts),
                ("this closure" | "this callable", 0, parts) => {
                    (format!("the call to {callee}"), parts)
                }
                ("into_iter", 0, parts) => ("the iterable".into(), parts),
                ("the ? operator", 0, parts) => (callee.clone(), parts),
                ("the vec! repetition", 0, parts) => ("the repeated value in vec!".into(), parts),
                ("the vec! repetition", 1, parts) => ("the repetition count in vec!".into(), parts),
                ("the closure's arguments" | "the invocation arguments", 1, parts)
                    if matches!(d.parcel, Some(Parcel::Invocation { .. })) =>
                {
                    let Some(Parcel::Invocation { argument, .. }) = d.parcel else {
                        unreachable!()
                    };
                    let noun = if callee == "the closure's arguments" {
                        "the closure"
                    } else {
                        "this invocation"
                    };
                    (format!("argument {} of {noun}", argument + 1), parts)
                }
                ("the closure's arguments", 1, [Component::Tuple(i), rest @ ..]) => {
                    (format!("argument {} of the closure", i + 1), rest)
                }
                ("the invocation arguments", 1, [Component::Tuple(i), rest @ ..]) => {
                    (format!("argument {} of this invocation", i + 1), rest)
                }
                ("the closure's arguments" | "the invocation arguments", 1, parts) => {
                    (callee.clone(), parts)
                }
                _ => (
                    format!("parameter {} of {callee}", slot + 1),
                    d.components.as_slice(),
                ),
            };
            for part in parts {
                name = match part {
                    Component::Field { field, .. } => format!("field {field} of {name}"),
                    Component::Array { index, .. } => format!("element {index} of {name}"),
                    Component::Tuple(index) => format!("field {index} of {name}"),
                    Component::Variant {
                        variant_name,
                        arity: 1,
                        ..
                    } => format!("the {variant_name} payload of {name}"),
                    Component::Variant {
                        variant_name,
                        field,
                        ..
                    } => format!("field {field} of the {variant_name} variant in {name}"),
                };
            }
            name
        }
    };
    let source = match &d.origin {
        ItemOrigin::Binding { place, mode } => match mode {
            Pass::Move => format!("the value moved from {}", place.name),
            Pass::Copy => format!("a copy of {}", place.name),
            Pass::ByValue => format!("the value from {}", place.name),
        },
        ItemOrigin::Borrow { kind, source, .. } => {
            let k = if *kind == LoanKind::Shared {
                "shared"
            } else {
                "mutable"
            };
            format!("a {k} reference to {}", source.name)
        }
        ItemOrigin::Projection { part, .. } => part.name.clone(),
        ItemOrigin::Call { callee, .. } => format!("the result of {callee}"),
        ItemOrigin::Constant => "a constant".to_owned(),
    };
    if let Some(Parcel::Formatting { proof }) = &d.parcel {
        return (
            format!("{}! uses {source} for formatting.", proof.mac),
            format!("Format through {source} in {}!.", proof.mac),
        );
    }
    if let Some(Parcel::Assertion { failure, .. }) = &d.parcel {
        if *failure {
            return (
                format!("Failure would use {source} for {target}."),
                format!("On failure, show {source} for {target}."),
            );
        }
        return (
            format!("This supplies {source} for {target}."),
            format!("Compare using {source} for {target}."),
        );
    }
    if matches!(d.parcel, Some(Parcel::Writer { .. })) {
        let ItemOrigin::Borrow { source, .. } = &d.origin else {
            unreachable!()
        };
        let Recipient::Argument { callee, .. } = &d.destination else {
            unreachable!()
        };
        return (
            format!(
                "This reserves a mutable borrow of {} for the {callee} call.",
                source.name
            ),
            format!("Reserve a mutable borrow of {} for {callee}.", source.name),
        );
    }
    if matches!(d.parcel, Some(Parcel::Invocation { deref: Some(_), .. })) {
        if !d.definitions.is_empty() {
            return (
                format!("This passes {source} to Deref for {target}."),
                format!("Pass {source} to Deref for {target}."),
            );
        }
        return (
            format!("This creates {source} for the deref conversion in {target}."),
            format!("Prepare {target} via Deref using {source}."),
        );
    }
    if matches!(
        d.parcel,
        Some(Parcel::Invocation {
            reservation: Some(_),
            ..
        })
    ) {
        let ItemOrigin::Borrow { source, .. } = &d.origin else {
            unreachable!()
        };
        return (
            format!(
                "This reserves a mutable reborrow of {} for {target}.",
                source.name
            ),
            format!(
                "Reserve a mutable reborrow of {} for {target}.",
                source.name
            ),
        );
    }
    if d.reborrow.is_some() {
        return (
            format!("This prepares {source} to reborrow for {target}."),
            format!("Reborrow through {source} for {target}."),
        );
    }
    if d.binding_read.is_some() {
        if d.source_side {
            return (
                format!("This supplies {source} for {target} before the let finishes."),
                format!("Prepare {source} for {target}."),
            );
        }
        if matches!(d.parcel, Some(Parcel::Carried { .. })) {
            return (
                format!("The move carries {source} into {target} before binding."),
                format!("Move {source} into {target} before binding."),
            );
        }
        if target.split_whitespace().count() + source.split_whitespace().count() >= 11 {
            return (
                format!("This prepares {source} for {target}."),
                format!("Prepare {source} for {target}."),
            );
        }
        if matches!(d.origin, ItemOrigin::Borrow { .. }) && !d.components.is_empty() {
            return (
                format!("This prepares {source} for {target}."),
                format!("Prepare {source} for {target}."),
            );
        }
        return (
            format!("This sets aside {source} for {target} until the let finishes."),
            format!("Initialize {target} with {source} when the let finishes."),
        );
    }
    match &d.parcel {
        Some(Parcel::Pending { .. }) => {
            return (
                format!("This prepares {source} for {target} if the assignment is reached."),
                format!("Prepare {source} for a possible assignment to {target}."),
            )
        }
        Some(Parcel::Calculation { operation, .. }) => {
            let part = if d.components.is_empty() {
                String::new()
            } else {
                format!(" in {target}")
            };
            return (
                format!("This returns the {operation}{part}, computed using {source}."),
                format!("Return the {operation}{part} using {source}."),
            );
        }
        Some(Parcel::YieldCopy) => {
            return (
                format!("This copies the yielded shared reference into {target}."),
                format!("Copy the yielded reference into {target}."),
            )
        }
        Some(Parcel::YieldLoan { kind, .. }) => {
            let k = if *kind == LoanKind::Mutable {
                "mutable"
            } else {
                "shared"
            };
            return (
                format!("This gives {target} a {k} reference to {source}."),
                format!("Make {target} a {k} reference to {source}."),
            );
        }
        Some(Parcel::Cast { target: ty, .. }) => {
            return (
                format!("This converts {source} to {ty} for {target}."),
                format!("Convert {source} to {ty} for {target}."),
            )
        }
        Some(Parcel::Constant { item }) => {
            return (
                format!("This gives {target} the value of {item}."),
                format!("Use the value of {item} for {target}."),
            )
        }
        Some(Parcel::Static {
            item, slice: false, ..
        }) if matches!(&d.destination,Recipient::Binding{root,..} if root.local==rustc_middle::mir::RETURN_PLACE)
            && d.components.is_empty()
            && matches!(&d.origin,ItemOrigin::Borrow{source,kind:LoanKind::Shared,..} if &source.name==item) =>
        {
            return (
                format!("This returns a shared reference to the static {item}."),
                format!("Return a shared reference to {item}."),
            )
        }
        Some(Parcel::Static { slice: true, .. }) => {
            return (
                format!("This returns a slice made from {source}."),
                format!("Return a slice made from {source}."),
            )
        }
        Some(Parcel::Static { .. }) if !matches!(&d.destination,Recipient::Binding{root,..} if root.local==rustc_middle::mir::RETURN_PLACE) => {
            return if d.source_side {
                (
                    format!("This prepares {source} for {target}."),
                    format!("Prepare {source} for {target}."),
                )
            } else {
                (
                    format!("This sets {target} to {source}."),
                    format!("Set {target} to {source}."),
                )
            }
        }
        Some(Parcel::Static { .. }) if d.source_side => {
            return (
                format!("This makes {source} for the caller."),
                format!("Prepare {source} for return."),
            )
        }
        Some(Parcel::Static { .. }) if d.components.is_empty() => {
            return (
                format!("This returns {source}."),
                format!("Return {source}."),
            )
        }
        Some(Parcel::Success { arrival, .. }) => {
            let action = if d.mode == Pass::Move { "move" } else { "copy" };
            if arrival.is_some() {
                return (
                    format!("This passes the prepared success value to {target}."),
                    format!("Pass the success value to {target}."),
                );
            }
            let (verb, does) = if action == "move" {
                ("Move", "moves")
            } else {
                ("Copy", "copies")
            };
            return (
                format!("This {does} the success value for {target}."),
                format!("{verb} the success value for {target}."),
            );
        }
        Some(Parcel::Vector { index, .. }) if d.source_side && d.components.is_empty() => {
            return (
                format!("This provides {source} for element {index} of the new vector."),
                format!("Use {source} for element {index} of the new vector."),
            )
        }
        Some(Parcel::Carried { by, .. }) => {
            let owner = by.as_ref().map_or("the whole value", |x| x.name.as_str());
            if matches!((&d.origin, &d.destination),
                (ItemOrigin::Binding {place,mode:Pass::Move}, Recipient::Binding{dest,..})
                if dest.id == place.id)
            {
                return (
                    format!("Moving {owner} puts the original value back in {target}."),
                    format!("Carry the original value back into {target} with {owner}."),
                );
            }
            if by.is_some()
                && source.split_whitespace().count() + owner.split_whitespace().count() > 12
            {
                return (
                    format!("The move carries {source} into {target}."),
                    format!("Carry {source} into {target} with its owner."),
                );
            }
            return (
                format!("Moving {owner} carries {source} into {target}."),
                format!("Carry {source} into {target} with {owner}."),
            );
        }
        Some(Parcel::Contents { .. }) => {
            if let ItemOrigin::Binding {
                place,
                mode: Pass::ByValue,
            } = &d.origin
            {
                return (
                    format!(
                        "This makes {target} point to {} in the temporary.",
                        place.name
                    ),
                    format!("Point {target} at {} in the temporary.", place.name),
                );
            }
            return (
                format!("The reference in {target} points to {source} in a temporary."),
                format!("Use {target} to refer to {source} in a temporary."),
            );
        }
        _ => (),
    }
    if d.extracted && (d.source_side || d.receipt) {
        if matches!(d.origin, ItemOrigin::Projection { .. }) && d.mode == Pass::Move {
            return (
                format!("This moves {source} into a temporary for {target}."),
                format!("Move {source} into a temporary for {target}."),
            );
        }
        if let (
            ItemOrigin::Binding {
                place,
                mode: Pass::Move,
            },
            true,
        ) = (&d.origin, d.definitions.is_empty())
        {
            return (
                format!(
                    "This moves {} into a temporary. The assignment to {target} uses that value.",
                    place.name
                ),
                format!("Move {} into a temporary for {target}.", place.name),
            );
        }
        return (format!("This prepares {source} in a temporary. The assignment to {target} uses that value."),
            format!("Prepare {source} in a temporary for {target}."));
    }
    if d.source_side
        && matches!(&d.destination,Recipient::Argument{slot:0,callee} if callee=="this closure" || callee=="this callable")
    {
        if let ItemOrigin::Binding {
            place,
            mode: Pass::Move,
        } = &d.origin
        {
            return (
                format!(
                    "This moves {} into a temporary for the invocation.",
                    place.name
                ),
                format!("Move {} into a temporary for the invocation.", place.name),
            );
        }
        return (
            format!("This prepares {source} for the invocation."),
            format!("Prepare {source} for the invocation."),
        );
    }
    if d.source_side
        && !d.components.is_empty()
        && matches!((&d.origin, &d.destination),
            (ItemOrigin::Binding {place,mode:Pass::Move}, Recipient::Binding{dest,..})
            if dest.id == place.id)
    {
        return (
            format!("This moves {target} out for reuse in the assignment."),
            format!("Move {target} out for reuse in the assignment."),
        );
    }
    if d.source_side || d.receipt {
        return (
            format!("This provides {source} for {target}."),
            format!("Use {source} for {target}."),
        );
    }
    if let (
        ItemOrigin::Binding {
            place,
            mode: Pass::Move,
        },
        Recipient::Binding { dest, .. },
    ) = (&d.origin, &d.destination)
    {
        if dest.id == place.id {
            return (
                format!("This restores {target} with the value moved out of it."),
                format!("Move the original value back into {target}."),
            );
        }
    }
    let verb = if matches!(d.destination, Recipient::Argument { .. }) {
        "Pass"
    } else {
        "Store"
    };
    let prep = if verb == "Pass" { "to" } else { "in" };
    let brief = format!("{verb} {source} {prep} {target}.");
    if target.starts_with("the ")
        || target.starts_with("parameter ")
        || target.starts_with("field ")
        || target.starts_with("element ")
    {
        target[..1].make_ascii_uppercase();
    }
    (format!("{target} receives {source}."), brief)
}
