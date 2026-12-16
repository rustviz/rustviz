//! Each pair is exhaustive over the proof catalog. No arbitrary text
//! argument or optional unchecked suffix. Names are checker-owned.
use super::*;

pub(super) fn prefix(proof: &verify::Proven) -> Option<String> {
    if matches!(
        proof.fact(),
        Fact::Drop {
            decision: DropDecision::Unwind { .. },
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
    proof.arm()?;
    Some(match proof.cue() {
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
        None => "On this path, ".into(),
    })
}
pub(super) fn render(proof: &verify::Proven) -> (String, String) {
    let (explain, brief) = pair(proof);
    let Some(path) = prefix(proof) else {
        return (explain, brief);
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
        Fact::Borrow { loan, to, .. } => {
            loan.receiver.is_none() && !matches!(to, Some(Destination::Place(_)))
        }
        Fact::Result {
            via:
                ResultPath::Staged { .. } | ResultPath::Temporary | ResultPath::ForFormatting { .. },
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
        LoanKind::Mutable => "mutable",
    };
    let what = |t| match t {
        Category::Value => "value",
        Category::SharedRef => "shared reference",
        Category::MutRef => "mutable reference",
    };
    match proof.fact(){
        Move{source,to:Destination::Unspecified,..}=>(
            format!("This moves the {} out of {}.",what(source.ty),source.name),
            format!("Move out of {}.",source.name)),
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
                Destination::CapturedArgument{callee,..}=>format!("the closure passed to {callee}"),
                Destination::Call{callee,argument,..}=>format!("parameter {argument} of {callee}"),
                Destination::Capture{closure,..}=>format!("the closure in {}",closure.name),
                Destination::Place(p)=>p.name.clone(),
                Destination::Return=>"the return value".into(),
            };
            let prefix=if source.ty==Category::MutRef{"mutable reference "}else{""};
            (format!("{subject} {verb} to {target}."),format!("{imperative} {prefix}{from} to {target}."))
        }
        Parameter{dest,part:Some(field)}=>{
            let p=if field.indirect{"behind"}else{"of"};
            let arg=format!("field {} {p} argument {}",field.field,field.arg);
            let action=if field.borrowed{format!("a {} to ",what(dest.ty))}else{String::new()};
            (format!("{} receives {action}{arg} from the caller.",dest.name),
                format!("Bind {} from the caller’s {arg}.",dest.name))
        }
        Parameter{dest,part:None} if dest.name.starts_with("parameter ")=>(
            format!("The caller passes a {} as {}.",what(dest.ty),dest.name),
            format!("Pass a {} as {}.",what(dest.ty),dest.name)),
        Parameter{dest,part:None}=>(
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
        Relay{mode,callee,receiver,argument,..}=>{
            let target=format!("parameter {argument} of {receiver}");
            match mode{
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
            (format!("{target} receives a {k} reference to {p}."),format!("Borrow {p} for {target} ({k})."))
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
        Reserve{loan,slice_coercion:true}=>(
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
            (format!("From here, the function needs {h} {b} and has no direct use for it {a}."),
             format!("Direct use of {h} {b}, none {a}."))
        }
        End{loan,..} if proof.both.is_some()=>(
            format!("The mutable borrow of {} ends when the method returns.",loan.source.name),
            format!("End mutable borrow of {} on method return.",loan.source.name)),
        Activate{loan,method:Some(m)}=>{
            let call=if let Some(n)=m.constant {format!("{}({n})",m.method)}else{m.method.clone()};
            (format!("The reserved mutable borrow of {} becomes active at the call to {call}.",loan.source.name),
             format!("Activate mutable borrow of {} at {call}.",loan.source.name))
        }
        Activate{loan,method:None}=>(
            format!("The reserved mutable borrow of {} becomes active at the call.",loan.source.name),
            format!("Activate mutable borrow of {}.",loan.source.name)),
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
            if secondary.is_some(){
                (format!("The shared borrow of {p} and its shared reborrow end {when}."),
                 format!("End shared borrow of {p} and its shared reborrow{brief}."))
            }else{
                (format!("The {k} borrow of {p}{which} ends {when}."),format!("End {k} borrow of {p}{which}{brief}."))
            }
        }
        CallerBoundary{holder,boundary,..}=>{
            let h=&holder.name;
            match boundary {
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
        Store{dest,origin:Some(StoreOrigin::Aggregate{form,arity,constants}),..}=>{
            let d=&dest.name;
            let suffix=if *arity==1 {""} else {"s"};
            let (form,member)=match form{
                Construction::Array=>("an array".into(),"element"),
                Construction::Tuple=>("a tuple".into(),"field"),
                Construction::Struct(name)=>(format!("a struct of type {name}"),"field"),
                Construction::Variant{name,..}=>(format!("the {name} variant"),"field"),
            };
            let inputs=if *constants {
                if *arity==1 {" initialized from a copyable constant"} else {" initialized from copyable constants"}
            }else{""};
            let brief=if *constants{format!("Build {form} in {d} from {arity} copyable constant{suffix}.")}
                else{format!("Build {form} in {d} ({arity} {member}{suffix}).")};
            (format!("{d} now holds {form} with {arity} {member}{suffix}{inputs}."),brief)
        }
        Store{dest,origin:Some(StoreOrigin::NamedConstant{item}),..}=>(
            format!("{} now holds the copyable value of the constant {item}.",dest.name),
            format!("Set {} from constant {item}.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::StaticRead{item,..}),..}=>(
            format!("{} now holds a copy of the {} in the static {item}.",dest.name,what(dest.ty)),
            format!("Set {} from a copy of static {item}.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::Closure),..}=>(
            format!("{} now holds a closure.",dest.name),
            format!("Store a closure in {}.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::Scalar|StoreOrigin::Member{constant:true,..}),..}=>(
            format!("{} now holds a copyable value from a constant.",dest.name),
            format!("Set {} from a copyable constant.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::StringAgain{assignment:Reassignment::Replaced{..}}),..}=>(
            format!("{} now owns the replacement String.",dest.name),
            format!("Store the replacement String in {}.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::StringAgain{assignment:Reassignment::Restored{..}}),..}=>(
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
        WriteThrough{dest}=>(
            format!("This assignment writes a new {} to {}.",what(dest.ty),dest.name),
            format!("Write to {}.",dest.name)),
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
                super::Access::Partial{missing:part,readable:Some(other)}=>(
                    format!("{} is uninitialized, so you can’t use {p} as a whole, but you can still read {}.",part.name,other.name),
                    format!("{} missing, {} readable.",part.name,other.name)),
                super::Access::Partial{missing:part,readable:None}=>(
                    format!("{} is uninitialized, so you can’t use {p} as a whole.",part.name),
                    format!("{p} lacks a value for {}.",part.name)),
                super::Access::SharedLoan=>(
                    format!("A shared borrow of {p} prevents replacing it here."),
                    format!("Shared borrow of {p}.")),
                super::Access::ExclusiveLoan=>(
                    format!("A mutable borrow prevents direct access to {p} here."),
                    format!("No direct access to {p}.")),
                super::Access::Unavailable=>(
                    format!("Rust can’t prove {p} is initialized here, so you can’t read it."),
                    format!("No read of {p} without definite initialization.")),
                super::Access::Read=>(
                    format!("You can read the {} in {p} here.",what(place.ty)),
                    format!("{p} is readable.")),
            }
        }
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
