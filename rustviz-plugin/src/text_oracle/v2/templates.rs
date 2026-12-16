//! Each pair is exhaustive over the proof catalog. No arbitrary text
//! argument or optional unchecked suffix. Names are checker-owned.
use super::*;

pub(super) const PATH: &str = "On this path, ";
pub(super) fn render(proof: &verify::Proven) -> (String, String) {
    let (explain, brief) = pair(proof);
    if proof.arm().is_none() {
        return (explain, brief);
    }
    // Never change the case of a user identifier.
    let qualify = |s: String, word: bool| {
        let mut text = s;
        if word {
            if let Some(first) = text.get_mut(..1) {
                first.make_ascii_lowercase();
            }
        }
        format!("{PATH}{text}")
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
        Fact::Borrow { loan, to, .. } => {
            loan.receiver.is_none()
                && !matches!(
                    to,
                    Some(Destination::Place(_) | Destination::Field { variant: None, .. })
                )
        }
        Fact::Result { .. } | Fact::Store { .. } | Fact::Parameter { .. } => false,
        Fact::Drop { .. } | Fact::Reserve { .. } | Fact::HeldThrough { .. } => false, // Rust
        _ => true,
    };
    (
        qualify(explain, lower),
        qualify(brief, !matches!(proof.fact(), Fact::Signature { .. })),
    )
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
                Destination::Invocation{..}=>"the closure call".into(),
                Destination::CapturedArgument{callee,..}=>format!("the closure passed to {callee}"),
                Destination::Call{callee,argument,..}=>format!("parameter {argument} of {callee}"),
                Destination::Capture{closure,..}=>format!("the closure in {}",closure.name),
                Destination::Field{root,field,variant}=>match variant {
                    None=>format!("{}.{field}",root.name),
                    Some(v)=>format!("field {field} of the {v} variant in {}",root.name)
                },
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
        Parameter{dest,part:None}=>(
            format!("{} receives a {} from the caller.",dest.name,what(dest.ty)),
            format!("Pass a {} into {}.",what(dest.ty),dest.name)),
        Result{callee,dest,reborrow:true}=>(
            format!("{} gets a {} by reborrowing {callee}’s result.",dest.name,what(dest.ty)),
            format!("Reborrow {callee}’s result for {}.",dest.name)),
        Result{callee,dest,reborrow:false}=>(
            format!("{} receives the value returned by {callee}.",dest.name),
            format!("Store {callee}’s result in {}.",dest.name)),
        Borrow{loan,to:Some(to),..}=>{
            let k=noun(loan.kind);
            let p=&loan.source.name;
            let target=match to{
                Destination::Invocation{..}=>return (
                    format!("The call takes a {k} reference to the closure in {p}."),
                    format!("Borrow {p} for the call ({k}).")),
                Destination::Call{callee,argument,..}=>format!("Parameter {argument} of {callee}"),
                Destination::Capture{closure,..}=>return (
                    format!("The closure in {} captures a {k} reference to {p}.",closure.name),
                    format!("Capture a {k} reference to {p} in {}.",closure.name)),
                Destination::Field{root,field,variant:None}=>format!("{}.{field}",root.name),
                Destination::Field{root,field,variant:Some(v)}=>format!("Field {field} of the {v} variant in {}",root.name),
                Destination::Place(d)=>d.name.clone(),
                _=>unreachable!(),
            };
            (format!("{target} receives a {k} reference to {p}."),format!("Borrow {p} for {target} ({k})."))
        }
        Borrow{loan,to:None,formatting:Some(fmt)}=>(
            format!("The {}! macro borrows {} by shared reference for formatting.",fmt.mac,loan.source.name),
            format!("Borrow {} for {}! (shared).",loan.source.name,fmt.mac)),
        Borrow{loan,to:None,formatting:None}=>{
            let k=noun(loan.kind);
            let p=&loan.source.name;
            if let Some(h)=&loan.receiver{
                (format!("{} receives a {k} reference to {p}.",h.name),
                 format!("Borrow {p} for {} ({k}).",h.name))
            }else{
                (format!("A {k} borrow of {p} starts here."),format!("Start {k} borrow of {p}."))
            }
        }
        Reserve{loan}=>(
            format!("Rust reserves a mutable borrow of {} before the call.",loan.source.name),
            format!("Reserve mutable borrow of {}.",loan.source.name)),
        Activate{loan}=>(
            format!("The reserved mutable borrow of {} becomes active at the call.",loan.source.name),
            format!("Activate mutable borrow of {}.",loan.source.name)),
        End{loan,returning}=>{
            let k=noun(loan.kind);
            let p=&loan.source.name;
            let which=loan.receiver.as_ref().map_or(String::new(),|r|format!(" created for {}",r.name));
            let (when,brief)=match returning{
                Some(CallEnd::Named(call))=>(format!("when {call} returns"),format!(" on return from {call}")),
                Some(CallEnd::InMacro(mac))=>(format!("when the call in {mac}! returns"),format!(" on return in {mac}!")),
                Some(CallEnd::Anonymous)=>("when the call returns".into()," on return".into()),
                None=>("here".into(),String::new()),
            };
            (format!("The {k} borrow of {p}{which} ends {when}."),format!("End {k} borrow of {p}{which}{brief}."))
        }
        LastUse{holder,..}=>(
            format!("This is the last direct use of the reference in {}.",holder.name),
            format!("Last direct use of {}.",holder.name)),
        Store{iterator:true,..}=>(
            "Rust initializes this iterator.".into(),"Initialize this iterator.".into()),
        Store{dest,..}=>(
            format!("{} now holds a {}.",dest.name,what(dest.ty)),
            format!("Store a {} in {}.",what(dest.ty),dest.name)),
        WriteThrough{dest}=>(
            format!("This assignment writes a new {} to {}.",what(dest.ty),dest.name),
            format!("Write to {}.",dest.name)),
        Drop{place,flag,..} if *flag=>(
            format!("Rust checks a drop flag and drops {} only if it still holds a value.",place.name),
            format!("Drop {} if initialized.",place.name)),
        Drop{place,temporary:true,..}=>(
            format!("Rust drops {} here.",place.name),format!("Drop {}.",place.name)),
        Drop{place,..}=>(
            format!("Rust drops the value in {} here.",place.name),
            format!("Drop {}.",place.name)),
        StorageEnd{place}=>(
            format!("Storage for {} ends here.",place.name),
            format!("End storage for {}.",place.name)),
        Access{place,access}=>{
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
