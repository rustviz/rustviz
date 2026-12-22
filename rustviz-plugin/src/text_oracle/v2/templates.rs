//! Each pair is exhaustive over the proof catalog. No arbitrary text
//! argument or optional unchecked suffix. Names are checker-owned.
use super::*;
mod book_scope;
mod constructed_members;
mod matched_input;
mod pointer_input;

mod converted_argument;

mod intermediate_cut;

const IMMUTABLE:&str=immutable!("");
const IMMUTABLY:&str="immutably";
mod tracking_cut;
mod holder;

// Some labels already describe the value rather than spelling a
// Rust type. Do not introduce those a second time as a type name.
pub(super) fn held_value(t: &str) -> String {
    if t == "array" {
        "an array".into()
    } else if matches!(t, "i8" | "i16" | "i32" | "i64" | "i128" | "isize") {
        format!("an {t}")
    } else if t.starts_with("value of type ") || t.starts_with("function item ") ||
        matches!(t, "unit value" | "tuple" | "closure" | "raw pointer" |
            "function pointer" | "callable value" | "future" | "u8" | "u16" | "u32" |
            "u64" | "usize" | "u128" | "bool" | "char")
    {
        with_article(t)
    } else {
        format!("a value of type {t}")
    }
}

fn names(items:&[&str])->String {
    connect(items,"and")
}
fn connect(items:&[&str],word:&str)->String {
    match items {
        []=>String::new(),
        [one]=>one.to_string(),
        [a,b]=>format!("{a} {word} {b}"),
        [rest @ .., last]=>format!("{}, {word} {last}",rest.join(", ")),
    }
}

// Keep the owner once for parallel fields in the same variant.
fn field_list(group:&[Named],alternative:bool)->String{
    let word=if alternative{"or"}else{"and"};
    if group.len()>1{
        if let Some((_,of))=group[0].name.split_once(" field of "){
            let shared=format!(" field of {of}");
            if let Some(ordinals)=group.iter().map(|x|x.name.strip_prefix("the ")?.strip_suffix(&shared)).collect::<Option<Vec<_>>>(){
                let noun=if alternative{"field"}else{"fields"};
                return format!("the {} {noun} of {of}",connect(&ordinals,word))
            }
        }
    }
    connect(&group.iter().map(|x|x.name.as_str()).collect::<Vec<_>>(),word)
}

fn alternative_fields(groups:&[Vec<Named>],owner:&str)->String{
    let mut labels=groups.iter().map(|group|field_list(group,false)).collect::<Vec<_>>();
    let joined=if groups.iter().all(|g|g.len()==1) {
        field_list(&groups.iter().map(|g|g[0].clone()).collect::<Vec<_>>(),true)
    }else{
        connect(&labels.iter().map(String::as_str).collect::<Vec<_>>(),"or")
    };
    // With twelve words for the move and the restriction, at most
    // thirteen remain for the operands. Share the owner only when
    // all alternatives refer to variants of that very same enum.
    if joined.split_whitespace().count()<=13 || !groups.iter().flatten().all(|f|
        matches!(f.id.projection.as_slice(),[crate::facts::EndProjection::Downcast(_),crate::facts::EndProjection::Field(_)])){
        return joined
    }
    let of=format!(" of {owner}");
    let from=format!(" in {owner}");
    let n=labels.len();
    for (i,label) in labels.iter_mut().enumerate(){
        let Some(base)=label.strip_suffix(&of).or_else(||label.strip_suffix(&from)) else{return joined};
        if i+1<n{
            *label=if i>0 && base.ends_with(" part"){base.strip_prefix("the ").unwrap_or(base)}else{base}.to_string();
        }
    }
    connect(&labels.iter().map(String::as_str).collect::<Vec<_>>(),"or")
}

// A subslice can move dozens of individually proven array elements.
// Compress only an unbroken sequence of indices on one array. Keep
// holes explicit and do not turn possible moves into a joint claim.
fn consecutive_indices(a: &Named, b: &Named) -> bool {
    use crate::facts::EndProjection::ConstantIndex;
    let Some((ConstantIndex { offset, min_length, from_end: false }, path)) =
        a.id.projection.split_last() else { return false };
    let Some((ConstantIndex { offset: next, min_length: bound, from_end: false }, other)) =
        b.id.projection.split_last() else { return false };
    a.id.local == b.id.local && path == other && bound == min_length &&
        next < bound && offset.checked_add(1) == Some(*next)
}

fn moved_fields(fields:&[Named], possible:bool, short:bool)->String{
    if !possible && fields.len() > 12 {
        let mut groups = Vec::new();
        for run in fields.chunk_by(consecutive_indices) {
            if let [first, _, _, .., last] = run {
                groups.push(format!("{} through {}", first.name, last.name));
            } else {
                groups.extend(run.iter().map(|elem| elem.name.clone()));
            }
        }
        if groups.len() < fields.len() {
            let list = connect(&groups.iter().map(String::as_str).collect::<Vec<_>>(), "and");
            let verb = if short { "" } else { "were " };
            return format!("{list} {verb}moved out.");
        }
    }
    let mut sentences=Vec::new();
    let mut remaining=fields;
    while !remaining.is_empty(){
        let mut n=remaining.len().min(12);
        let list=loop{
            let group=&remaining[..n];
            let list=field_list(group,false);
            if n==1 || list.split_whitespace().count()<=16{break list}
            n-=1;
        };
        let verb=if possible{"may have been "}else if short{""}else if n==1{"was "}else{"were "};
        sentences.push(format!("{list} {verb}moved out."));
        remaining=&remaining[n..];
    }
    sentences.join(" ")
}

fn retained_box(proof: &verify::Proven, name: &str) -> (String, &'static str) {
    if proof.execution.nonzero_box_payload {
        (format!("You can’t read {name}, but it still owns its allocation."),
         "No whole use. Allocation still owned.")
    } else {
        (format!("You can’t read {name}, but you still own the Box."),
         "No whole use. You still own the Box.")
    }
}

fn stroke_value(proof: &verify::Proven, name: &str) -> (String, String) {
    let Some(value) = &proof.execution.stroke_value else {
        return (format!("{name} holds a value here."), format!("{name} holds a value."));
    };
    let t = &value.label;
    let text = if value.owns {
        format!("{name} owns its {t}.")
    } else {
        let article = type_article(t.trim_start_matches(['[', '(']));
        format!("{name} holds {article} {t}.")
    };
    (text.clone(), text)
}

fn type_article(name:&str)->&'static str {
    if ["unit ","User","Uni","Use","Uti"].iter().any(|s|name.starts_with(s)) {"a"}
    else if name.starts_with(['A','E','I','O','i','a']) || matches!(name,"Rc"|"RwLock"|"f32"|"f64") {"an"} else {"a"}
}
fn with_article(what:&str)->String{
    let a=if what.starts_with(IMMUTABLE){"an"}else{"a"};
    format!("{a} {what}")
}

fn ordinal(n: usize) -> String {
    let words=["first","second","third","fourth","fifth","sixth","seventh","eighth","ninth","tenth"];
    if let Some(word)=words.get(n-1) {return (*word).to_owned()}
    let suffix=match (n%100,n%10) {
        (11..=13,_)=>"th",(_,1)=>"st",(_,2)=>"nd",(_,3)=>"rd",_=>"th",
    };
    format!("{n}{suffix}")
}

pub(super) fn at_jump(path: Option<String>, line: usize, kind: &str) -> String {
    let condition = path
        .filter(|s| !matches!(s.as_str(), "On this path, " | "On each pass, "))
        .map_or(String::new(), |s| match s.strip_prefix("On each pass where ") {
            Some(test) => format!("when {test}"),
            None => format!("{}{}", &s[..1].to_ascii_lowercase(), &s[1..]),
        });
    format!("On the {kind} at L{line}, {condition}")
}

// On a shared brace the scope sentence itself can name the
// return. Preserve any further condition that identifies an arm.
fn names_return(proof: &verify::Proven) -> bool {
    matches!(proof.fact(), Fact::StorageEnd{..})
        && !proof.execution.on_exit_row
        && !proof.execution.early_exits.is_empty()
        && proof.execution.early_exits.iter().all(|s|!s.1)
        && path_prefix(proof).is_some()
}

const PARSE_FAILURE:&str="If parsing fails, ";

// Both styles keep any earlier-success guard. Only the direct failure
// has a shorter heading. The SVG records its exact range separately.
pub(super) fn brief_prefix<'a>(proof:&verify::Proven,path:&'a str)->&'a str{
    if path==PARSE_FAILURE && matches!(proof.fact(),
        Fact::Result{via:ResultPath::EarlyReturn{moves_parse_error:true,..},..}){
        "On failure, "
    }else{path}
}

fn guard_failed(line: usize) -> String {
    format!("If the guard fails on L{line}, ")
}

pub(super) fn prefix(proof: &verify::Proven) -> Option<String> {
    if proof.execution.bound_exit.is_some() { return None; }
    if let Some(test) = &proof.execution.guarded_move {
        return Some(format!("When {} is true and {} is {}, ", test.question, test.tested.name, test.value));
    }
    if question_stages(proof).is_some() { return None; }
    if proof.execution.drop_sequence.is_some() && matches!(proof.fact(),Fact::Drop{..}|Fact::StorageEnd{..}) {
        return Some("Then ".into());
    }
    if let Some(desc)=proof.execution.branch_description.as_deref() {
        use verify::BranchDescription::*;
        return Some(match desc {
            Path => "On this path, ".into(),
            ElseIf { .. } => "In the else-if branch, ".into(),
            Retest { first, next, written, subject, variant, compact } => if *compact {
                format!("In the else-if branch, when {subject} matches {variant}, ")
            } else {
                format!("When {written} on L{first} is false, {written} on L{next} is true and {subject} matches {variant}, ")
            },
            Matched { pattern, .. } => format!("In the {pattern} arm, "),
            Questions { second, success, .. } => match (*second,*success) {
                (false,false) => "When matching Some and the first ? fails, ",
                (false,true) => "When matching Some and the first ? succeeds, ",
                (true,false) => "When matching Some, the first ? succeeds and the second ? fails, ",
                (true,true) => "When matching Some and both ? operators succeed, ",
            }.into(),
            Inner { yes:true, .. } => "In the inner if branch, ".into(),
            Inner { yes:false, .. } => "In the inner else branch, ".into(),
            Guard { line,.. } => guard_failed(*line),
            GuardCall { written,.. } | BreakTest { written,.. } => format!("When {written} is true, "),
            BreakCondition { condition,.. } => format!("When {condition}, "),
        })
    }
    if let Some(d) = &proof.execution.guard_departure {
        return Some(guard_failed(d.line));
    }
    if let Some(pair) = &proof.execution.guard_exits {
        match pair.passed {
            Some(true) => return Some(match &pair.continuing {
                Some(other) => format!("If the guard succeeds and {} is false, ",other.name),
                None => "If the guard succeeds, ".into(),
            }),
            Some(false) => return Some(guard_failed(pair.line)),
            None => {
                if let Some(Cue::All(terms)) = proof.cue() {
                    let condition = |term:&(String,String,Cue)| match &term.2 {
                        Cue::Boolean{tested,value}=>Some(format!("{} is {value}",tested.name)),
                        _=>None,
                    };
                    match terms.as_slice() {
                        [_,a,b]=>return Some(format!("When {} and {}, ",condition(a)?,condition(b)?)),
                        [_,a,b,c]=>return Some(format!("When {}, {} and {}, ",condition(a)?,condition(b)?,condition(c)?)),
                        _=>()
                    }
                }
            }
        }
    }
    // The two arms at a parameter exit keep their witnesses. Each
    // style names both outcomes inside the paired sentence.
    if matches!(proof.execution.phrase,Some(Phrase::Scope(_))) {return None}
    match proof.execution.phrase.as_ref() {
        Some(Phrase::RepeatedInput(_))=>return None,
        Some(Phrase::Condition(reading)) => {
            use verify::scope_exit::Outcome::*;
            return match reading.outcome {
                Success|Finished|Resource|CopyCondition|CopyEnd|Second|LaterLine|AfterBody=>None,
                Positive if reading.condition.tests.len()>1=>Some("When the condition is true, ".into()),
                Negative if reading.condition.tests.len()>1=>{
                    let Fact::Drop{place,..}=proof.fact() else{return None};
                    Some(format!("If {} is bound and the condition is false, ",place.name))
                }
                Rejected=>{
                    let Fact::Drop{place,..}=proof.fact() else{return None};
                    Some(format!("If {} is bound and the condition is false, ",place.name))
                }
                Spent=>Some("When the condition is true, ".into()),
                FirstFailure=>Some(format!("When the first {} fails, ",reading.operand())),
                SecondFailure=>Some(format!("When the second {} fails, ",reading.operand())),
                ThirdFailure=>Some(format!("When the third {} fails, ",reading.operand())),
                LineFailure=>Some(format!("When {} on L{} fails, ",reading.operand(),reading.condition.qualified_line?)),
                Negative=>Some(format!("When {} is false, ",reading.operand())),
                Positive=>Some(format!("When {} is true, ",reading.operand())),
                Failed=>Some(format!("When {} fails, ",reading.operand())),
                End if reading.guard().is_some()=>Some("If it is false, ".into()),
                End=>Some("Then ".into()),
            }
        }
        Some(Phrase::MacroExit{part,proof:info})=>{
            use verify::scope_exit::MacroPart::*;
            let written=&info.written;
            return match part{
                PriorStore=>Some(format!("When {written} on L{} succeeds and Rust matches Some, ",info.prior?)),
                LaterExit|LaterResult=>Some(format!("When {written} on L{} returns early, ",info.line)),
                FirstResult=>Some(format!("When the first ? inside {written} fails, ")),
                NextResult=>Some(format!("When the second ? inside {written} fails, ")),
                GuardedResult=>Some(format!("When the ? inside {written} fails, ")),
                _=>None,
            }
        }
        Some(Phrase::AfterInvocation(_)) => return None,
        Some(Phrase::InInvocation(info)) => match proof.fact() {
            Fact::Drop{..}|Fact::Result{..} => return Some(format!("When {} returns early, ",info.written)),
            Fact::NoPayload{..} => return Some(format!("When {} returns early on L{}, ",info.written,info.line)),
            _=>{}
        },
        _=>{}
    }
    if let Some(n)=proof.execution.reassignment{
        let step=ordinal(n);
        let when=if matches!(proof.fact(),Fact::Drop{..}){"Before"}else{"After"};
        return Some(format!("{when} the {step} reassignment, "))
    }
    if let Some(end)=&proof.execution.end_origin {
        if let Some((test,line,value))=&end.comparison {
            return Some(format!("When ({test}) on L{line} is {value}, "))
        }
        if let (verify::end_origin::Origin::Method(method),Some(outcome))=(&end.origin,&end.outcome){
            return Some(format!("When {method} returns {}, ",outcome.choice))
        }
    }
    if proof.execution.break_values.is_some() { return Some("On either break, ".into()) }
    if let Some(step)=&proof.execution.expanded_try{
        return Some(if step.skipped.is_some() || matches!(proof.fact(),Fact::Relay{..}){
            format!("In the {}! macro, ",step.mac)
        }else{
            format!("If {} returns None in the {}! macro, ",step.function,step.mac)
        });
    }
    // The selected transfer has a path. Its substituted type and the
    // Copy trait query do not. Keep the original arm in the certificate
    // so replay can still require the exact same transfer.
    if matches!(proof.fact(),Fact::CopyBehavior{..}|Fact::ReferenceType{..}){return None}
    if matches!(proof.execution.phrase,Some(Phrase::CommonScope|Phrase::CommonEmpty|Phrase::GuardLoan{..}|Phrase::GuardExits|
        Phrase::EitherScope|Phrase::ScopeAfterQuestion{..}|Phrase::EitherOutcome|Phrase::SharedPattern{..}|Phrase::FirstMatch{..}|Phrase::FirstMatchEnd|
        Phrase::TrueMove|Phrase::FalseMove|Phrase::Unavailable|Phrase::EitherMove)){return None}
    let path=match proof.execution.binding_case{
        Some(true)=>Some("After initialization, ".to_owned()),
        Some(false)=>Some("On paths without initialization, ".to_owned()),
        None=>path_prefix(proof),
    };
    let path=if !proof.execution.early_exits.is_empty() &&
        (!proof.execution.on_exit_row || path.is_none()){
        let sites=&proof.execution.early_exits;
        let nums=sites.iter().map(|&(line,_,_)|line).collect::<BTreeSet<_>>()
            .iter().map(|n|format!("L{n}")).collect::<Vec<_>>();
        let lines=match nums.as_slice(){
            [one]=>one.clone(),
            [a,b]=>format!("{a} or {b}"),
            [rest @ .., last]=>format!("{}, or {last}",rest.join(", ")),
            []=>unreachable!()
        };
        if let (true, Some(Cue::Question { written, success: false, .. })) =
            (proof.execution.question_exit, proof.cue())
        {
            Some(format!("When {written} returns early on {lines}, "))
        } else if !matches!(proof.fact(),Fact::StorageEnd{..}) && !proof.execution.on_exit_row {
            let when=if sites.iter().all(|s|s.1){"When ? returns early on"}else{"On return at"};
            let condition=path.filter(|s|!matches!(s.as_str(),"On this path, "|"When ? takes the early exit, "))
                .map_or(String::new(),|s|format!("{}{}",&s[..1].to_ascii_lowercase(),&s[1..]));
            Some(format!("{when} {lines}, {condition}"))
        }else if sites.iter().all(|s|s.1){
            Some(format!("When ? returns early on {lines}, "))
        }else if sites.iter().all(|s|!s.1){
            match path.as_deref() {
                Some("On this path, ") if names_return(proof) => None,
                _ => path.or_else(||Some(format!("On the return at {lines}, "))),
            }
        }else{
            Some(format!("On early return at {lines}, "))
        }
    }else{path};
    let path = if let Some((line, kind)) = proof.execution.jump {
        Some(at_jump(path, line, kind))
    } else {
        path
    };
    if let Some(frame)=&proof.execution.poll{
        let when=format!("While polling {frame}, ");
        return Some(match path{
            None=>when,
            Some(p)=>format!("{when}{}{}",p[..1].to_ascii_lowercase(),&p[1..]),
        })
    }
    let Some(capture)=proof.capture() else{return path};
    if capture.through.is_empty() && path.is_none()
        && matches!(proof.fact(), Fact::WriteThrough { closure: Some(_), .. }) {
        return None;
    }
    let place=if capture.through.is_empty(){"closure"}else{"inner closure"};
    Some(match path{
        None=> format!("Inside the {place}, "),
        Some(p)=>format!("Inside the {place}, {}{}",p[..1].to_ascii_lowercase(),&p[1..]),
    })
}
fn path_prefix(proof:&verify::Proven)->Option<String>{
    if let Some(test) = proof.execution.local_test.as_deref() {
        return match test {
            verify::LocalTest::Call(cue) => displayed_path(proof, Some(cue)),
            verify::LocalTest::First { count, text, matches, .. } => {
                let verb = if *matches { "starts" } else { "doesn’t start" };
                let size = match count {
                    1 => "one".to_owned(),
                    2 => "two".to_owned(),
                    3 => "three".to_owned(),
                    n => n.to_string(),
                };
                let items = if *count==1 { "element" } else { "elements" };
                Some(format!("When the slice has {size} {items} and {verb} with {text:?}, "))
            }
        };
    }
    if let Some(pair)=&proof.execution.literal_tests {
        if matches!(proof.fact(),Fact::DirectLimit{..}) {
            return Some(format!("When neither {:?} nor {:?} matches, ",pair.test,pair.retry));
        }
        if !pair.on_return && matches!(proof.fact(),Fact::CallerBoundary{..}) {
            return Some(format!("When {:?} matches, ",pair.test));
        }
        return if pair.on_return {
            let when=pair.guard.as_ref().map(|s|format!("{s} and ")).unwrap_or_default();
            Some(format!("When {when}{:?} does not match, ",pair.test))
        } else {
            pair.guard.as_ref().map(|s|format!("When {s}, "))
        }
    }
    if proof.execution.message.is_some(){
        return Some("When assert! evaluates its message, ".into());
    }
    if let Some((mac,_,eq))=proof.execution.asserted_equality{
        let result=if eq{"equal"}else{"unequal"};
        return Some(format!("If {mac}! finds {result} values, "));
    }
    if let Some((n,passed,..))=proof.execution.guard_pattern{
        let order=ordinal(n);
        return Some(match passed {
            Some(true)=>format!("If the guard passes for the {order} pattern, "),
            Some(false)=>format!("If the guard fails for the {order} pattern, "),
            None=>format!("With the {order} pattern, "),
        });
    }
    match (proof.execution.chain_step.as_ref(), proof.fact()) {
        (Some(verify::ChainStep::Failed),Fact::Drop{place,..}) =>
            return Some(format!("If the condition fails after binding {}, ",place.name)),
        (Some(verify::ChainStep::Moved),Fact::Consumed{..}) =>
            return Some("When the condition passes, ".into()),
        (Some(verify::ChainStep::LeftAfterMove(line)),Fact::StorageEnd{..}) =>
            return Some(format!("After the move on L{line}, ")),
        (Some(verify::ChainStep::LeftOnFalse(_,info)),Fact::StorageEnd{..}) =>
            return Some(format!("When ({}) is false, ", info.0)),
        _=>{}
    }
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
    if proof.arm().is_none()
        && !matches!(
            proof.cue(),
            Some(Cue::Frontier { .. } | Cue::AfterJoin { .. } | Cue::LoopExit { .. }
                 | Cue::PassExits { .. } | Cue::FailedChain { .. })
        )
    {
        return None;
    }
    if matches!(proof.execution.phrase,Some(Phrase::BothPaths)){return None}
    if proof.execution.continuation {return None}
    if let Some((_, n)) = proof.execution.pattern_choice {
        let step = ordinal(n);
        match proof.cue() {
            None | Some(Cue::Route{..} | Cue::Frontier{label:None,..}) =>
                return Some(format!("With the {step} pattern, ")),
            Some(Cue::SourceArm{label,inside:true,..}) =>
                return Some(format!("With the {step} pattern in {label}, ")),
            _ => ()
        }
    }
    if proof.execution.while_pass {
        if let Some(Cue::All(parts)) = proof.cue() {
            if let Some((_,_,Cue::Enum{choice:Choice::Variant(v),..})) = parts.last() {
                return Some(format!("On each pass where Rust matches {v}, "))
            }
        }
        return Some("On each pass, ".into())
    }
    if proof.execution.while_exit {
        if let Some(Cue::Enum{choice:Choice::Variant(v),..})=proof.cue(){
            return Some(format!("After the loop ends on {v}, "))
        }
    }
    if proof.execution.else_branch {return Some("In the else branch, ".into())}
    if proof.execution.settled.is_empty() { displayed_path(proof,proof.cue()) }
    else { displayed_path(proof,proof.shown_cue().as_ref()) }
}

// Only the for-loop desugaring can construct Choice::Next. Keep
// the actual Option variant in the certificate, and name the loop
// outcome in the student's terms.
fn loop_outcome(variant: &str) -> &'static str {
    match variant {
        "Some" => "an item arrives",
        "None" => "the iterator ends",
        _ => unreachable!("Iterator::next returns Option"),
    }
}

fn exhaustion(label: Option<verify::NestedLoop>) -> String {
    match label {
        Some(verify::NestedLoop::Line(n)) => format!("When the loop on L{n} runs out of items, "),
        Some(verify::NestedLoop::Inner) => "When the inner loop runs out of items, ".into(),
        None => "When the loop runs out of items, ".into(),
    }
}

// For a proven comparison of integers, use the verified relation
// for the chosen edge. Otherwise keep the exact test and its truth
// value, including for comparisons that can be unordered.
pub(super) fn alternative(cue: &Cue) -> Option<String> {
    match cue {
        Cue::Comparison {
            condition: Some((name, op, value)),
            written: Some(test),
            ..
        } if ["==", "!=", "<", "<=", ">", ">="]
            .iter()
            .any(|s| *test == format!("{} {s} {value}", name.name)) =>
        {
            Some(format!("{} {op} {value}", name.name))
        }
        Cue::Boolean { tested, value } => Some(format!("{} is {value}", tested.name)),
        Cue::CallTest { written, value, .. } => Some(format!("{written} returns {value}")),
        Cue::Comparison {
            condition: None,
            written: Some(test),
            value,
            ..
        } => Some(if *value {
            test.clone()
        } else {
            format!("({test}) is false")
        }),
        _ => None,
    }
}

fn item_heading(proof: &verify::Proven) -> String {
    if proof.execution.terminal_pass || proof.execution.pass_end.is_some() {
        "If the loop gets an item, ".into()
    } else {
        "On each pass, ".into()
    }
}

fn pass_condition(proof: &verify::Proven, condition: &str) -> String {
    match proof.execution.pass_end {
        Some(verify::PassEnd::After) => "After the loop, ".into(),
        Some(verify::PassEnd::Last) => format!("When {condition}, "),
        None => format!("On each pass where {condition}, "),
    }
}

// Keep the full conjunction for rechecking. Assertion success by
// itself does not distinguish two continuing paths.
fn displayed_path(proof:&verify::Proven,cue:Option<&Cue>)->Option<String>{
    let unnamed = || proof.execution.jump_here.map_or_else(
        || "On this path, ".into(), |(line, kind)| at_jump(None, line, kind));
    Some(match cue {
        Some(Cue::GuardCommit{..})=>"If the guard succeeds, ".into(),
        Some(Cue::Evaluated { chain, line, .. }) => {
            let Cue::All(terms) = chain.as_ref() else { return None };
            let row=line.map(|n|format!(" on L{n}")).unwrap_or_default();
            if let Cue::CallTest {written,value,..}=&terms.last()?.2 {
                return Some(format!("When {written}{row} returns {value}, "))
            }
            if let [..,(_,_,Cue::Boolean { .. }),_] = terms.as_slice() {
                if let Some(both)=conjunction(proof,&terms[terms.len()-2..],false,None) {
                    return Some(both)
                }
            }
            let Cue::Comparison { written:Some(test), value, .. } = &terms.last()?.2 else {return None};
            format!("When ({test}){row} evaluates to {value}, ")
        }
        Some(Cue::Question { written, line, success, .. }) => {
            let outcome = if *success { "succeeds" } else { "fails" };
            if let Some(row) = line {
                format!("When {written} on L{row} {outcome}, ")
            } else {
                format!("When {written} {outcome}, ")
            }
        }
        Some(Cue::FailedChain{..})=>"When the first Some matches but a later test fails, ".into(),
        Some(Cue::PassExits{arms,..})=>match arms.as_slice() {
            [(_,_,a)] => pass_condition(proof,&alternative(a)?),
            [(_,_,a),(_,_,b)] => format!("When {} or {}, ",alternative(a)?,alternative(b)?),
            _ => return None,
        },
        Some(Cue::ExitBranch{written,..})=>format!("In the if {written} branch, "),
        Some(Cue::SourceArm{label,inside:true,..})=>format!("In {label}, "),
        Some(Cue::SourceArm{label,inside:false,..})=>format!("When {label} runs, "),
        Some(Cue::ForPass{item:false,..})=>exhaustion(proof.execution.exhausted_loop),
        Some(Cue::ForPass{item:true,condition:None,..}) => item_heading(proof),
        Some(Cue::ForPass{item:true,condition:Some(c),..} | Cue::LoopPass{condition:c,..})=>{
            if proof.execution.terminal_pass {
                return displayed_path(proof, Some(c));
            }
            if let Cue::All(terms)=c.as_ref(){
                let [(_,_,a),(_,_,b)]=terms.as_slice() else {return None};
                return Some(pass_condition(proof,&format!("{} and {}",alternative(a)?,alternative(b)?)))
            }
            let part=displayed_path(proof,Some(c))?;
            pass_condition(proof,part.strip_prefix("When ")?.strip_suffix(", ")?)
        },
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
        Some(Cue::Frontier {
            label: Some(ArmLabel::Pass(pass)),
            ..
        }) => return displayed_path(proof,Some(pass)),
        Some(Cue::Frontier {
            label: Some(ArmLabel::ShortCircuit(tests)), ..
        }) => format!("When {} or {}, ", alternative(&tests[0])?, alternative(&tests[1])?),
        Some(Cue::Frontier { label: Some(ArmLabel::Inner{yes:true,..}),.. }) =>
            "In the inner if branch, ".into(),
        Some(Cue::Frontier { label: Some(ArmLabel::Inner{yes:false,..}),.. }) =>
            "In the inner else branch, ".into(),
        Some(Cue::Frontier { label: None, .. }) => unnamed(),
        Some(Cue::LiteralTest { value, .. }) => {
            format!("When the Boolean constant tests {value}, ")
        }
        Some(Cue::Enum{choice:Choice::AwaitReady,..})=>"When .await completes, ".into(),
        Some(Cue::WrittenArm{label,..})=>format!("In the {label} arm, "),
        Some(Cue::Wildcard { .. }) => "In the _ arm, ".into(),
        Some(Cue::All(terms)) => {
            if proof.execution.repeated_test {
                if let [(_, _, first @ Cue::Boolean { .. }), (_, _, last)] = terms.as_slice() {
                    if first == last {
                        return displayed_path(proof, Some(first));
                    }
                }
            }
            if proof.execution.terminal_pass {
                if let [(_, _, Cue::Enum { choice: Choice::Next(_), .. }), (_, _, test)] = terms.as_slice() {
                    return displayed_path(proof, Some(test));
                }
            }
            // The full sequence remains in the proof. A previous
            // iteration's test need not hold of the current value.
            if let Some(heading)=proof.execution.pass_heading {
                return Some(match heading {
                    verify::PassHeading::AfterExitTest => {
                        return displayed_path(proof, Some(&terms.last()?.2));
                    }
                    verify::PassHeading::After => "After the loop, ".into(),
                    verify::PassHeading::Neither => {
                        let [_, (_, _, Cue::Comparison { condition:Some((x, "!=", a)), .. }),
                            (_, _, Cue::Comparison { condition:Some((_, "!=", b)), .. })] = terms.as_slice()
                        else { return None };
                        pass_condition(proof,&format!("{} starts at neither {a} nor {b}",x.name))
                    }
                    verify::PassHeading::Iterator { row, item } => {
                        if item {
                            format!("When the loop on L{row} gets an item, ")
                        } else {
                            exhaustion(Some(verify::NestedLoop::Line(row)))
                        }
                    }
                    verify::PassHeading::GuardFailed(line) => guard_failed(line),
                    verify::PassHeading::Where => {
                        let last = displayed_path(proof,Some(&terms.last()?.2))?;
                        pass_condition(proof,last.strip_prefix("When ")?.strip_suffix(", ")?)
                    }
                })
            }
            // The earlier next() has only one normal exit. Its edge
            // stays in the proof, but the later match selects this arm.
            if proof.execution.exhaustion_only {
                if let [(_,_,Cue::Enum{choice:Choice::Next(_),..}),later @ ..] = terms.as_slice() {
                    match later {
                        [(_,_,only)] => return displayed_path(proof, Some(only)),
                        [(_,_,Cue::Boolean{tested,value}),(_,_,Cue::Enum{choice:Choice::Variant(v),..})] =>
                            return Some(format!("When {} is {value} and Rust matches {v}, ", tested.name)),
                        _ => ()
                    }
                }
            }
            let visible=terms.iter().filter(|(_,_,t)|!matches!(t,Cue::AssertSuccess{..}))
                .cloned().collect::<Vec<_>>();
            if let (Some(pair), [(_,_,Cue::Enum{source:x,choice:Choice::Variant(a),..}),
                (_,_,Cue::Enum{source:y,choice:Choice::Variant(b),..})]) =
                (&proof.execution.next_pair,visible.as_slice()) {
                if pair.results==(x.local,y.local) && x.projection.is_empty() && y.projection.is_empty() {
                    let (first,second)=(&pair.first.name,&pair.second.name);
                    return Some(if a==b {
                        format!("When {first}.next() and then {second}.next() return {a}, ")
                    }else{
                        format!("When {second}.next() returns {b} after {first}.next() returned {a}, ")
                    });
                }
            }
            if matched_input::has_unnamed(&visible) {return None}
            match visible.as_slice(){
                []=>return None,
                [(_,_,only)]=>return displayed_path(proof,Some(only)),
                _=>conjunction(proof,&visible,proof.execution.consumed_call.as_deref()==Some("+"),proof.execution.exhausted_loop)
                    .or_else(||conjunction(proof,&visible,true,proof.execution.exhausted_loop)).unwrap_or_else(unnamed),
            }
        },
        Some(Cue::AssertFailure { mac }) => format!("If this {mac}! fails, "),
        Some(Cue::AssertSuccess { .. }) => return None,
        Some(Cue::Enum {
            choice: Choice::Variant(v),
            tested: Some(input),
            ..
        }) => format!("When {}, ", matched_input::single(input,v)?),
        Some(Cue::Enum {
            choice: Choice::Variant(v),
            ..
        }) => if proof.execution.in_arm {
            format!("In the {v} arm, ")
        } else {
            format!("When Rust matches {v}, ")
        },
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
        }) if v=="Some" => item_heading(proof),
        Some(Cue::Enum{choice:Choice::Next(v),..}) if v=="None" =>
            if proof.execution.exhaustion_only && proof.execution.exhausted_loop.is_none() {"After the loop, ".into()}
            else {exhaustion(proof.execution.exhausted_loop)},
        Some(Cue::Enum{choice:Choice::Next(_),..})=>unreachable!(),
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
        }) => format!("When {}, ", question_succeeds(proof)),
        Some(Cue::Enum {
            choice: Choice::Residual,
            ..
        }) => match proof.fact(){
            Fact::Result{via:ResultPath::EarlyReturn{moves_parse_error:true,..},..}=>PARSE_FAILURE.into(),
            Fact::Result{via:ResultPath::EarlyReturn{family:"Result",..},..}=>"If the result is Err, ".into(),
            Fact::Result{via:ResultPath::EarlyReturn{family:"Option",..},..}=>"If the option is None, ".into(),
            Fact::Result{via:ResultPath::EarlyReturn{..},..}=>"On the failure branch, ".into(),
            _=>"When ? takes the early exit, ".into()
        },
        Some(Cue::CallTest { written, value, .. }) => format!("When {written} is {value}, "),
        Some(Cue::Boolean { tested, value }) => format!("When {} is {value}, ", tested.name),
        Some(Cue::Comparison{slice:Some(size),value,..})=>format!("When {}, ",slice_condition(size,*value)),
        Some(Cue::Comparison{written:Some(test),value:true,..})=>format!("When {test}, "),
        Some(Cue::Comparison{written:Some(test),value:false,..})=>format!("When ({test}) is false, "),
        Some(Cue::Comparison {
            condition: Some((x, op, n)),
            ..
        }) => format!("When {} {op} {n}, ", x.name),
        Some(Cue::Comparison { value, .. }) => format!("When the comparison is {value}, "),
        Some(Cue::Pattern {
            number,
            otherwise: false,
            ..
        }) => if proof.execution.in_arm {
            format!("In the {number} arm, ")
        } else {
            format!("When {number} matches, ")
        },
        Some(Cue::Pattern {
            number,
            otherwise: true,
            ..
        }) => format!("For values other than {number}, "),
        None | Some(Cue::Route { .. }) => unnamed(),
    })
}
fn last_direct_condition(proof: &verify::Proven, terms: &[(String, String, Cue)]) -> Option<String> {
    // Guard paths have their own combined condition and paired release.
    // Do not let a test nested in one of them override either sentence.
    if !terms.iter().any(|(_,_,cue)| matches!(cue,Cue::Enum{choice:Choice::Next(v),..} if v=="Some"))
        || proof.execution.guard_exits.is_some() || proof.execution.guard_departure.is_some()
        || proof.execution.branch_description.is_some()
        || matches!(proof.execution.pass_heading, Some(verify::PassHeading::GuardFailed(_))) {
        return None
    }
    // For a reference dying on one outgoing edge, the relevant
    // decision is the last test. Its other outcome still needs the
    // reference. Preserve the prerequisites in the checked chain.
    if let (Fact::DirectLimit { limit: ReferenceLimitKind::Branch, .. },
        Some(edge), MarkWitness::Edge(a, b), Some((x, y, test))) =
        (proof.fact(), proof.arm(), &proof.domain().witness, terms.last())
    {
        if (*a, *b) == edge && *x == format!("{a:?}") && *y == format!("{b:?}") {
            if let Some(condition) = alternative(test).filter(|c| c.split_whitespace().count() <= 6) {
                return Some(format!("When {condition}, "));
            }
        }
    }
    None
}

// A bare ? is the one on the reader's own line.
fn question_succeeds(proof: &verify::Proven) -> String {
    proof.execution.question_line.map_or_else(|| "? succeeds".into(), |n| format!("L{n}’s ? succeeds"))
}

fn conjunction(proof: &verify::Proven, terms: &[(String, String, Cue)], compact:bool, exhausted:Option<verify::NestedLoop>) -> Option<String> {
    if let Some(condition)=last_direct_condition(proof,terms) {return Some(condition)}
    if matched_input::repeated_place(terms) {
        return matched_input::repeated(proof,terms)
    }
    // Preserve all three decisions of an else-if let chain. The two
    // failed/successful outcomes cannot be grouped as a shared variant.
    if let [(_,_,Cue::Boolean { tested, value:false }),
            (_,_,Cue::Enum { tested:Some(x), choice:Choice::Variant(a), .. }),
            (_,_,Cue::Enum { tested:Some(y), choice:Choice::Variant(b), .. })] = terms {
        if let (Some(x), Some(y)) = (x.place(),y.place()) {
            if x.name != y.name && a != b
                && [&tested.name,&x.name,&y.name,a,b]
                    .iter().all(|s|s.split_whitespace().count()==1) {
                return Some(format!("When {} is false, {} matches {a} and {} matches {b}, ",
                    tested.name,x.name,y.name));
            }
        }
    }
    // The successful '?' prerequisites remain in the checked path.
    // Explain the local reason the right operand is evaluated.
    if proof.execution.lazy_rhs {
        if let Some((_,_,Cue::Boolean{tested,value:false}))=terms.last(){
            return Some(format!("When {} is false, ",tested.name))
        }
    }
    // The same central dot can carry both short-circuit exits.
    // Keep the earlier pattern test and *both* operand outcomes.
    if let [(_,_,Cue::Enum{choice,..}),
            (_,_,Cue::Boolean{tested:left,value:a}),
            (_,_,Cue::Boolean{tested:right,value:b})] = terms {
        if matches!(proof.fact(),Fact::DirectLimit{limit:ReferenceLimitKind::Branch,..}
            |Fact::Drop{decision:DropDecision::Direct,exit:Some(_),flag:true,..})
            && left.id.projection.is_empty() && right.id.projection.is_empty()
            && left.id.local != right.id.local && left.name != right.name
            && [&left.name,&right.name].iter().all(|n| n.split_whitespace().count()==1)
        {
            let first=match choice {
                Choice::Variant(v) if v.split_whitespace().count()==1=>Some(format!("matching {v}")),
                Choice::Continue=>Some("? succeeds".into()),
                _=>None,
            };
            if let Some(first)=first {
                return Some(format!("When {first} and {} is {a} and {} is {b}, ",left.name,right.name));
            }
        }
    }
    if let [(_,_,Cue::Enum{choice:Choice::Variant(variant),..}),
            (_,_,Cue::Boolean{tested,value:false}),
            (_,_,Cue::CallTest{written,value:false,..})] = terms {
        if tested.id.projection.is_empty() && written.split_whitespace().count()==1 {
            return Some(format!("When {variant} matches but {} and {written} are false, ",tested.name));
        }
    }
    // With only iterator tests in the checked chain, reaching this
    // named inner loop already implies the earlier selections. Keep
    // all the tests in the proof, including completed sibling loops.
    if exhausted.is_some() && terms.iter().all(|(_,_,cue)|
        matches!(cue,Cue::Enum{choice:Choice::Next(_),..}))
        && matches!(terms.last(),Some((_,_,Cue::Enum{choice:Choice::Next(v),..})) if v=="None") {
        return Some(exhaustion(exhausted));
    }
    if let [(_,_,Cue::Enum{choice:Choice::Next(item),..}),
            (_,_,Cue::Enum{choice:Choice::Continue,def:first,..}),
            (_,_,Cue::Enum{choice,def:second,..})] = terms {
        match (item.as_str(),first!=second,choice) {
            ("Some",true,Choice::Continue)=>return Some(pass_condition(proof,"two ? operations succeed")),
            ("Some",true,Choice::Residual)=>return Some(pass_condition(proof,"one ? succeeds and another fails")),
            _=>()
        }
    }
    if let [prior @ .., (_, _, Cue::Enum { choice, def, .. })] = terms {
        let count = match prior.len() {
            1 => Some(("one", "two")),
            2 => Some(("two", "three")),
            3 => Some(("three", "four")),
            4 => Some(("four", "five")),
            _ => None,
        };
        if let Some((before, all)) = count {
            let mut seen = std::collections::BTreeSet::from([def]);
            if prior.iter().all(|(_, _, c)| matches!(c, Cue::Enum {
                choice: Choice::Continue, def, ..
            } if seen.insert(def))) {
                match choice {
                    Choice::Continue => return Some(format!("After {all} ? operations succeed, ")),
                    Choice::Residual if prior.len()==1 =>
                        return Some("When one ? succeeds and the next fails, ".into()),
                    Choice::Residual => return Some(format!("When {before} ? operations succeed and the next fails, ")),
                    _ => {}
                }
            }
        }
    }
    if terms.len() == 2 {
        let (a, b) = (&terms[0].2, &terms[1].2);
        match (a, b) {
            (Cue::Comparison{written:Some(x),definition:p,value:first,..},
             Cue::Comparison{written:Some(y),definition:q,value:second,..})
                if p!=q && x==y && first!=second && x.split_whitespace().count()<=4 =>
            {
                return Some(format!("When {x} tests {first} then {second}, "))
            }
            (
                Cue::Enum {
                    choice: Choice::Variant(x),
                    tested: None,
                    ..
                },
                Cue::Enum {
                    choice: Choice::Variant(y),
                    tested: None,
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
                // None describes this last next(), even if the same
                // iterator yielded items on every earlier visit.
                return Some(match (a.as_str(),b.as_str()){
                    ("None","None")=>"After both iterators run out, ",
                    ("Some","Some")=>"When both loops get items, ",
                    ("Some","None")=>"When one iterator yields an item and another ends, ",
                    ("None","Some")=>"When this iterator yields an item after another ends, ",
                    _=>return None,
                }.into())
            }
            (
                Cue::Enum { choice: Choice::Next(end), .. },
                Cue::Enum { choice: Choice::Variant(variant), .. },
            ) if end=="None" =>
                return Some(format!("When iteration ends and Rust matches {variant}, ")),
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
    let mut tail = terms.iter().peekable();
    while let Some((_, _, term)) = tail.next() {
        let part = match term {
            Cue::LiteralTest { value, .. } => format!("the Boolean constant tests {value}"),
            Cue::CallTest { written, value:true, .. } if compact => written.clone(),
            Cue::CallTest { written, value, .. } => format!("{written} is {value}"),
            Cue::Boolean { tested, value } => format!("{} is {value}", tested.name),
            Cue::Comparison{slice:Some(size),value,..}=>slice_condition(size,*value),
            Cue::Comparison{written:Some(test),value:true,..}=>test.clone(),
            // The selected edge of a built-in comparison against a
            // constant has a separately rechecked, exact inverse.
            Cue::Comparison{written:Some(test),value:false,condition:Some((x,op,n)),..}
                if compact && ["==","!=","<","<=",">",">="].iter().any(|s|*test==format!("{} {s} {n}",x.name))=>
                    format!("{} {op} {n}",x.name),
            Cue::Comparison{written:Some(test),value:false,..}=>format!("({test}) is false"),
            Cue::Comparison {
                condition: Some((x, op, n)),
                ..
            } => format!("{} {op} {n}", x.name),
            Cue::Comparison { value, .. } if !anonymous => {
                anonymous = true;
                format!("the comparison is {value}")
            }
            Cue::Enum{choice:Choice::AwaitReady,..}=>".await completes".to_string(),
            Cue::Enum {
                choice: Choice::Variant(v),
                tested: Some(input),
                ..
            } => {
                // Keep each proven subject. Group adjacent successes only
                // when the tests select the same variant and the places
                // have distinct names.
                let Some(place)=input.place() else {
                    parts.push(matched_input::single(input,v)?);
                    continue;
                };
                let mut names = vec![place.name.as_str()];
                while let Some((_, _, Cue::Enum {
                    choice: Choice::Variant(next), tested: Some(other), ..
                })) = tail.peek() {
                    let Some(other)=other.place() else {break;};
                    if v != next || names.contains(&other.name.as_str()) {
                        break;
                    }
                    names.push(other.name.as_str());
                    tail.next();
                }
                match names.as_slice() {
                    [only] => format!("{only} matches {v}"),
                    [first, second] => format!("{first} and {second} match {v}"),
                    [first @ .., last] => format!("{} and {last} match {v}", first.join(", ")),
                    [] => return None,
                }
            }
            Cue::Enum {
                choice: Choice::Variant(v),
                subjects: Some(pair),
                ..
            } => format!("{} matches {v}", pair.1.name),
            Cue::Enum {
                choice: Choice::Variant(v),
                ..
            } => format!("matching {v}"),
            Cue::Enum {
                choice: Choice::Next(v),
                ..
            } if v == "None" && exhausted.is_some() => match exhausted? {
                verify::NestedLoop::Line(n) => format!("L{n}’s iterator ends"),
                verify::NestedLoop::Inner => "the inner iterator ends".into(),
            },
            Cue::Enum { choice: Choice::Next(v), .. } => loop_outcome(v).to_owned(),
            Cue::Enum {
                choice: Choice::Continue,
                ..
            } => question_succeeds(proof),
            Cue::Enum {
                choice: Choice::Residual,
                ..
            } => "? fails".to_owned(),
            Cue::Pattern {
                number,
                tested: Some(p),
                otherwise,
                ..
            } => {
                // For "otherwise", arms::condition required exactly one
                // explicit integral case and a distinct default edge.
                let op=if *otherwise{"!="}else{"=="};
                format!("{} {op} {number}", p.name)
            }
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
    if parts.len()>1 && parts[0]=="an item arrives" {
        parts.remove(0);
        let rest=parts.join(" and ");
        return (rest.split_whitespace().count()<=8).then(||pass_condition(proof,&rest))
    }
    let condition = parts.join(" and ");
    (condition.split_whitespace().count() <= 9).then(|| format!("When {condition}, "))
}

// Retained fields without their own mark precede Box::drop. A
// replacement names the old occupant throughout the sequence.
pub(super) fn box_payload_order(owner: &Named, parts: &[RetainedPart], replace: bool) -> (String, String) {
    let mut explain = String::new();
    let mut brief = String::new();
    for part in parts {
        if replace {
            explain.push_str(&format!("Rust drops the old value in {}. ", part.name));
            brief.push_str(&format!("Old value in {} dropped. ", part.name));
        } else {
            explain.push_str(&format!("Rust drops {}. ", part.name));
            brief.push_str(&format!("{} dropped. ", part.name));
        }
    }
    if replace {
        explain.push_str(&format!("Rust runs the Box destructor for the old value in {}.", owner.name));
        brief.push_str(&format!("Box destructor for the old value in {} runs.", owner.name));
    } else {
        explain.push_str(&format!("Rust runs the Box destructor for {} here.", owner.name));
        brief.push_str(&format!("Box destructor for {} runs.", owner.name));
    }
    (explain, brief)
}

// Keep the complete field path, reference producer and original RHS.
// Never add a destructor at a plain move, a copy, or an unproved store.
fn through_receipt(
    proof: &verify::Proven,
    old: &verify::drop_order::Replacement,
    item: &str,
) -> Option<(String, String)> {
    let projection = || {
        let dot = if old.fields[0].parse::<usize>().is_ok() { "." } else { "" };
        format!("field {dot}{}", old.fields.join("."))
    };
    let slot = match old.fields.as_slice() {
        [] => None,
        [field] => Some(match field.parse::<usize>() {
            Ok(index) => format!("the {} field", ordinal(index + 1)),
            Err(_) => format!("the field named {field}"),
        }),
        _ => Some(projection()),
    };
    let make = |slot: Option<&str>| {
        let via = if old.question {
            format!("through the reference in {}’s result", old.via)
        } else {
            format!("through {}’s returned reference", old.via)
        };
        let long = slot.map_or_else(|| via.clone(), |f| format!("in {f} reached {via}"));
        let short = slot.map_or_else(|| via.clone(), |f| format!("in {f} {via}"));
        let guard = if old.dependent { " if needed" } else { "" };
        if let Some(place) = &old.staged {
            // The field was taken before evaluating the left side.
            // Only the saved value moves at the replacement store.
            return (
                format!("Rust drops the old {} {short}{guard}, then stores the value moved from {place}.", old.ty),
                format!("Old {} dropped{guard} {short}, then the value from {place} moved there.", old.ty),
            );
        }
        (
            format!("Rust drops the old {} {long}{guard}, then moves {item} there.", old.ty),
            format!("Old {} dropped{guard} {short}, then {item} moved there.", old.ty),
        )
    };
    let cue = prefix(proof).map_or(0, |s| s.split_whitespace().count());
    let fits = |t: &(String, String)| {
        [&t.0, &t.1].iter().all(|s| cue + s.split_whitespace().count() <= 25)
    };
    let words = make(slot.as_deref());
    if fits(&words) {
        return Some(words);
    }
    // A long path cue may leave room only for the projection itself.
    // If even that would lose the move, use its original receipt.
    slot?;
    let compact = make(Some(&projection()));
    fits(&compact).then_some(compact)
}

// The heading is part of the per-proof budget, even if another
// sentence on the mark might eventually share it.
fn fits_heading(proof: &verify::Proven, full: &str, brief: &str) -> bool {
    let head=prefix(proof).map_or(0, |s|s.split_whitespace().count());
    [full,brief].iter().all(|text|head+text.split_whitespace().count()<=25)
}

pub(super) fn render(proof: &verify::Proven) -> (String, String) {
    sentence(proof,false)
}

// A dot explains the immediate consequence. Along a later stroke
// Brief can just name the part that has left the temporary.
fn partial_temporary(proof: &verify::Proven, part: &str, dot: bool) -> (String, String) {
    let mut moved = format!("{part} moved out.");
    if moved.starts_with("field ") {
        moved[..1].make_ascii_uppercase();
    }
    let restriction = " You can’t use the whole temporary.";
    let words = prefix(proof).map_or(0, |s| s.split_whitespace().count())
        + moved.split_whitespace().count()
        + restriction.split_whitespace().count();
    if words > 25 {
        return (moved.clone(), moved);
    }
    let full = moved.clone() + restriction;
    if dot { (full.clone(), full) } else { (full, moved) }
}

pub(super) fn sentence(proof:&verify::Proven, under_arm:bool) -> (String, String) {
    // Sharing applies only on the primary dot. A related call,
    // arrow or terminal needs the whole condition on its own.
    let under_arm=under_arm || proof.execution.shared_frontier;
    if let Some(phrase)=&proof.execution.phrase{
        return phrase.words(proof,under_arm);
    }
    standalone(proof,under_arm)
}

// Surface duplicates use a complete sentence even when the primary
// occurrence was joined to a reservation or an end on its own dot.
pub(super) fn hover(proof:&verify::Proven)->(String,String){
    match &proof.execution.phrase{
        Some(Phrase::Coerced{callee})=>{
            let Fact::Borrow{loan,..}=proof.fact() else{unreachable!()};
            let lead=prefix(proof).unwrap_or_default();
            let x=&loan.source.name;
            (format!("{lead}{callee} borrows {x} immutably."),format!("{lead}{callee} borrows {x} immutably."))
        }
        Some(Phrase::Input(_))=>{
            let (a,b)=render(proof);
            (format!("{a}."),format!("{b}."))
        }
        _=>standalone(proof,false),
    }
}

// Keep the type, source and any following teaching sentences.
// Only the time at which the source binding holds its value changes.
fn when_bound(text:String, name:&str, end:usize, heading:usize)->String{
    if text.ends_with(" at binding."){return text}
    if let Some(value) = text.strip_prefix("Store ").and_then(|t|t.strip_suffix(&format!(" in {name}."))) {
        return format!("{name} gets {value} at binding (L{end}).")
    }
    // Descriptions such as "the Some payload of ym" start a
    // sentence with a capital. Preserve its case until a path is
    // prefixed below. Never fold an identifier for this comparison.
    let initial;
    let name = if name.starts_with("the ") && text.starts_with("The ") {
        initial = format!("The {}", &name[4..]);
        &initial
    } else {name};
    let Some(action)=text.strip_prefix(name) else{return text};
    for (lead,verb) in [
        (" now holds ", "holds"),(" now owns ", "owns"),
        (" holds ", "holds"),(" owns ", "owns"),(" receives ", "receives"),
        (" gets ", "gets"),(" is initialized ", "is initialized"),
    ]{
        if let Some(value)=action.strip_prefix(lead) {
            let (what,tail)=value.split_once(". ").map_or((value.trim_end_matches('.'),String::new()),
                |(first,rest)|(first,format!(" {rest}")));
            let receipt = format!("{name} {verb} {what}");
            // Keep the path, both participants and the exact end of
            // the binding even on a long handoff. Use the shorter
            // timing phrase already used on Brief store receipts.
            let long = format!("{receipt} once the let ends on L{end}.{tail}");
            return if heading + long.split_whitespace().count() > 25 {
                format!("{receipt} at binding (L{end}).{tail}")
            } else { long }
        }
    }
    text
}

// Prefixes change an English opener ("This", "Move", ...). A Rust
// path in the same position must keep the spelling of the callee.
fn named_opening(proof: &verify::Proven, text: &str) -> bool {
    use verify::captions::Label;
    let fact = proof.fact();
    // Article-like variable names keep the spelling rustc reports.
    // A generated noun phrase such as "the captured x" is not a name.
    let starts = |place: &Named| !place.name.contains(' ')
        && text.strip_prefix(&place.name).is_some_and(|s| s.starts_with(' '));
    let binding = match fact {
        Fact::Access { place, holder, .. } => starts(place)
            || holder.as_ref().is_some_and(starts)
            || proof.execution.carriers.iter().any(|(n,_)| starts(n)),
        Fact::Move { source, .. } | Fact::Copy { source, .. } => starts(source),
        Fact::Store { dest, .. } | Fact::Constant { dest, .. }
        | Fact::Parameter { dest, .. } | Fact::Result { dest, .. } => starts(dest),
        Fact::StorageEnd { place, .. } | Fact::Drop { place, .. } => starts(place),
        Fact::Caption { label: Label::Column{place,..} | Label::Declaration{place,..}
            | Label::Holding{place,..} | Label::Preparing{place,..}
            | Label::Waiting{root:place,..} | Label::PendingColumn{root:place,..} } => starts(place),
        _ => false,
    };
    if binding { return true; }
    if let Some(verify::ArgumentRead {
        method, source: verify::ArgumentSource::Receiver | verify::ArgumentSource::Field, ..
    }) = &proof.execution.argument_read
    {
        // A method can start with a capital even after a condition.
        return text.strip_prefix(method).is_some_and(|s| s.starts_with(" reserves "));
    }
    // A name like “String::from’s result” can also be the source
    // of a borrow, independently of where its call was drawn.
    if text.split_once("::").is_some_and(|(head, _)| {
        !head.is_empty() && head.chars().all(|c| c.is_alphanumeric() || c == '_')
    }) {
        return true;
    }
    let name = match fact {
        Fact::Caption { label: verify::captions::Label::Function { name, .. } } => name,
        Fact::Constructed { passed, .. } => &passed.callee,
        Fact::Result { callee, .. } => callee,
        _ => return false,
    };
    text.strip_prefix(name).is_some_and(|tail| {
        tail.is_empty() || tail.starts_with("’s ") || tail.starts_with(" returns ")
            || tail.starts_with(" supplies ") || tail.starts_with(" receives ")
    })
}

// These are the names of the body executing the operation, not
// the function or method that produced the value.
fn body_words(proof: &verify::Proven) -> (&'static str, &'static str, &'static str) {
    if proof.execution.closure_body {
        ("closure", "The closure", "the closure")
    } else {
        ("function", "This function", "this function")
    }
}

// When a shared closing dot covers one ? before and one ? after
// initialization, the two line numbers are part of the claim.
fn question_stages(proof: &verify::Proven) -> Option<(usize, usize)> {
    let verify::scope_exit::BoundReturns::Later(later) = proof.execution.bound_returns.as_deref()?
        else {return None};
    let ([(a, true, _)], [(b, true, _)]) =
        (proof.execution.early_exits.as_slice(), later.as_slice()) else {return None};
    (a != b).then_some((*a, *b))
}

pub(super) fn standalone(proof:&verify::Proven,under_arm:bool)->(String,String){
    if let (Some(exit), Fact::StorageEnd { place, .. }) = (&proof.execution.bound_exit, proof.fact()) {
        let lead = match exit.kind {
            ExitCause::Question if exit.other.is_some() => {
                let a = exit.trigger.as_deref().expect("proved first question");
                let b = exit.other.as_ref().and_then(|other| other.trigger.as_deref()).expect("proved second question");
                format!("When {a} or {b} takes the early exit")
            }
            ExitCause::Return if exit.other.is_some() => "On either return".into(),
            ExitCause::Question => format!("When {} takes the early exit", exit.trigger.as_deref().unwrap_or("?")),
            ExitCause::Break => "On this break".into(),
            ExitCause::Continue => "On this continue".into(),
            ExitCause::Return => "On this return".into(),
            ExitCause::DivergingCall => unreachable!("a diverging call does not return"),
        };
        let s = format!("{lead}, {} goes out of scope.", place.name);
        return (s.clone(), s);
    }
    if let (Some(completion),Fact::Store{dest,..})=(&proof.execution.completion,proof.fact()){
        let Fact::Drop{place,decision:DropDecision::Inside{frame,..},..}=completion.fact() else{unreachable!()};
        return (format!("{} now holds {frame}. If it runs to completion, it drops the value passed as {}.",dest.name,place.name),
            format!("{} holds {frame}. It drops {} on completion.",dest.name,place.name))
    }
    // A companion mark quotes the proof's complete wording. In
    // particular an identifier like "mutable" must keep its case.
    if let Fact::Caption { label: verify::captions::Label::Related { explain, brief, .. } } = proof.fact() {
        return (explain.clone(), brief.clone());
    }
    if let Some(step)=&proof.execution.expanded_try{
        let name=&step.function;
        let lead=if under_arm{String::new()}else{prefix(proof).unwrap()};
        let text=match (proof.fact(),step.skipped.is_some()){
            (Fact::Relay{..},true)=>format!("Rust skips this call to {name}."),
            (Fact::Relay{..},false)=>format!("Rust checks the result of {name}."),
            (Fact::Result{..},true)=>"this early return is skipped.".to_owned(),
            (Fact::Result{..},false)=>format!("{} returns None.",body_words(proof).2),
            (Fact::Drop{place,..},true)=>format!("the skipped exit doesn’t drop {}.",place.name),
            (Fact::Drop{place,..},false)=>format!("{} goes out of scope and Rust drops it.",place.name),
            _=>unreachable!(),
        };
        return (format!("{lead}{text}"),format!("{lead}{text}"))
    }
    let (mut explain, mut brief) = pair(proof);
    if let (Some(view),Fact::Borrow{usage:Some(BorrowUse::Guard{binding,..}),..})=(&proof.execution.guard_argument,proof.fact()){
        let line=view.line;
        let input=format!(" On L{line}, drop borrows {binding} immutably until return.");
        explain.push_str(&input);
        brief.push_str(&input);
    }
    if let Some((_,name))=&proof.execution.guard_writes {
        let tip=format!(" You can’t change *{name} inside the guard.");
        explain.push_str(&tip);
        brief.push_str(&tip);
    }
    if let (Some(end), Some(dest)) = (proof.execution.pending_let, proof.fact().receipt()) {
        let heading = prefix(proof).map_or(0, |s| s.split_whitespace().count());
        explain=when_bound(explain,&dest.name,end,heading);
        brief=when_bound(brief,&dest.name,end,heading);
    }
    if let Fact::Access{place,access,cleanup_holder:Some(g),copy,..}=proof.fact(){
        let (x,h)=(&place.name,&g.name);
        let (why,short)=(format!("Rust keeps {x} borrowed in case {h} drops during unwinding."),
            format!("{x} stays borrowed for a possible drop of {h} on unwind."));
        match access{
            Access::ExclusiveLoan=>{
                explain=format!("{x} stays mutably borrowed in case {h} drops during unwinding. You can’t use {x} directly.");
                brief=format!("{short} No direct access.");
            }
            Access::SharedLoan=>{
                let verb=if *copy{""}else{"move, "};
                explain=if proof.execution.brief_read_only{
                    format!("{why} You can read {x}, but can’t {verb}assign to or mutably borrow it.")
                }else{shared_calls(proof,&why,x,*copy)};
                let limits=if proof.execution.brief_read_only{"Read-only access."}else{shared_limits(*copy)};
                brief=format!("{short} {limits}");
            }
            _=>{}
        }
    }
    if let Some(site)=&proof.expansion {
        let mac=&site.mac;
        let text=match proof.fact(){
            Fact::Move{source,to:Destination::Unspecified,..}=>Some(format!("{mac}! moves {}.",source.name)),
            Fact::Copy{source,to:Destination::Unspecified,..}=>Some(format!("{mac}! copies {}.",source.name)),
            Fact::Borrow{loan,usage:None,formatting:None,to:None}
                if loan.receiver.is_none() && loan.via.is_none() && loan.kind!=LoanKind::Unique=>{
                let how=if loan.kind==LoanKind::Shared{IMMUTABLY}else{"mutably"};
                Some(format!("{mac}! borrows {} {how}.",loan.source.name))
            }
            Fact::Drop{place,decision:DropDecision::Replacement{..},..}=>Some(format!("{mac}! drops the old value in {} before replacing it.",place.name)),
            _=>None,
        };
        if let Some(t)=text {explain=t.clone();brief=t;}
    }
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
    if let Some(verify::PointerInput::Comparison {site,holder})=&proof.execution.pointer_input {
        (explain,brief)=pointer_input::comparison(proof,site,holder.as_ref());
    }
    if let Some(input)=&proof.execution.component_move{
        use verify::components_in_call::Transfer;
        match input {
            Transfer::Result{receiver,argument,parts,..}=>{
                let target=call_target(proof,receiver,*argument);
                let at=argument_component(proof,receiver,target,parts);
                explain.push_str(&format!(" It moves into {at}."));
                brief.push_str(&format!(" It moves into {at}."));
            }
            Transfer::Array{element,..}=>{
                let transfers=format!("Each {element} moves into the array. The array moves to into_iter.");
                explain=format!("{transfers} {explain}");
                brief=format!("{transfers} {brief}");
            }
        }
    }
    if let Some(interval)=&proof.execution.interval{
        use verify::temporary_loans::{Limit,ReceiverOn};
        let (end,short)=match &interval.limit{
            Limit::Argument{callee,argument,assertion,..}=>{
                let slot=tracking_cut::position(proof,*argument);
                let (reference,how)=if interval.loan.kind==LoanKind::Mutable{
                    ("a mutable".to_owned(),"mutably")
                }else{(format!("an {IMMUTABLE}"),IMMUTABLY)};
                let (end,duration)=assertion.map_or_else(
                    ||(format!("{callee} returns"),"for the call".to_owned()),
                    |mac|(format!("{mac}! succeeds"),format!("until {mac}! succeeds")));
                (format!(" {callee} receives {reference} reference to this temporary{slot}. This borrow ends when {end}."),
                 format!(" {callee} borrows it {how}{slot} {duration}."))
            }
            Limit::Receiver{method,on:ReceiverOn::Method(maker),..}=>{
                let loan=format!("{method} borrows {maker}’s result {IMMUTABLY} for the call.");
                explain=format!("{loan} {explain}");
                brief=format!("{loan} {brief}");
                (String::new(),String::new())
            }
            Limit::Receiver{method,on:ReceiverOn::Iterator{maker,ty},..}=>{
                let owner=ty.as_ref().map_or_else(||format!("{maker}’s iterator"),|t|format!("the {t} iterator"));
                let loan=format!("{method} borrows {owner} mutably until it returns.");
                // A multi-part condition still leaves room to name
                // the borrow, transfer and resulting reference. Keep
                // the original input position for non-receiver calls.
                let lead=prefix(proof).map_or(0,|s|s.split_whitespace().count());
                let size=lead+loan.split_whitespace().count()+
                    explain.split_whitespace().count().max(brief.split_whitespace().count());
                match (ty,proof.fact()) {
                    (Some(ty), Fact::Result{dest,callee,via:ResultPath::WithInputs{
                        producer,how:Pass::Move,first,second:None}})
                        if size>25 && producer==method && callee!=producer && dest.ty==Category::MutRef
                        && first.argument==1 && call_target(proof,callee,first.argument)==*callee
                        && !proof.execution.addition_input && !proof.execution.addition
                        && {let (a,b)=pair(proof); a==explain && b==brief} => {
                        explain=format!("{method} borrows {ty} mutably until returning. Move {producer}’s result into {callee} for {}’s mutable reference.",dest.name);
                        brief.clone_from(&explain);
                    }
                    _=>{
                        explain=format!("{loan} {explain}");
                        brief=format!("{loan} {brief}");
                    }
                }
                (String::new(),String::new())
            }
            Limit::Receiver{method,on:ReceiverOn::Field{..},..}=>{
                let source=&interval.loan.source.name;
                let how=if interval.loan.kind==LoanKind::Mutable {"mutably"}else{IMMUTABLY};
                (format!(" {method} borrows {source} {how} until the call returns."),
                 format!(" {method} borrows {source} {how} for the call."))
            }
            Limit::Receiver{method,..} if interval.loan.kind==LoanKind::Mutable=>{
                explain.clone_from(&brief);
                (format!(" {method} borrows this temporary mutably until the call returns."),
                 format!(" {method} borrows it mutably for the call."))
            }
            Limit::Receiver{method,..}=>(
                format!(" {method} borrows this temporary {IMMUTABLY} until the call returns."),
                format!(" {method} borrows it {IMMUTABLY} for the call.")),
            Limit::Payload{mac,..}=>{
                let holder=&interval.loan.receiver.as_ref().expect("pattern binding").name;
                explain=format!("{holder} holds an {IMMUTABLE} reference to {}.",interval.loan.source.name);
                let mut end=format!(" That borrow ends when the call in {mac}! returns.");
                if format!("{}{explain}{end}",prefix(proof).unwrap_or_default()).split_whitespace().count()>25{
                    explain=format!("{holder} {IMMUTABLY} borrows {}",interval.loan.source.name);
                    end=format!(" until the call in {mac}! returns.");
                }
                brief=explain.clone();
                (end.clone(),end)
            }
            Limit::Guard{guard,call,..}=>{
                if let Fact::Result{callee,..}=proof.fact(){
                    let name=if guard.exclusive{"RefMut"}else{"Ref"};
                    explain=format!("{callee} returns a temporary {name} guard.");
                    brief=explain.clone();
                }
                let kind=if interval.loan.kind==LoanKind::Mutable {"mutably"}else{IMMUTABLY};
                let used=call.as_ref().map_or("after the write".to_owned(),|name|format!("when {name} returns"));
                (format!(" Rust borrows this guard {kind}. That borrow ends {used}."),
                 format!(" Rust borrows the guard {kind}. That borrow ends {used}."))
            }
        };
        explain.push_str(&end);
        brief.push_str(&short);
    }
    if let Some(TagDispatch::All { arms, .. }) = &proof.execution.dispatch {
        let mut clauses = Vec::new();
        for arm in arms {
            let tag = &arm.variant;
            clauses.push(match &arm.drop {
                Some((_, part)) => format!("For {tag}, Rust drops {part}."),
                None => format!("For {tag}, Rust skips this temporary."),
            });
        }
        explain = clauses.join(" ");
        brief.clone_from(&explain);
    }
    if let Some(TagDispatch::Selected{root,part,selected:tag,known,..})=&proof.execution.dispatch{
        let (place,part)=(&root.name,&part.name);
        let s=match known{
            Some(k) if k==tag=>format!("Rust drops {part} here because {place} is {tag}."),
            Some(k)=>format!("Rust skips the {tag} drop because {place} is {k}."),
            None=>format!("Rust drops {part} here if {place} is {tag}."),
        };
        if matches!(proof.fact(),Fact::Drop{decision:DropDecision::Runtime{how:Lowering::Discriminant,..},..}){
            explain=s.clone();brief=s;
        }else{
            explain.push(' ');explain.push_str(&s);
            brief.push(' ');brief.push_str(&s);
        }
    }
    if let Some(slice)=&proof.execution.retained_slice{
        let s=format!(" Rust drops {}.",slice.name);
        explain.push_str(&s);
        brief.push_str(&s);
    }
    if let Some((loan,_,_))=&proof.execution.cleanup_end{
        let kind=match loan.kind{LoanKind::Mutable=>"mutable",LoanKind::Shared=>IMMUTABLE,LoanKind::Unique=>"unique"};
        let s=format!(" The {kind} borrow of {} ends after that drop.",loan.source.name);
        explain.push_str(&s);
        brief.push_str(&s);
    }
    if let Some((_,_,dropped))=&proof.execution.input_drop{
        if let Fact::Drop{place,..}=proof.fact(){
            explain=format!("{} goes out of scope. Rust drops {dropped}.",place.name);
            brief=format!("{} leaves scope. Rust drops {dropped}.",place.name);
        }
    }
    if let Some((_,_,_,_,_,_,name))=&proof.execution.input_end{
        let text=format!(" The immutable borrow created for {name} ends here.");
        explain.push_str(&text);
        brief.push_str(&text);
    }
    if let Fact::Drop{place,decision,flag:false,..}=proof.fact(){
        if proof.execution.overwrite.is_some() {
            let name=&place.name;
            match decision {
                DropDecision::Runtime{how:Lowering::Whole,cleanup:None,..}|DropDecision::Direct if !proof.execution.empty_drop=>{
                    explain=format!("Rust drops the old value in {name} before replacing it.");
                    brief=format!("Old value in {name} dropped.");
                }
                DropDecision::BoxDestructor|DropDecision::Runtime{how:Lowering::Allocation,cleanup:None,..}=>{
                    let parts=proof.execution.drop_step.as_ref()
                        .map_or(&[][..], |step| step.payload.as_slice());
                    (explain,brief)=box_payload_order(place,parts,true);
                }
                DropDecision::Replacement{..} if proof.execution.reassignment.is_some() && proof.execution.prior_variant.is_none()=>{
                    explain=format!("Rust drops the old value in {name}.");
                }
                _=>{}
            }
        }
    }
    if proof.execution.reassignment.is_some(){
        explain=explain.replacen(" now holds "," holds ",1).replacen(" now owns "," owns ",1);
    }
    if let Some((_,_,_,_,name))=&proof.execution.refill {
        explain.push_str(&format!(" This write runs no destructor for {name}."));
        brief.push_str(&format!(" No destructor for {name}."));
    }
    if let Some(input)=&proof.execution.pointer_input {
        (explain,brief)=pointer_input::complete(proof,input,explain,brief);
    }
    if let Some(input) = &proof.execution.converted_argument {
        input.append(&mut explain, &mut brief);
    }
    if let Some(result) = &proof.execution.index_result {
        let heading = prefix(proof).map_or(0, |s| s.split_whitespace().count());
        result.describe(heading, &mut explain, &mut brief);
    }
    if let Some(result) = &proof.execution.reference_output {
        let heading = prefix(proof).map_or(0, |s| s.split_whitespace().count());
        result.append(proof.execution.written.as_ref(), heading, &mut explain, &mut brief);
    }
    let initial = tracking_cut::initial_vector(proof, &mut explain, &mut brief);
    if let Some(detail) = &proof.execution.construction {
        (explain, brief) = constructed_members::describe(detail, explain, brief);
    }
    if let Some(kind) = proof.execution.intermediate_cut {
        let heading = prefix(proof).map_or(0, |s| s.split_whitespace().count());
        intermediate_cut::append(proof, kind, heading, &mut explain, &mut brief);
    }
    if let Some(bound) = proof.execution.tracking_cut.as_ref().filter(|_| !initial) {
        tracking_cut::compose(bound, &mut explain, &mut brief);
    }
    // The call may run on just one path. Its lifetime relation is
    // fixed by the signature, independently of the caller's branch.
    // Keep the compact wording selected for a long heading.
    let Some(path) = prefix(proof).filter(|_| !under_arm && !matches!(proof.fact(), Fact::Signature { .. })) else {
        // Only generated descriptions contain an article and space.
        // Preserve the spelling of user identifiers.
        let capitalize = |mut s: String| {
            if named_opening(proof, &s) { return s }
            if s.starts_with("when the let ends ") || s.starts_with("the ") || s.starts_with("this ") || s.starts_with("parameter ") || s.starts_with("argument ") || s.starts_with("immutable ") || s.starts_with("mutable ") {
                s[..1].make_ascii_uppercase();
            }
            s
        };
        return (capitalize(explain), capitalize(brief));
    };
    // Never change the case of a user identifier.
    let qualify = |path:&str, s: String, word: bool| {
        let mut text = s;
        if matches!(proof.execution.construction.as_deref(),Some(d) if constructed_members::new_opening(d)) {
            return format!("{path}{}", constructed_members::after_condition(text));
        }
        let article=["The value in ","The value for ","The remaining fields of ","The reference in ",
            "The loop gets ","The result of ","This assignment changes ","Only the Box allocation ",
            "Whether Rust drops ","Dropping ","This test copies ","This test reads "]
            .iter().any(|s|text.starts_with(s));
        if (word || article) && !text.starts_with("Rust ") && !named_opening(proof, &text) {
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
        Fact::Move { .. } | Fact::Copy { .. } => true,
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
        Fact::Handoff { delivery: d } if matches!(d.parcel,Some(Parcel::Success{..})) && d.reborrow.is_some() => false,
        Fact::Handoff { delivery: d }
            if !d.source_side
                && !d.receipt
                && !explain.starts_with("This ")
                && !explain.starts_with("The move ")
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
        Fact::Borrow{to:Some(Destination::Call{..}),..} if proof.execution.input.is_some()=>false,
        Fact::Borrow { loan, to, .. } => {
            loan.receiver.is_none() && !matches!(to, Some(Destination::Place(_)))
        }
        Fact::Result {
            via:
                ResultPath::Portion { .. },
            ..
        } => explain.starts_with("This "),
        Fact::Result {
            via:
                ResultPath::Staged { .. }
                | ResultPath::Prepared { .. }
                | ResultPath::Temporary
                | ResultPath::ForFormatting { .. },
            ..
        } => true,
        Fact::Result { via:ResultPath::Scratch, .. } => true,
        Fact::Result { .. } if matches!(proof.execution.component_move,
            Some(verify::components_in_call::Transfer::Array { .. })) => true,
        Fact::Result { via:ResultPath::Deref{..}, .. } => false,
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
        Fact::Consumed{source,..} if source.name=="the success value from ?"=>true,
        Fact::NoPayload{known:Some(_),..}|Fact::NoPayload{variant:Some(_),..}
            if !proof.execution.moved_string && explain.starts_with("The ")=>true,
        Fact::StorageEnd{initialized:None|Some(false),..}=>true,
        Fact::Drop{decision:DropDecision::Partial{parts},temporary:false,..} if parts.moved=>true,
        Fact::StorageEnd{..} | Fact::NoPayload{..} | Fact::Consumed { .. } | Fact::Drop { .. } | Fact::HeldThrough { .. } => false,
        _ => true,
    };
    (
        qualify(&path, explain, lower),
        qualify(brief_prefix(proof,&path), brief, matches!(proof.fact(),Fact::Consumed{source,..} if source.name=="the success value from ?")
            || !matches!(proof.fact(), Fact::Signature { .. } | Fact::Consumed { .. }
            | Fact::Result{via:ResultPath::Deref{..},..})),
    )
}

// The activation is later than the reservation. An intervening read
// can supply an argument, but another mutable borrow would conflict.
// Allow for the same heading and mutability hint used by standalone().
fn reserved_read(proof: &verify::Proven, loan: &Loan, method: &str, read: &str, receiver: bool)
    -> (String, String)
{
    let name = &loan.source.name;
    let start = format!("{method} reserves a mutable borrow of {name}.");
    let (permission, brief) = if receiver {
        (format!("{read} can read {name}"), format!("{start} {read} can still read {name}."))
    } else {
        (format!("you can read {read}"), format!("{start} You can still read {read}."))
    };
    let full = format!("{start} Until the call starts, {permission}, but another mutable borrow is blocked.");
    let heading = prefix(proof).map_or(0, |p| p.split_whitespace().count());
    let hint = loan.needs_mut.as_ref().map_or(0, |n| 3 + n.split_whitespace().count());
    let fits = |s: &str| heading + hint + s.split_whitespace().count() <= 25;
    if fits(&full) {
        return (full, brief);
    }
    let mut short = permission;
    if !receiver {
        short[..1].make_ascii_uppercase();
    }
    let concise = format!("{start} {short}. Another mutable borrow is blocked.");
    if fits(&concise) { (concise, brief) } else { (brief.clone(), brief) }
}

fn slice_condition(size: &SliceLength, value: bool) -> String {
    let base = format!("the L{} slice", size.line);
    let count = size.count;
    let items = if count == 1 { "element" } else { "elements" };
    match (size.minimum, count, value) {
        (false, 0, true) | (true, 1, false) => format!("{base} is empty"),
        (false, 0, false) | (true, 1, true) => format!("{base} is nonempty"),
        (true, _, true) => format!("{base} has {count}+ {items}"),
        (true, _, false) => format!("{base} has fewer than {count} {items}"),
        (false, _, true) => format!("{base} has {count} {items}"),
        (false, _, false) => format!("{base} doesn’t have exactly {count} {items}"),
    }
}

// Two borrows of one place: name the reference whose borrow ends, and
// what the place is still borrowed through on that side.
fn beside_words(c:&verify::Contrast,two:&verify::Beside,loan:&Loan,kind:&str,ended:&str)->(String,String){
    let p=&loan.source.name;
    let which=two.which(loan);
    let head=match (&c.ended,c.chain_test_line) {
        (_,Some(line))=>format!("When the test on L{line} finds None"),
        (Cue::Enum{choice:Choice::Variant(v),..},_)=>format!("When Rust matches {v}"),
        (Cue::Boolean{..}|Cue::Comparison{..},_)=>
            format!("In the branch where {}",ended.strip_prefix("when ").unwrap_or(ended)),
        (Cue::Enum{choice:Choice::Continue,..},_)=>"When ? succeeds".into(),
        (Cue::Enum{choice:Choice::Residual,..},_)=>"When ? takes the early exit".into(),
        _=>format!("W{}",&ended[1..]),
    };
    let first=format!("{head}, the {kind} borrow of {p} {which} ends.");
    let rest=match &two.remains {
        Some((q,Some(r)))=>format!(" {} stays borrowed through {}.",q.name,r.name),
        Some((q,None))=>format!(" {} stays borrowed.",q.name),
        None=>String::new(),
    };
    let both=format!("{first}{rest}");
    let text=if both.split_whitespace().count()<=25 {both} else {first};
    (text.clone(),text)
}

// Both outcomes are part of one proposition, without an arm
// qualifier that would restrict the mark to one of the outcomes.
fn outcome(cue: &Cue) -> String {
    match cue {
        Cue::Boolean { tested, value } => format!("when {} is {value}", tested.name),
        Cue::Comparison{slice:Some(size),value,..}=>format!("when {}",slice_condition(size,*value)),
        Cue::Comparison{written:Some(test),value:true,..}=>format!("when {test}"),
        Cue::Comparison{written:Some(test),value:false,..}=>format!("when ({test}) is false"),
        Cue::Comparison { value, .. } => format!("when the comparison is {value}"),
        Cue::Enum {
            choice: Choice::Variant(v),
            ..
        } => format!("for {v}"),
        Cue::Enum {
            choice: Choice::Next(v),
            ..
        } => format!("when {}",loop_outcome(v)),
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

// MIR positions include the receiver. Count only the arguments
// inside the parentheses when a written method call was verified.
fn argument_number(proof: &verify::Proven, ordinal: usize) -> usize {
    proof.execution.input.as_ref().and_then(|x| x.written_argument).unwrap_or(ordinal)
}

fn prepared_input(proof: &verify::Proven, arg: &PreparedArgument) -> String {
    if proof.execution.input.as_ref().is_some_and(|x| x.receiver) {
        format!("the receiver of {}", arg.callee)
    } else {
        format!("argument {} of {}", argument_number(proof, arg.argument), arg.callee)
    }
}

// A unary call needs no extra index. If two ordinary arguments could
// be meant, prefer a proved binding, and otherwise retain the slot.
fn call_target(proof:&verify::Proven,callee:&str,i:usize)->String{
    if let Some(input)=&proof.execution.input{
        if let Some(name)=&input.name{
            return format!("{name} in {callee}")
        }
        if input.distinct {return callee.into()}
    }
    format!("argument {} of {callee}", argument_number(proof, i))
}
// A bare function name can receive a move. Only its input has fields.
// Retain a proved parameter name or position when one is available.
fn argument_component(
    proof: &verify::Proven, callee: &str, mut name: String, parts: &[Component],
) -> String {
    if !parts.is_empty() && name == callee &&
        !matches!(parts[0], Component::Variant { arity: 1, .. }) {
        if let Some(input) = &proof.execution.input {
            if input.distinct && input.name.is_none() {
                let role = if input.receiver { "receiver" } else { "argument" };
                name = format!("{callee}’s {role}");
            }
        }
    }
    for part in parts {
        name = match part {
            Component::Field { field, .. } => component_label(field, &name),
            Component::Array { index, .. } => format!("element {index} of {name}"),
            Component::Tuple(index) => component_label(index, &name),
            Component::Variant { variant_name, arity: 1, .. } => {
                format!("the {variant_name} value for {name}")
            }
            Component::Variant { variant_name, field, .. } => {
                variant_label(field, variant_name, &name)
            }
        };
    }
    name
}
fn call_borrow(proof:&verify::Proven,callee:&str,i:usize,kind:LoanKind,source:&str,again:bool)->(String,String){
    let verb=if again{"reborrows"}else{"borrows"};
    let action=if again{"reborrow"}else{"borrow"};
    let (noun,how)=match kind{
        LoanKind::Shared=>(IMMUTABLE,IMMUTABLY),
        LoanKind::Mutable=>("mutable","mutably"),
        LoanKind::Unique=>("unique","uniquely")
    };
    if matches!(proof.fact(),Fact::Borrow{..}){
        match &proof.execution.written {
            Some(verify::Written::Method{method,..})=>return (
                format!("{method} {verb} {source} {how}."),
                format!("{noun} {action} of {source} for {method}.")),
            Some(verify::Written::Index(expr)|verify::Written::Dereference(expr))=>return (
                format!("Rust {verb} {source} {how} for {expr}."),
                format!("{noun} {action} of {source} for {expr}.")),
            Some(verify::Written::ImplicitDeref)=>return (
                format!("Rust {verb} {source} {how} to dereference it."),
                format!("{noun} {action} of {source} for dereferencing.")),
            Some(verify::Written::Coercion)=>return (
                format!("Rust {verb} {source} {how} for the conversion."),
                format!("{noun} {action} of {source} for the conversion.")),
            None=>()
        }
    }
    let callee=proof.execution.input.as_ref().and_then(|s|s.qualified.as_deref()).unwrap_or(callee);
    let target=call_target(proof,callee,i);
    if target==callee || proof.execution.input.as_ref().is_some_and(|x|x.receiver){
        (format!("{callee} {verb} {source} {how}."),format!("{noun} {action} of {source} for {callee}."))
    }else if let Some(name)=proof.execution.input.as_ref()
        .filter(|i|again && i.distinct && matches!(proof.fact(),Fact::Borrow{usage:Some(BorrowUse::Argument{..}),..}))
        .and_then(|i|i.name.as_ref()){
        (format!("{callee} {verb} {source} {how} for {name}."),
         format!("{noun} {action} of {source} for {target}."))
    }else{
        (format!("{target} receives {} {action} of {source}.",with_article(noun)),
         format!("{noun} {action} of {source} for {target}."))
    }
}
// An immutable loan blocks assignment to the borrowed place. It need
// not prevent a method like Cell::set from changing the contents.
fn shared_limits(copy: bool) -> &'static str {
    if copy {
        "Copies allowed. No assignment or mutable borrow."
    } else {
        "No move, assignment or mutable borrow."
    }
}

// A shared borrow still permits calls that only need a shared receiver.
// Keep the holder and the restrictions in both lengths. Never imply
// that calling such a method leaves the contents unchanged.
fn shared_calls(proof: &verify::Proven, start: &str, name: &str, copy: bool) -> String {
    let long = if copy {
        format!("This borrow allows reads, copies and calls through &{name}. You can’t assign to {name} or borrow it mutably.")
    } else {
        format!("This borrow allows reads and calls through &{name}. You can’t move {name}, assign to it or borrow it mutably.")
    };
    let heading = prefix(proof).map_or(0, |s| s.split_whitespace().count());
    let taken = heading + start.split_whitespace().count();
    if taken + long.split_whitespace().count() <= 25 {
        return format!("{start} {long}");
    }
    let (rights, limits) = if copy {
        ("Reads, copies and calls", "No assignment or mutable borrow.")
    } else {
        ("Reads and calls", "No move, assignment or mutable borrow.")
    };
    let short = format!("{rights} through &{name} are allowed. {limits}");
    if !copy && taken + short.split_whitespace().count() <= 25 {
        format!("{start} {short}")
    } else {
        format!("{start} {rights} through &{name} allowed. {limits}")
    }
}

fn pair(proof: &verify::Proven) -> (String, String) {
    let (body_noun, body_start, body_mid) = body_words(proof);
    use Fact::*;
    let noun = |k| match k {
        LoanKind::Shared => IMMUTABLE,
        LoanKind::Unique => "unique",
        LoanKind::Mutable => "mutable",
    };
    let what = |t| match t {
        Category::Value => "value",
        Category::SharedRef => immutable!(" reference"),
        Category::MutRef => "mutable reference",
    };
    if !proof.execution.parts.is_empty(){
        let mut drops=vec![];
        let mut details=vec![];
        let flush=|drops:&mut Vec<&str>,details:&mut Vec<String>|{
            if let Some(last)=drops.pop(){
                let names=if drops.is_empty(){last.to_string()}else{format!("{} and {last}",drops.join(", "))};
                details.push(format!("Rust drops {names}."));
                drops.clear();
            }
        };
        for part in &proof.execution.parts{
            let n=&part.name;
            if !matches!(part.action,PartAction::Drop) || drops.len()==12{flush(&mut drops,&mut details)}
            match part.action{
                PartAction::Drop=>drops.push(n.as_str()),
                PartAction::DropIfSet=>details.push(format!("Rust drops {n} only if it still holds a value.")),
                PartAction::Skip=>details.push(format!("Rust skips {n} because it holds no value.")),
            }
        }
        flush(&mut drops,&mut details);
        if let Fact::Drop{decision:DropDecision::Partial{parts},..}=proof.fact(){
            let name=&parts.skipped.name;
            details.push(if !proof.execution.moved_elements.is_empty(){
                moved_fields(&proof.execution.moved_elements,false,false)
            }else if parts.moved{format!("{name} was moved out.")}else{format!("Rust skips uninitialized {name}.")});
        }
        let s=details.join(" ");
        return (s.clone(),s)
    }
    if let Some(joined)=&proof.execution.joined {return joined.words()}
    match proof.fact(){
        Caption{label:verify::captions::Label::Arm{name,..}} | StorageEnd{place:Named{name,..},..}
            if proof.execution.guard_departure.is_some() =>
            (format!("{name} goes out of scope then."),format!("{name} leaves scope then.")),
        Caption{label:verify::captions::Label::Holding{place,ty,..}}
            if proof.execution.holder_conflict.is_some()=>
                holder::warning(proof,&place.name,false,Some(ty)),
        Caption{label}=>label.words(),
        ReferenceType{place}=>{
            let p=&place.name;
            match &proof.execution.pending_reference {
                Some(binding) if binding.str_slice => {
                    let text = format!("Once bound, {p} holds &str.");
                    (text.clone(), text)
                }
                Some(_) => (
                    format!("The value for {p} is an immutable reference. {p} isn’t in scope until the let ends."),
                    format!("Immutable reference for {p}. {p} isn’t in scope yet."),
                ),
                None => (format!("{p} is an immutable reference."),format!("{p} is an immutable reference.")),
            }
        }
        Shadow{dest,prior,retained,different}=>{
            let new=&dest.name;
            let old=&prior.name;
            let tail=if *different{" A new binding can have a different type.".into()}
                else if *retained{format!(" The hidden {old} still holds a value.")}else{String::new()};
            (format!("This let creates {new}, a new binding that shadows {old}.{tail}"),
                format!("{new} is a new binding. It shadows {old}.{tail}"))
        }
        CopyBehavior{subject,ty,copy,origin}=>{
            let x=&subject.name;
            if *copy && origin == "Copy" && proof.execution.readable_after_copy.is_some() {
                (format!("{x}’s type is Copy, so you can still use {x}."),
                 format!("{x} is Copy: still usable."))
            }else if *copy && origin=="Copy"{
                let why=if matches!(ty.as_str(),"i8"|"i16"|"i32"|"i64"|"i128"|"isize"|"u8"|"u16"|"u32"|"u64"|"u128"|"usize"|"bool"|"f32"|"f64"|"char"){
                    format!("{ty} implements Copy")
                }else{format!("The type of {x} implements Copy")};
                (format!("{why}, so the copy leaves {x} initialized."),
                 format!("{x} has a Copy type. The original stays initialized."))
            }else if *copy{
                (format!("The type of {x} implements Copy."),format!("{x} has a Copy type."))
            }else{
                let t=if matches!(ty.as_str(),"tuple"|"array"){format!("This {ty}")}else{format!("This {ty} value")};
                (format!("{t} isn’t Copy."),if proof.execution.short_reason{format!("{x} isn’t Copy.")}
                 else{format!("{x} has a non-Copy type.")})
            }
        }
        Constructed{passed:Passed{callee,argument,..},variant,tuple,fields,..}=>{
            let value=if *fields==0 {variant.clone()} else if *tuple {format!("{variant}(…)")} else {format!("{variant} {{ … }}")};
            let which = match proof.execution.input.as_ref() {
                Some(verify::CallInput { written_argument: Some(_), distinct: true, .. }) => String::new(),
                _ if *argument == 1 => String::new(),
                _ => format!(" as argument {}", argument_number(proof, *argument)),
            };
            let sentence=format!("{callee} receives {value}{which}.");
            (sentence.clone(),sentence)
        }
        TestRead{source} if !source.id.projection.is_empty()=>(
            format!("This test copies {}. It doesn’t move it.",source.name),
            format!("This test copies {}.",source.name)),
        TestRead{source}=>(
            format!("This test reads {} by copying it. It doesn’t move {}.",source.name,source.name),
            format!("This test copies {}.",source.name)),
        RegionEnd{certificate:end}=>{
            let name=&end.via.name;
            let row=end.line;
            let kind=noun(end.kind);
            (format!("The lifetime Rust inferred for the {kind} reborrow through {name} on L{row} ends here."),
             format!("The inferred lifetime of L{row}’s reborrow through {name} ends here."))
        }
        Consumed{source,recipient,..} if source.name=="the success value from ?"=> {
            let to=recipient.as_ref().map_or(String::new(),|q|format!(" to {}",q.name));
            (format!("The value extracted by ? moves{to}, leaving its old location empty."),format!("Move from the success payload of ?{to}. Old location empty."))
        }
        Consumed{source,mutable,..} if proof.execution.called.is_some()=>{
            let name=&source.name;
            let maker=&proof.execution.called.as_ref().unwrap().maker;
            let until=if *mutable{" until you assign it a new value"}else{""};
            let short=if *mutable{" until reassigned"}else{""};
            (format!("{name} moves to the callable returned by {maker}. You can’t use {name}{until}."),
             format!("{name} moved to the callable returned by {maker}. Unusable{short}."))
        }
        Consumed{source,recipient:None,replaced:false,macro_name:None,..}
            if proof.execution.joined_payload && proof.execution.shared_frontier=>{
                let text=format!("You can’t use {}.",source.name);
                (text.clone(),text)
            }
        Consumed{source,recipient,resource,mutable,replaced,macro_name,..}=>{
            let name=&source.name;
            let value=if *resource{"resource"}else{"value"};
            let to=if proof.execution.iterator_input.is_some() {
                " into the for loop".to_owned()
            }else{
                recipient.as_ref().or(proof.execution.consumed_place.as_ref()).map_or_else(||
                    proof.execution.consumed_call.as_ref().map_or(String::new(),|call|format!(" into {call}")),
                    |p|format!(" to {}", p.name))
            };
            let action=if proof.execution.consumed_place.is_some() || proof.execution.consumed_call.as_deref()==Some("+"){
                format!("{name} moves{to}")
            }else{macro_name.as_ref().map_or_else(||format!("{name}’s {value} has moved{to}"),|m|format!("{m}! moves {name}{to}"))};
            if proof.execution.assignment_order==Some(0) {
                let long=format!("{action}. You can’t use {name} until this assignment gives it a new value.");
                if prefix(proof).is_some_and(|cue|cue.split_whitespace().count()+long.split_whitespace().count()>25) {
                    (format!("{action}. You can’t use {name} until reassignment."),
                     format!("{name} moved{to}. Unusable until reassigned."))
                }else{
                    (long,format!("{name} moved{to}. Unusable until this assignment restores it."))
                }
            }else if *replaced {
                (format!("{action}. The assignment gives {name} a new value."),format!("{name} moved and then replaced."))
            } else {
                let until=if *mutable{" until you assign it a new value"}else{""};
                let short=if *mutable{" until reassigned"}else{""};
                let mut e=format!("{action}. You can’t use {name}{until}.");
                if *mutable && prefix(proof).is_some_and(|s|s.split_whitespace().count()+e.split_whitespace().count()>25){
                    e=format!("{action}. You can’t use {name} until reassignment.");
                }
                if e.split_whitespace().count()>17 {
                    // A moved value remains usable at its destination.
                    // The restriction applies to the former owner.
                    let short_use=if *mutable{" until reassigned"}else{""};
                    e=format!("{name} moves{to}. You can’t use {name}{short_use}.");
                }
                (e,if macro_name.is_some(){format!("{action}. Unusable{short}.")}else{format!("{name} moved{to}. Unusable{short}.")})
            }
        }
        CheckedUse{place,cleanup:Some(_),..}=>(
            format!("If this panic unwinds, cleanup runs no destructor for {} here.",place.name),
            format!("No drop of {} here if this panic unwinds.",place.name)),
        CheckedUse{place,..} if proof.execution.capture_moved.is_some() && proof.execution.drop_regions.is_empty()=>(
            format!("Nothing is left to drop from {} on return.",place.name),
            format!("Nothing left to drop from {} on return.",place.name)),
        CheckedUse{place,..} if proof.execution.drop_regions.is_empty()=>(
            format!("No destructor runs for {} here.",place.name),
            format!("No drop of {}.",place.name)),
        NoPayload{place,..} if proof.execution.moved_string && proof.execution.drop_regions.is_empty() &&
            prefix(proof).is_some_and(|s|s.split_whitespace().count()>8)=>(
            format!("{} leaves scope. Any String was moved out. Nothing dropped.",place.name),
            format!("{} leaves scope. No String left to drop.",place.name)),
        NoPayload{place,..} if proof.execution.moved_string && proof.execution.drop_regions.is_empty()=>(
            format!("{} goes out of scope. Any String it held was moved out, so nothing is dropped.",place.name),
            format!("{} leaves scope. No String left to drop.",place.name)),
        NoPayload{place,known,variant,boxed,..} if proof.execution.drop_regions.is_empty()=>{
            let name=&place.name;
            if *boxed{
                let path=variant.as_ref().map(|v|format!("For the {v} variant, ")).unwrap_or_default();
                let only=if path.is_empty(){"Only"}else{"only"};
                if proof.execution.nonzero_box_payload {
                    (format!("{path}Rust frees the Box allocation for {name} without dropping its contents."),
                     format!("{path}{only} the Box allocation for {name} is freed."))
                } else if variant.is_some() {
                    (format!("{path}Rust drops the Box for {name} without dropping its contents."),
                     format!("{path}{only} the Box for {name} is dropped."))
                } else {
                    (format!("The contents of {name} aren’t dropped."),
                     format!("No drop of {name}’s contents."))
                }
            }else if let (Some(_),Some(part))=(known,variant){
                let text=format!("There’s no {part} left to drop in {name}.");
                (text.clone(),text)
            }else if let Some(v)=variant.as_ref().or(known.as_ref()){
                (format!("The {v} variant of {name} has nothing left to drop."),
                 format!("Nothing to drop in {name}’s {v} variant."))
            }else{
                (format!("{name} goes out of scope. Nothing is left to drop."),
                 format!("{name} leaves scope. Nothing dropped."))
            }
        }
        CheckedUse{place,..}=>(
            format!("The borrow checker still counts the drop of {} as a use. No destructor runs for it here.",place.name),
            format!("The drop of {} counts as a use. No destructor runs for it here.",place.name)),
        NoPayload{place,known:Some(tag),variant:Some(part),..}=>(
            format!("The {tag} variant of {} has no remaining {part} to drop. The drop still counts as a use.",place.name),
            format!("The {tag} variant of {} leaves no {part} to drop. The drop still counts as a use.",place.name)),
        NoPayload{place,known:Some(tag),..}=>(
            format!("{} goes out of scope. Nothing remains to drop from {tag}. Borrow checking still counts a use of {}.",place.name,place.name),
            format!("{} goes out of scope. Nothing left to drop from {tag}. Still counts as a use.",place.name)),
        NoPayload{place,variant:Some(v),boxed:true,..}=>(
            format!("For the {v} variant of {}, Rust drops the Box but skips its payload. The borrow checker still checks the drop.",place.name),
            format!("For {}’s {v} variant, only the Box is dropped. The borrow checker still checks the drop.",place.name)),
        NoPayload{place,variant:Some(v),..}=>(
            format!("The borrow checker checks the drop of {}. The {v} variant has no remaining resource to drop.",place.name),
            format!("{}’s {v} variant has nothing left to drop. The borrow checker checks the drop.",place.name)),
        NoPayload{place,variant:None,boxed:true,..} if proof.execution.nonzero_box_payload=>(
            format!("Rust frees the Box allocation for {} without dropping its contents. This counts as a use of {}.",place.name,place.name),
            format!("Only the Box allocation is freed. This counts as a use of {}.",place.name)),
        NoPayload{place,variant:None,boxed:true,..}=>(
            format!("Rust drops the Box for {} without dropping its contents. This counts as a use of {}.",place.name,place.name),
            format!("Only the Box is dropped. This counts as a use of {}.",place.name)),
        NoPayload{place,variant:None,..}=>(
            format!("{} leaves scope. Nothing to drop. Borrow checking still counts a use.",place.name),
            format!("{} leaves scope. Nothing dropped. Still a use for borrow checking.",place.name)),
        Handoff{delivery} if proof.execution.destructuring=>match (&delivery.origin,&delivery.destination){
            (ItemOrigin::Binding{place,mode:Pass::Move},Recipient::Binding{dest,..}) if
                delivery.source_side && delivery.reborrow.is_some() && place.ty==Category::MutRef && dest.ty==Category::MutRef=>(
                format!("{}’s reference moves. {} now points to the same value.",place.name,dest.name),
                format!("Move {}’s reference for {}.",place.name,dest.name)),
            (ItemOrigin::Projection{part,..},Recipient::Binding{dest,..}) if delivery.extracted && delivery.mode==Pass::Move=>(
                format!("This assignment moves {} to {}.",part.name,dest.name),
                format!("Move {} to {}.",part.name,dest.name)),
            _=>handoff(delivery,proof),
        },
        Handoff{delivery}=>handoff(delivery,proof),
        BreakInputs{alternatives:b,..}=>{
            let name=&b.dest.name;
            let subject=if !b.some{format!("The value for {name}")}
                else if b.string{format!("The String in {name}")}
                else{format!("The Some payload of {name}")};
            let names=b.input.iter()
                .map(|v|v.name.as_str()).collect::<Vec<_>>().join(" or ");
            let words=format!("{subject} comes from moving {names}.");
            (words.clone(),words)
        }
        Copy{source,to:Destination::Unspecified,..} if proof.execution.copy_again.is_some()=>(
            format!("This copies the value in {} again.",source.name),
            format!("Copy from {} again.",source.name)),
        Move{source,to:Destination::Unspecified,..} if proof.execution.prior_transfer.is_some()=>{
            let (line,to)=proof.execution.prior_transfer.as_ref().unwrap();
            (format!("{} already moved to {to} on L{line}.",source.name),
             format!("{} already moved to {to} on L{line}.",source.name))
        }
        Move{source,to:Destination::Unspecified,..}=>(
            format!("Move from {}.",source.name),
            format!("Move from {}.",source.name)),
        Copy{source,to:Destination::Unspecified,..} if source.ty==Category::Value && source.name.starts_with("the ")=>(
            format!("This copies {}.",source.name),format!("Copy from {}.",source.name)),
        Copy{source,to:Destination::Unspecified,..}=>(
            format!("This copies the {} in {}.",what(source.ty),source.name),
            format!("Copy from {}.",source.name)),
        Copy{source,to:Destination::Call{argument:2,..},..} if matches!(proof.execution.written,Some(verify::Written::Index(_)))=>{
            let Some(verify::Written::Index(expr))=&proof.execution.written else{unreachable!()};
            (format!("{expr} uses a copy of {}.",source.name),format!("Copy of {} for {expr}.",source.name))
        }
        Move{source,to,..}|Copy{source,to,..}=>{
            let verb=if matches!(proof.fact(),Move{..}){"Move"}else{"Copy"};
            let from=&source.name;
            let subject=match source.ty{
                Category::Value=>from.clone(),
                t=>format!("the {} in {from}",what(t)),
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
                Destination::Call{for_loop:true,..}=>"the for loop".into(),
                Destination::Call{explicit_drop:true,..}=>"drop".into(),
                Destination::Call{..} if proof.execution.addition=>"+".into(),
                Destination::Call{callee,argument,..}=>call_target(proof,callee,*argument),
                Destination::Capture{closure,..}=>format!("the closure in {}",closure.name),
                Destination::Place(p)=>p.name.clone(),
                Destination::Return if proof.execution.initializer.is_some()=>proof.execution.initializer.clone().unwrap(),
                Destination::Return if proof.execution.poll.is_some()=>"the future’s output".into(),
                Destination::Return=>"the return value".into(),
            };
            (format!("{verb} from {subject} to {target}."),format!("{verb} from {from} to {target}."))
        }
        Parameter{dest,part:Some(field),..}=>{
            let number=field.arg;
            let start=if field.last_input && field.arrival.is_some(){format!("Argument {number} comes from the caller. ")}else{field.arrival.map_or(String::new(),|ty|format!(
                "The caller passes {} as argument {number}. ",with_article(what(ty))))};
            let arg=if field.index{
                let p=if field.indirect{"behind"}else{"of"};
                format!("{} {p} argument {number}",field.field)
            }else if field.indirect{format!("field {} behind argument {number}",field.field)}
            else{component_label(&field.field,&format!("argument {number}"))};
            let end=if field.last_input{" Last direct use of the incoming reference."}else{""};
            let short=if field.last_input{" Last direct use of the incoming reference."}else{""};
            let name=&dest.name;
            if field.borrowed{
                let what=with_article(what(dest.ty));
                (format!("{start}{name} receives {what} to {arg}.{end}"),
                 format!("{start}{name} receives {what} to {arg}.{short}"))
            }else{
                let verb=if field.copied{"Copy"}else{"Move"};
                (format!("{start}{verb} {arg} into {name}.{end}"),format!("{start}{verb} {arg} into {name}.{short}"))
            }
        }
        Parameter{dest,part:None,wild:true}=>(
            format!("The caller passes {} as {}. The _ pattern binds no name.",with_article(what(dest.ty)),dest.name),
            format!("{1} receives {0}. The _ pattern binds no name.",with_article(what(dest.ty)),dest.name)),
        Parameter{dest,part:None,..} if dest.name.starts_with("parameter ")=>(
            format!("The caller passes {} as {}.",with_article(what(dest.ty)),dest.name),
            format!("{1} receives {0}.",with_article(what(dest.ty)),dest.name)),
        Parameter{dest,part:None,..}=>(
            format!("{} receives {} from the caller.",dest.name,with_article(what(dest.ty))),
            format!("{1} receives {0}.",with_article(what(dest.ty)),dest.name)),
        Yielded{source,dest,..} if proof.execution.element=>(
            format!("{} gets {} to the next element of {}.",dest.name,with_article(what(dest.ty)),source.name),
            format!("{} gets {} into {}.",dest.name,with_article(what(dest.ty)),source.name)),
        Yielded{source,dest,kind_of_input,adapter,..}=>{
            let over=match adapter{
                Some(name)=>format!("{name}’s result for {}",source.name),
                None=>format!("{}{}",if *kind_of_input==LoanKind::Mutable {"&mut "}else{"&"},source.name),
            };
            (format!("{} receives the {} yielded by the iterator over {over}.",dest.name,what(dest.ty)),
             format!("{1} gets the {0} from iterating over {over}.",what(dest.ty),dest.name))
        }
        MacroInput{mac,purpose,loan,producer,arg,..}=>{
            let src=producer.as_ref().map_or_else(||loan.source.name.clone(),|s|format!("{s}’s result"));
            let side=if *arg==0{"left"}else{"right"};
            match purpose{
                MacroUse::Formatting=>(
                    format!("{mac}! borrows {src} {IMMUTABLY} for formatting."),
                    format!("{mac}! borrows {src} {IMMUTABLY}.")),
                MacroUse::Comparison if producer.is_some()=>(
                    format!("{mac}! compares {src} by immutable reference on the {side}."),
                    format!("{mac}! compares {src} by immutable reference on the {side}.")),
                MacroUse::Comparison=>(
                    format!("The {side} input to the {mac}! comparison receives an {IMMUTABLE} reborrow of {src}."),
                    format!("The {side} input gets an {IMMUTABLE} reborrow of {src}.")),
                MacroUse::Failure=>(
                    format!("The failure report takes another {IMMUTABLE} reborrow of {src}."),
                    format!("The failure report reborrows {src} {IMMUTABLY}.")),
            }
        }
        Relay{mode,callee,receiver,argument,..}=>{
            let target=if proof.execution.addition && matches!(mode,RelayMode::Direct(_)){
                "+".to_owned()
            }else{call_target(proof,receiver,*argument)};
            match mode{
                RelayMode::Tested{literal,..}=>(
                    format!("The comparison with {literal:?}, if reached, reborrows {callee}’s result."),
                    format!("The test against {literal:?} reborrows {callee}’s result.")),
                RelayMode::Compared{mac,side,..}=>{
                    let which=if *side==0{"left"}else{"right"};
                    let from = match &proof.execution.written {
                        Some(verify::Written::Index(code) | verify::Written::Dereference(code)) => code.clone(),
                        _ => format!("{callee}’s result"),
                    };
                    (format!("The {which} side of {mac}! uses an {IMMUTABLE} reborrow of {from}."),
                     format!("The {which} side of {mac}! reborrows {from}."))
                }
                RelayMode::Invoked{kind,..}=>(
                    format!("The closure call uses {} reborrow of {callee}’s result.",with_article(noun(*kind))),
                    format!("The closure reborrows {callee}’s result ({}).",noun(*kind))),
                RelayMode::ForLoop(how)|RelayMode::QuestionMark(how)=>{
                    let where_to=if matches!(mode,RelayMode::ForLoop(..)){"the for loop"}else{"the ? operator"};
                    let (verb,action)=match how{
                        Pass::Move=>("moves","Move from"),
                        Pass::Copy=>("is copied","Copy from"),
                        Pass::ByValue=>("goes","Transfer of"),
                    };
                    (format!("The result of {callee} {verb} to {where_to}."),
                     format!("{action} {callee}’s result to {where_to}."))
                }
                // Vec<T> to [T] and String to str. Both are slices.
                // A method on a reference may peel more than one layer,
                // so prefixing the receiver with one star is insufficient.
                RelayMode::Lent{kind,deref:true} if proof.execution.adjustment.as_ref().is_some_and(|a|a.standard)=>{
                    let from = match (&proof.execution.written, &proof.execution.adjustment) {
                        (Some(verify::Written::Method{receiver,..}),_) => format!("the slice from {receiver}"),
                        (_, Some(verify::Adjustment{slice_owner: Some(owner),..})) => format!("the slice from {}",owner.name),
                        _ => "the resulting slice".to_owned(),
                    };
                    let recipient=if proof.execution.addition{"+"}else{receiver};
                    let (full, mut brief) = call_borrow(proof,recipient,*argument,*kind,&from,true);
                    if proof.string_coercion() {
                        // This phrase starts with the borrow kind. The outer
                        // path qualifier applies to "Coercion", never "Deref".
                        brief[..1].make_ascii_uppercase();
                        (format!("Rust uses Deref to coerce &String to &str. {full}"),
                         format!("Coercion from &String to &str via Deref. {brief}"))
                    } else {
                        (full, brief)
                    }
                }
                RelayMode::Reborrow{kind,..}|RelayMode::Lent{kind,deref:true}
                    if matches!(proof.execution.written,Some(verify::Written::Index(_)|verify::Written::Dereference(_)|verify::Written::Method{..}))
                    && (matches!(mode,RelayMode::Lent{..}) || !proof.execution.adjustment.as_ref().is_some_and(|a|a.standard))=>{
                    let from=match proof.execution.written.as_ref().unwrap(){
                        verify::Written::Index(expr)|verify::Written::Dereference(expr)=>expr.clone(),
                        verify::Written::Method{receiver,..}=>format!("*{receiver}"),
                        verify::Written::Coercion|verify::Written::ImplicitDeref=>format!("{callee}’s result")
                    };
                    call_borrow(proof,receiver,*argument,*kind,&from,true)
                }
                RelayMode::Reborrow{source,kind,target:ty}=>{
                    if proof.execution.addition && *kind==LoanKind::Shared &&
                        ty.as_deref()==Some("str") && proof.execution.adjustment.as_ref().is_some_and(|a|
                            a.standard && a.slice_owner.as_ref()==Some(source)){
                        return (format!("+ receives a reborrow of {}’s contents as &str.",source.name),
                            format!("Reborrow of {}’s contents as &str for +.",source.name))
                    }
                    if proof.execution.adjustment.as_ref().is_some_and(|a|a.standard) &&
                        proof.execution.input.as_ref().is_some_and(|a|a.receiver){
                        let words=call_borrow(proof,receiver,*argument,*kind,&source.name,false);
                        if proof.execution.iterator_branch {
                            return (format!("{} The result of {receiver} moves to the for loop.",words.0),
                                format!("{} Move from {receiver}’s result to the for loop.",words.1))
                        }
                        return words
                    }
                    let recipient=if proof.execution.addition{"+".into()}
                        else if callee==receiver{format!("the next {receiver} call")}else{receiver.clone()};
                    // Only identify the sole input here. With another
                    // operand (e.g. a fallback reference) rustc proves
                    // a reborrow of the result, not its origin in self.
                    let from=match ty {
                        Some(ty)=>format!("the {ty} reached through {}",source.name),
                        None if proof.execution.relay_inputs == Some(1) =>
                            format!("{callee}’s result for {}",source.name),
                        None => format!("{callee}’s result"),
                    };
                    call_borrow(proof,&recipient,*argument,*kind,&from,true)
                }
                RelayMode::Method{source,how}=>{
                    let (verb,action)=match how{
                        Pass::Copy=>("is copied","Copy from"),
                        Pass::Move=>("moves","Move from"),
                        Pass::ByValue=>("goes","Transfer of"),
                    };
                    if proof.execution.addition {
                        let sum=format!("the result of + with {}",source.name);
                        return (format!("The result of + with {} {verb} to {target}.",source.name),
                            format!("{action} {sum} to {target}."))
                    }
                    let explain=if *how==Pass::Move && proof.execution.input.as_ref().is_some_and(|i|i.receiver) {
                        if proof.execution.name_returned_value && callee != receiver {
                            let words=format!("{receiver} takes ownership of the value {callee} returned.");
                            return (words.clone(),words);
                        }
                        format!("{receiver} takes ownership of {callee}’s result for {}.",source.name)
                    }else{format!("The {callee} result for {} {verb} to {target}.",source.name)};
                    (explain,format!("{action} {callee}’s result for {} to {target}.",source.name))
                }
                RelayMode::Lent{kind,deref}=>{
                    call_borrow(proof,receiver,*argument,*kind,&format!("{callee}’s result"),*deref)
                }
                RelayMode::Packed{parts,how}=>{
                    let at = argument_component(proof, receiver, target, parts);
                    let (verb,action)=match how{Pass::Move=>("moves","Move from"),Pass::Copy=>("is copied","Copy from"),Pass::ByValue=>("goes","Transfer of")};
                    (format!("The result of {callee} {verb} into {at}."),format!("{action} {callee}’s result into {at}."))
                }
                RelayMode::Direct(Pass::Move)=>(
                    format!("The result of {callee} moves to {target}."),
                    format!("Move from {callee}’s result to {target}.")),
                RelayMode::Direct(Pass::Copy)=>(
                    format!("The result of {callee} is copied to {target}."),
                    format!("Copy from {callee}’s result to {target}.")),
                RelayMode::Direct(Pass::ByValue)=>(
                    format!("The result of {callee} goes to {target}."),
                    format!("{callee}’s result goes to {target}.")),

            }
        }
        Constant{dest,..}=>(
            format!("A constant goes into {}.",dest.name),
            format!("{} receives a constant.",dest.name)),
        Result{via:ResultPath::FormattedReturn,..}=>(
            format!("{body_start} returns the String that format! builds."),
            "The formatted String is returned.".into()),
        Result{via:ResultPath::VectorReturn,..}=>(
            format!("{body_start} returns the Vec that vec! builds."),
            "The new Vec is returned.".into()),
        Result{callee,via:ResultPath::IntegerCast{ty,..},..}=>(
            format!("The return value is the result of {callee} cast to {ty}."),
            format!("{callee}’s result is returned as {ty}.")),
        Result{callee,dest,via:ResultPath::ForFormatting{formatting,..}}=>(
            format!("This temporary receives the {} returned by {callee} for {}! to borrow {IMMUTABLY}.",what(dest.ty),formatting.mac),
            format!("{}! borrows {callee}’s temporary result {IMMUTABLY}.",formatting.mac)),
        Result{callee,dest,via:ResultPath::Prepared{..}}=>{
            let t=proof.execution.result_type.as_deref().unwrap_or(what(dest.ty));
            (format!("The {t} from {callee} goes into {}.",dest.name),
                format!("{callee} supplies the {t} for {}.",dest.name))
        }
        Result{dest,via:ResultPath::Deref{receiver,target,..},..}=>{
            let kind=if dest.ty==Category::MutRef{"mutable"}else{IMMUTABLE};
            let how=if dest.ty==Category::MutRef{"DerefMut"}else{"Deref"};
            let src=receiver.as_ref().map_or("this expression",|s|s.name.as_str());
            let ty=target.as_ref().map(|t|format!(" to {t}")).unwrap_or_default();
            (format!("Rust calls {how} on {src} and gets {} reference{ty}.",with_article(kind)),
             format!("{how} on {src} returns {} reference{ty}.",with_article(kind)))
        }
        Result{via:ResultPath::EarlyReturn{moves_parse_error:true,..},..}=>(
            "? moves the error into the Err returned to the caller.".into(),
            "? moves the error into the returned Err.".into()),
        Result{via:ResultPath::EarlyReturn{family,..},..}=>match *family{
            "Result"=>("? returns an error to the caller.".into(),"? returns Err.".into()),
            "Option"=>("? returns None to the caller.".into(),"? returns None.".into()),
            _=>("? produces the return value and exits early.".into(),"? returns early.".into()),
        },
        Result{callee,dest,via:ResultPath::Scratch}=>{
            let t=proof.execution.result_type.as_deref().unwrap_or(what(dest.ty));
            if let Some(verify::Written::Index(expr) | verify::Written::Dereference(expr)) = &proof.execution.written {
                (format!("Rust uses a temporary {t} to access {expr}."),
                 format!("Temporary {t} for {expr}."))
            } else {
                (format!("This call to {callee} produces a temporary {t}."),
                 format!("{callee} returns a temporary {t}."))
            }
        }
        Result{callee,dest,via:ResultPath::Temporary}=>(
            format!("This temporary receives the {} returned by {callee}.",what(dest.ty)),
            format!("This temporary holds {callee}’s result.")),
        Result{callee,dest,via:ResultPath::WithInputs{producer,how,first,second}}=>{
            let (verb,action)=match how{
                Pass::Move=>("moved into","move"),
                Pass::ByValue=>("passed to","pass"),
                Pass::Copy=>("copied to","copy"),
            };
            let (what_from,args)=if let Some(second)=second{
                let from=if proof.execution.addition_input{"separate results of +".to_owned()}else{format!("separate {producer} results")};
                (from,format!("parameters {} and {}",first.argument,second.argument))
            }else{
                let input=if proof.execution.addition_input{"the result of +".into()}
                    else if callee==producer{format!("another {producer} result")}else{format!("{producer}’s result")};
                (input,call_target(proof,callee,first.argument))
            };
            let output=if dest.ty==Category::Value{"return value"}else{what(dest.ty)};
            if proof.execution.addition {
                let args=if second.is_some(){args}else{"+".to_owned()};
                let result=if dest.ty==Category::Value{"result"}else{output};
                return (format!("{} gets the {result} of +, with {what_from} {verb} {args}.",dest.name),
                    format!("{} gets the result of + ({action} {what_from} to {args}).",dest.name))
            }
            (format!("{} receives {callee}’s {output}, with {what_from} {verb} {args}.",dest.name),
             format!("{} gets {callee}’s result ({action} {what_from} to {args}).",dest.name))
        }
        Result{dest,via:ResultPath::Staged{copy,assignment,..},..} if proof.execution.addition=>{
            let name=&dest.name;
            match assignment{
                Some(Reassignment::Replaced{..})=>(
                    format!("The replacement String from + moves to {name}."),
                    format!("Move from the result of + to {name} as a replacement.")),
                Some(Reassignment::Restored{..})=>(
                    format!("The String from + moves to {name}, reinitializing it."),
                    format!("{name} is initialized again with a move from the result of +.")),
                None=>{
                    let (verb,action)=if *copy{("is copied","Copy")}else{("moves","Move")};
                    (format!("The result of + {verb} to {name}."),format!("{action} from the result of + to {name}."))
                }
            }
        }
        Result{callee,dest,via:ResultPath::Staged{assignment:Some(Reassignment::Replaced{..}),..}}=>(
            format!("The replacement String returned by {callee} moves to {}.",dest.name),
            format!("Move from {callee}’s result to {} as a replacement.",dest.name)),
        Result{callee,dest,via:ResultPath::Staged{assignment:Some(Reassignment::Restored{..}),..}}=>(
            format!("The String returned by {callee} moves to {}, reinitializing it.",dest.name),
            format!("{} is initialized again with a move from {callee}’s result.",dest.name)),
        Result{callee,dest,via:ResultPath::Staged{copy,..}}=>{
            let (verb,action)=if *copy{("is copied","Copy")}else{("moves","Move")};
            (format!("The {} returned by {callee} {verb} to {}.",what(dest.ty),dest.name),
                format!("{action} from {callee}’s result to {}.",dest.name))
        }
        Result{dest,via:ResultPath::Portion{source,mode,..},..}=>{
            let (verb,noun,action,prep)=match mode{
                Extraction::Move=>("moves","".into(),"Move from","to"),
                Extraction::Copy=>("copies","".into(),"Copy from","to"),
                Extraction::Borrow=>("stores",format!("{} to ",with_article(what(dest.ty))),"Borrow of","for"),
            };
            let into=if *mode==Extraction::Borrow{"in"}else{"to"};
            let item=proof.execution.operator_place.as_ref().unwrap_or(&source.name);
            let text=format!("This {verb} {noun}{item} {into} {}.",dest.name);
            let explain=if *mode==Extraction::Borrow && prefix(proof)
                .is_some_and(|cue|cue.split_whitespace().count()+text.split_whitespace().count()>25) {
                format!("{} receives {noun}{item}.",dest.name)
            } else {
                text
            };
            proof.execution.through.as_deref()
                .and_then(|old| through_receipt(proof, old, item))
                .unwrap_or_else(|| (explain,format!("{action} {item} {prep} {}.",dest.name)))
        }
        Result{dest,callee,via:ResultPath::Projection{path,mode,..}}=>{
            let mut part=format!("{callee}’s result");
            for p in path{
                part=match p{
                    Part::Deref=>format!("the value behind {part}"),
                    Part::Field(field)=>component_label(field,&part),
                    Part::Element(index)=>format!("element {index} of {part}"),
                };
            }
            let (taken,action)=match mode {
                Extraction::Borrow=>(format!("{} to",with_article(what(dest.ty))),"Borrow of"),
                Extraction::Move if dest.ty != Category::Value =>
                    (format!("the {} moved from",what(dest.ty)),"Move from"),
                Extraction::Move=>("ownership of".to_owned(),"Move from"),
                Extraction::Copy=>("a copy of".to_owned(),"Copy from"),
            };
            let prep=if *mode==Extraction::Borrow{"for"}else{"to"};
            (format!("{} gets {taken} {part}.",dest.name),
             format!("{action} {part} {prep} {}.",dest.name))
        }
        Result{dest,callee,via:ResultPath::Payload{field,arity,copy,inner,..}}=>{
            let mut payload=if *arity==1 {"the payload".to_owned()}else{format!("field {field}")};
            for f in inner {payload=component_label(f,&payload)}
            let (receipt,action)=if *copy {
                (format!("a copy of {payload} from"),"Copy")
            }else if dest.ty!=Category::Value {
                (format!("the {} moved from {payload} of",what(dest.ty)),"Move")
            }else{
                (format!("ownership of {payload} from"),"Move")
            };
            (format!("{} receives {receipt} {callee}’s result.",dest.name),
                format!("{action} from {payload} in {callee}’s result to {}.",dest.name))
        }
        Result{dest,via:ResultPath::Selection(_),..} if proof.execution.indexed_owner.is_some()=>{
            let p=proof.execution.indexed_owner.as_ref().unwrap();
            let kind=with_article(what(dest.ty));
            if dest.id.local==rustc_middle::mir::RETURN_PLACE{
                indexed_receipt(proof, (format!("{body_start} returns {kind} into {p}."),format!("Return {kind} into {p}.")))
            }else{
                (format!("{} now holds {kind} into {p}.",dest.name),format!("{} gets {kind} into {p}.",dest.name))
            }
        }
        Result{dest,via:ResultPath::Selection(s),..}=>{
            let action=match s.operation {ProjectionCall::Index=>"indexing",ProjectionCall::Deref=>"dereferencing"};
            let p=&s.input.name;
            let d=&dest.name;
            if s.reborrow && dest.id.local==rustc_middle::mir::RETURN_PLACE{
                if let Some(item) = &proof.execution.operator_place {
                    let kind = with_article(what(dest.ty));
                    return indexed_return(proof, &kind, item)
                }
                (format!("{body_start} returns {} by reborrowing the result of {action} {p}.",with_article(what(dest.ty))),
                 format!("The return value reborrows the result of {action} {p}."))
            }else if s.reborrow {
                (format!("{d} gets {} by reborrowing the result of {action} {p}.",with_article(what(dest.ty))),
                 format!("{d} reborrows the result of {action} {p}."))
            } else {
                (format!("{d} gets a copy of the value selected by {action} {p}."),
                 format!("{d} gets a copy by {action} {p}."))
            }
        }
        Result{dest,via:ResultPath::Whole,..} if proof.execution.called.is_some()=>{
            let maker=&proof.execution.called.as_ref().unwrap().maker;
            let (a,b)=if dest.id.local==rustc_middle::mir::RETURN_PLACE{
                (format!("{body_start} returns the call’s result."),"The call’s result is returned.".to_string())
            }else{
                (format!("{} receives the call’s result.",dest.name),format!("{} gets the call’s result.",dest.name))
            };
            (format!("Rust borrows the callable returned by {maker} immutably until the call returns. The temporary goes out of scope. {a}"),
             format!("Immutable borrow of {maker}’s result until the call returns. The temporary leaves scope. {b}"))
        }
        Result{callee,dest,via:ResultPath::Whole} if proof.execution.creation && dest.id.local!=rustc_middle::mir::RETURN_PLACE=>(
            format!("{} receives the future returned by {callee}. Its body runs only when polled.",dest.name),
            format!("{} receives {callee}’s future. It runs when polled.",dest.name)),
        Result{callee,dest,via:ResultPath::Whole} if proof.execution.poll.is_some() && dest.id.local==rustc_middle::mir::RETURN_PLACE && dest.components.is_empty()=>(
            format!("The result of {callee} becomes the future’s output."),
            format!("The future returns {callee}’s result.")),
        Result{dest,via:ResultPath::Whole,..} if proof.execution.addition && dest.components.is_empty()=>{
            let s=if dest.id.local==rustc_middle::mir::RETURN_PLACE {
                let owner=if proof.execution.closure_result{"closure"}else{"function"};
                format!("The {owner} returns the result of +.")
            }else{format!("{} gets the result of +.",dest.name)};
            (s.clone(),s)
        }
        Result{callee,dest,via:ResultPath::Whole} if dest.id.local==rustc_middle::mir::RETURN_PLACE && dest.components.is_empty()=>(
            format!("The call to {callee} supplies {body_mid}’s return value."),
            format!("{callee}’s result is returned.")),
        Result{callee,dest,via:ResultPath::Whole} if !dest.components.is_empty() && dest.name.contains(' ')=>(
            format!("The result of {callee} goes into {}.",dest.name),
            format!("{} gets {callee}’s result.",dest.name)),
        Result{callee,dest,via:ResultPath::Reborrow}=>(
            format!("{} gets {} by reborrowing {callee}’s result.",dest.name,with_article(what(dest.ty))),
            format!("{} gets a reborrow of {callee}’s result.",dest.name)),
        Result{callee,dest,via:ResultPath::Whole} if proof.execution.supplied.is_some()=>{
            let d=&dest.name;
            if let Some((_,_,variant))=&proof.execution.supplied.as_ref().unwrap().variant {
                (format!("{d} receives the {} returned by {callee}({variant}).",what(dest.ty)),
                 format!("{d} gets the result of {callee}({variant})."))
            } else {
                (format!("{d} receives the {} returned by {callee}, called with a closure that captures nothing.",what(dest.ty)),
                 format!("{d} gets the result of calling {callee} with a noncapturing closure."))
            }
        }
        Result{callee,dest,via:ResultPath::Whole}=>(
            format!("{} receives the {} returned by {callee}.",dest.name,what(dest.ty)),
            format!("{} gets {callee}’s result.",dest.name)),
        Borrow{usage:Some(BorrowUse::Returned{holder,kind,..}),..}=>(
            format!("{body_start} returns {} reborrow through {}.",with_article(noun(*kind)),holder.name),
            format!("The caller receives {} reborrow through {}.",with_article(noun(*kind)),holder.name)),
        GuardView{binding,copy,..}=>{
            let x=&binding.name;
            if *copy{
                (format!("The guard borrows the value matched by {x} immutably. You can’t assign to {x} inside the guard."),
                 format!("In the guard, {x} is immutably borrowed. No assignment to {x}."))
            }else{
                (format!("The guard borrows the value matched by {x} immutably. You can’t move {x} or assign to it inside the guard."),
                 format!("The guard’s immutable borrow prevents moving or reassigning {x}."))
            }
        }
        Borrow{loan,usage:Some(BorrowUse::Guard{binding,..}),..} if proof.execution.guard_copy.is_some()=>{
            let x=&loan.source.name;
            (format!("The guard borrows {x} immutably. You can’t reassign {x} during the guard. If it succeeds, {binding} gets a copy of {x}."),
             format!("The guard’s immutable borrow prevents reassigning {x}. If it succeeds, {binding} gets a copy of {x}."))
        }
        Borrow{loan,usage:Some(BorrowUse::Guard{binding,..}),..} if &loan.source.name==binding=>(
            format!("The guard borrows {binding} immutably. You can’t reassign {binding} during the guard."),
            format!("The guard’s immutable borrow prevents reassigning {binding}.")),
        Borrow{loan,usage:Some(BorrowUse::Guard{binding,..}),..}=>{
            let full=if loan.source.id.projection.is_empty(){
                format!("The guard borrows {} immutably for {binding}. You can’t reassign {} during the guard.",loan.source.name,loan.source.name)
            }else{
                format!("The guard’s immutable borrow of {} for {binding} prevents reassignment.",loan.source.name)
            };
            let brief=format!("The guard borrows {} {IMMUTABLY} for {binding}, preventing reassignment.",loan.source.name);
            if fits_heading(proof,&full,&brief){(full,brief)}else{(brief.clone(),brief)}
        }
        Borrow{loan:Loan{via:Some(via),..},..}=>(
            format!("Rust reborrows {} through the temporary {IMMUTABLE} reference.",via.base.name),
            format!("The temporary reborrows {} {IMMUTABLY}.",via.base.name)),
        Borrow{loan,usage:Some(BorrowUse::Assertion{mac,operand,reborrow,..}),..}=>{
            let side=if *operand==0 {"left"}else{"right"};
            let p=&loan.source.name;
            if *reborrow {
                (format!("{mac}! borrows {p} {IMMUTABLY} and reborrows it for the {side} operand of the comparison."),
                    format!("{mac}! borrows {p} {IMMUTABLY}. The {side} operand reborrows it."))
            }else{
                (format!("{mac}! borrows {p} {IMMUTABLY} and copies its value for the {side} operand."),
                    format!("{mac}! borrows {p} {IMMUTABLY} and copies the {side} operand."))
            }
        }
        Borrow{loan,usage:Some(BorrowUse::Index(v)),..} if matches!(proof.execution.written,Some(verify::Written::Index(_)))=>{
            let Some(verify::Written::Index(expr))=&proof.execution.written else{unreachable!()};
            let (p,h)=(&loan.source.name,&v.recipient.name);
            let (kind,how)=if loan.kind==LoanKind::Shared{(IMMUTABLE,IMMUTABLY)}else{("mutable","mutably")};
            if let Some(part)=&proof.execution.operator_place {
                let start=format!("Rust borrows {p} {how} for {expr}.");
                let short=format!("{kind} borrow of {p} for {expr}.");
                let (full,brief)=if matches!(v.selection.selected.projection.as_slice(),[crate::facts::EndProjection::Deref]) {
                    (format!("{start} The match receives an {IMMUTABLE} reborrow of the slice {expr}."),
                     format!("{short} An {IMMUTABLE} reborrow of {expr} for the match."))
                }else{
                    let action=if matches!(v.selection.selected.projection.last(),Some(crate::facts::EndProjection::Deref)){"reborrow"}else{"borrow"};
                    (format!("{start} Rust then {action}s {part} {how}."),
                     format!("{short} Then {} {action} of {part}.",with_article(kind)))
                };
                if prefix(proof).map_or(0,|cue|cue.split_whitespace().count())+full.split_whitespace().count()>25 {
                    return (start,short)
                }
                return (full,brief)
            }
            if proof.execution.index_copy {
                return (format!("Rust borrows {p} {IMMUTABLY} to copy {expr} into {h}."),
                        format!("Immutable borrow of {p} to copy {expr} into {h}."))
            }
            (format!("Rust borrows {p} {how} for {expr} to supply {h}."),
             format!("{kind} borrow of {p} for {expr} to supply {h}."))
        }
        Borrow{loan,usage:Some(BorrowUse::Index(v)),to:Some(Destination::Call{callee,argument,..}),..}=>(
            format!("{} receives {} reference to {} for {}.",call_target(proof,callee,*argument),with_article(noun(loan.kind)),loan.source.name,v.recipient.name),
            format!("{} is borrowed for {} via {callee} ({}).",loan.source.name,v.recipient.name,noun(loan.kind))),
        Borrow{loan,usage:Some(BorrowUse::Loop{..}),..}=>(
            format!("Rust takes {} reference to {} for this loop’s iterator.",with_article(noun(loan.kind)),loan.source.name),
            format!("Iteration borrows {1} ({0}).",noun(loan.kind),loan.source.name)),
        Borrow{loan,usage:Some(BorrowUse::Argument{second:Some(_),kind,..}),to:Some(Destination::Call{callee,argument,..}),..}=>{
            let (first,next)=(noun(loan.kind),noun(*kind));
            let p=&loan.source.name;
            if matches!(proof.execution.written,Some(verify::Written::Coercion)){
                return (
                    format!("Rust takes {} reference to {p} and makes {} reborrow for the conversion.",with_article(first),with_article(next)),
                    format!("{p} borrowed ({first}), then reborrowed for the conversion ({next})."))
            }
            let to=call_target(proof,callee,*argument);
            let mut sentence=format!("Rust takes {a_first} reference to {p} and passes {a_next} reborrow to {to}.",
                a_first=with_article(first),a_next=with_article(next));
            if prefix(proof).is_some_and(|s|s.split_whitespace().count()+sentence.split_whitespace().count()>25){
                let how=match loan.kind{
                    LoanKind::Shared=>"immutably",LoanKind::Mutable=>"mutably",
                    LoanKind::Unique=>"with a unique immutable borrow",
                };
                sentence=format!("Rust borrows {p} {how} and passes {} reborrow to {to}.",with_article(next));
            }
            (sentence,format!("{p} borrowed ({first}), then reborrowed for {to} ({next})."))
        }
        Borrow{loan,usage:Some(BorrowUse::Return{second:Some(_),kind,..}),..}=>{
            let (first,next)=(noun(loan.kind),noun(*kind));
            let p=&loan.source.name;
            (format!("{body_start} takes {a_first} reference to {p} and returns {a_next} reborrow.",a_first=with_article(first),a_next=with_article(next)),
             format!("{p} is borrowed ({first}). The {body_noun} returns {a_next} reborrow.",a_next=with_article(next)))
        }
        Borrow{loan,usage:Some(BorrowUse::Argument{kind,..}),to:Some(Destination::Call{callee,argument,..}),..}=>{
            // A fresh borrow of a local or field and the subsequent reborrow
            // are distinct. Keep both and identify the recipient.
            if loan.kind==LoanKind::Shared && *kind==LoanKind::Shared && loan.source.ty==Category::Value &&
                loan.source.id.projection.iter().all(|x|matches!(x,crate::facts::EndProjection::Field(_))) &&
                loan.via.is_none() && loan.reborrow_through.is_none() &&
                proof.execution.input.as_ref().is_some_and(|arg|arg.distinct) &&
                matches!(proof.execution.written,None | Some(verify::Written::Coercion)){
                let name=&loan.source.name;
                let dest=if proof.execution.written.is_some(){"the conversion".into()}else{
                    let call=proof.execution.input.as_ref().and_then(|s|s.qualified.as_deref()).unwrap_or(callee);
                    call_target(proof,call,*argument)
                };
                let a=format!("Rust borrows {name} {IMMUTABLY}, then reborrows it for {dest}.");
                let b=format!("Immutable borrow of {name}, then reborrow for {dest}.");
                if prefix(proof).map_or(0,|s|s.split_whitespace().count())+a.split_whitespace().count()<=25{
                    return (a,b)
                }
            }
            let first=if loan.kind==LoanKind::Shared{"&"}else{"&mut "};
            call_borrow(proof,callee,*argument,*kind,&format!("{first}{}",loan.source.name),true)
        }
        Borrow{loan,usage:Some(BorrowUse::Return{kind,..}),..}=>{
            let k=noun(*kind);
            let first=if loan.kind==LoanKind::Shared{"&"}else{"&mut "};
            let p=&loan.source.name;
            if let Some(name)=&proof.execution.initializer {
                return (format!("{name} gets {a_k} reference by reborrowing {first}{p}.",a_k=with_article(k)),
                    format!("{name} gets {a_k} reborrow of {first}{p}.",a_k=with_article(k)))
            }
            (format!("{body_start} returns {a_k} reference by reborrowing {first}{p}.",a_k=with_article(k)),
             format!("The {body_noun} returns {a_k} reborrow of {first}{p}.",a_k=with_article(k)))
        }
        Borrow{loan,usage:Some(BorrowUse::MacroTuple{mac,..}),..}=>{
            let p=&loan.source.name;
            (format!("{mac}! receives an immutable reference to {p}."),format!("{mac}! borrows {p} immutably."))
        }
        Borrow{loan,usage:Some(BorrowUse::Environment{passed:Some(Passed{callee,..}),..}),..}=>{
            let p=&loan.source.name;
            let by=match loan.kind {
                LoanKind::Shared=>"immutably", LoanKind::Mutable=>"mutably", LoanKind::Unique=>"with a unique immutable borrow"
            };
            (format!("The closure borrows {p} {by} and is passed to {callee}."),
             format!("{callee} receives a closure that borrows {p} {by}."))
        }
        Borrow{loan,usage:Some(BorrowUse::Environment{closure,kind,..}),..}=>{
            let p=&loan.source.name;
            let who=closure.as_ref().map_or_else(||"the closure".into(),|c|format!("the closure in {}",c.name));
            let k=noun(loan.kind);
            let by=if loan.kind==LoanKind::Unique{"by unique borrow".into()}else{format!("by {k} reference")};
            (format!("Creating {who} borrows {p} for its environment ({k} borrow)."),
             format!("{p} captured {by} for {who} ({kind})."))
        }
        Borrow{loan:Loan{reborrow_through:Some(holder),..},to:Some(Destination::Return),..}
            if proof.execution.return_copy=>(
            format!("Copy from {} to the return value.",holder.name),
            format!("Copy {} to the return value.",holder.name)),
        Borrow{loan:Loan{kind:LoanKind::Unique,source,..},..}=>(
            format!("The closure takes a unique borrow of {}.",source.name),
            format!("The closure borrows {} uniquely.",source.name)),
        Borrow{loan:Loan{reborrow_through:Some(holder),..},to:Some(Destination::Call{callee,argument,..}),usage:None,..}=>
            call_borrow(proof,callee,*argument,LoanKind::Shared,&format!("*{}",holder.name),true),
        Borrow{loan,to:Some(to),..}=>{
            let k=noun(loan.kind);
            let p=&loan.source.name;
            let target=match to{
                Destination::Invocation{kind:InvocationKind::Closure,..}=>return (
                    format!("The call takes {a_k} reference to the closure in {p}.",a_k=with_article(k)),
                    format!("{p} borrowed for the call ({k}).")),
                Destination::Invocation{kind,..}=>{
                    let name=match kind{
                        InvocationKind::Closure=>unreachable!(),
                        InvocationKind::Fn=>"Fn",
                        InvocationKind::FnMut=>"FnMut",
                        InvocationKind::FnOnce=>"FnOnce",
                    };
                    return (
                        format!("The {name} call takes {a_k} reference to {p}.",a_k=with_article(k)),
                        format!("{p} borrowed for the {name} call ({k})."))
                }
                Destination::Call{callee,argument,..}=>return call_borrow(proof,callee,*argument,loan.kind,p,false),
                Destination::Capture{closure,..}=>return (
                    format!("The closure in {} captures {a_k} reference to {p}.",closure.name,a_k=with_article(k)),
                    format!("{} captures {a_k} reference to {p}.",closure.name,a_k=with_article(k))),
                Destination::Return=>"The return value".into(),
                Destination::Place(d)=>d.name.clone(),
                _=>unreachable!(),
            };
            let brief_target=match to {
                Destination::Return=>"the return value".into(),
                _=>target.clone(),
            };
            (format!("{target} receives {a_k} reference to {p}.",a_k=with_article(k)),format!("{p} borrowed for {brief_target} ({k})."))
        }
        Borrow{loan,to:None,formatting:Some(fmt),..}=>(
            format!("{}! borrows {} {IMMUTABLY} for formatting.",fmt.mac,loan.source.name),
            format!("{1}! borrows {0} {IMMUTABLY}.",loan.source.name,fmt.mac)),
        Borrow{loan,to:None,formatting:None,..}=>{
            let k=noun(loan.kind);
            let p=&loan.source.name;
            let array_method=match (&proof.execution.written,&proof.execution.adjustment){
                (Some(verify::Written::Method{method,receiver}),
                 Some(verify::Adjustment{standard:true,slice_owner:Some(array),..}))
                    if loan.kind==LoanKind::Shared && receiver==p && array==&loan.source=>Some(method),
                _=>None,
            };
            if let Some(h)=&loan.receiver{
                (format!("{} receives {a_k} reference to {p}.",h.name,a_k=with_article(k)),
                 format!("{p} borrowed for {} ({k}).",h.name))
            }else if let Some(method)=array_method{
                (format!("The {k} borrow of {p} starts here. Rust passes this array reference to {method} as a slice reference."),
                 format!("{p} borrowed ({k}). {method} gets the array reference as a slice reference."))
            }else{
                (format!("The {k} borrow of {p} starts here."),format!("{p} borrowed ({k})."))
            }
        }
        Reserve{loan,..} if proof.execution.argument_read.is_some()=>{
            let verify::ArgumentRead { method:call, expression:read, source, .. }=
                proof.execution.argument_read.as_ref().unwrap();
            if let verify::ArgumentSource::Reassigned{slot,owners,..}=source {
                if let Some((old,new,_))=owners {
                    let (a,b)=(&old.name,&new.name);
                    (format!("Rust reborrows {a} mutably for {call} before {slot} changes. {read} then borrows {b} immutably through {slot}."),
                     format!("{call} uses a mutable reborrow of {a}. After {slot} changes, {read} borrows {b} immutably."))
                }else{
                    (format!("Rust reborrows through {slot} mutably for {call} before {slot} changes. {read} borrows immutably through the new {slot}."),
                     format!("Mutable reborrow for {call} before {slot} changes. {read} borrows immutably through the new {slot}."))
                }
            }else{
                reserved_read(proof, loan, call, read, matches!(source, verify::ArgumentSource::Receiver))
            }
        }
        Reserve{loan,aggregate:Some(_),..}=>(
            format!("The new value needs a mutable reference to {}.",loan.source.name),
            format!("The new value needs a mutable borrow of {}.",loan.source.name)),
        Reserve{loan,slice_coercion:true,..}=>(
            format!("The slice needs a mutable borrow of {}.",loan.source.name),
            format!("The slice needs mutable access to {}.",loan.source.name)),
        Reserve{loan,..}=>(
            format!("The call needs a mutable reference to {}.",loan.source.name),
            format!("The call needs mutable access to {}.",loan.source.name)),
        Activate{loan,..} if proof.both.is_some()=>{
            let pair=proof.both.as_ref().unwrap();
            let (a,b)=(&pair.first_method.method,&pair.second_method.method);
            let name=&loan.source.name;
            if a==b {
                (format!("{a} borrows {name} mutably."),
                 format!("Mutable borrow of {name} for {a}."))
            } else {
                (format!("Either {a} or {b} borrows {name} mutably."),
                 format!("Mutable borrow of {name} for {a} or {b}."))
            }
        }
        End{loan,..} if proof.execution.literal_tests.is_some()=>{
            let pair=proof.execution.literal_tests.as_ref().unwrap();
            let (k,p)=(noun(loan.kind),&loan.source.name);
            let (a,b)=(&pair.test,&pair.retry);
            let subject=if let Some(referent)=&loan.reborrow_through {
                format!("{k} reborrow through {}", referent.name)
            } else if let Some(holder)=&loan.receiver {
                format!("{k} borrow of {p} created for {}",holder.name)
            } else {
                format!("{k} borrow of {p}")
            };
            let text=if pair.combined {
                format!("The {subject} ends if {a:?} matches. Otherwise it ends when the comparison with {b:?} returns.")
            } else if pair.on_return {
                format!("The {subject} ends when the comparison with {b:?} returns.")
            } else {
                format!("The {subject} ends if {a:?} matches and continues to the comparison with {b:?} otherwise.")
            };
            (text.clone(),text)
        }
        End{loan,..} if proof.contrast.is_some()=>{
            let c=proof.contrast.as_ref().unwrap();
            let (a,b)=(outcome(&c.ended),outcome(&c.continues));
            let (k,p)=(noun(loan.kind),&loan.source.name);
            if let Some(two)=c.beside.as_ref().filter(|_|c.guard.is_none()) {
                return beside_words(c,two,loan,k,&a);
            }
            let text=if let Some(guard)=&c.guard {
                let condition=if let Some([(l,x),(r,y)])=&guard.operands {
                    format!("When {} is {x} and {} is {y}, ",l.name,r.name)
                } else {
                    guard_failed(guard.line)
                };
                // The caption after this sentence starts with "It".
                let which=c.beside.as_ref().map_or(String::new(),|two|format!(" {}",two.which(loan)));
                format!("{condition}the {k} borrow of {p}{which} ends here.")
            }else if let Some(line)=c.chain_test_line {
                format!("At the test on L{line}, the {k} borrow of {p} ends for None. For Some it lasts past that test.")
            }else{
                format!("The {k} borrow of {p} ends {a} and continues {b}.")
            };
            (text.clone(),text)
        }
        CallerBoundary{holder,..} if proof.contrast.is_some()=>{
            let c=proof.contrast.as_ref().unwrap();
            let (a,b)=(outcome(&c.ended),outcome(&c.continues));
            let h=&holder.name;
            if let Some((target,_))=&c.recipient {
                let dest=&target.name;
                (format!("At this test, {dest} gets a reborrow through {h} {b}, while the other arm skips that use."),
                 format!("{dest} reborrows through {h} {b}. No such use otherwise."))
            } else {
                (format!("The arm taken {b} uses {h} directly, while the other arm skips that use."),
                 format!("Direct use of {h} {b}. No such use {a}."))
            }
        }
        End{loan,..} if proof.both.is_some()=>(
            format!("The mutable borrow of {} ends when the method returns.",loan.source.name),
            format!("Mutable borrow of {} ends on method return.",loan.source.name)),
        Activate{site:ActivationSite::Aggregate,loan,..}=>(
            format!("The mutable borrow of {} takes effect as the reference enters the new value.",loan.source.name),
            format!("Mutable borrow of {} during construction.",loan.source.name)),
        Activate{site:ActivationSite::SliceInput(Passed{callee,..}),loan,..}=>(
            format!("The mutable borrow of {} takes effect as Rust forms a slice reference for {callee}.",loan.source.name),
            format!("Mutable borrow of {} for the slice passed to {callee}.",loan.source.name)),
        Activate{site:ActivationSite::Slice,loan,..}=>(
            format!("The mutable borrow of {} takes effect as Rust forms a slice reference.",loan.source.name),
            format!("Mutable borrow of {} for the slice.",loan.source.name)),
        Activate{site:ActivationSite::SavedArgument(p),loan,..}=>(
            format!("{} uses the mutable reference prepared earlier from {} for argument {}.",p.callee,loan.source.name,argument_number(proof,p.argument)),
            format!("{} uses the mutable reference from {} for argument {}.",p.callee,loan.source.name,argument_number(proof,p.argument))),
        Activate{site:ActivationSite::Saved,loan,method:Some(m)}=>(
            format!("{} uses the mutable reference prepared earlier from {}.",m.method,loan.source.name),
            format!("{} uses the earlier mutable reference from {}.",m.method,loan.source.name)),
        Activate{site:ActivationSite::Direct,loan,method}=>{
            let name=&loan.source.name;
            let call=method.as_ref().map_or_else(||"the call".to_owned(),|m|format!("the {} call",m.method));
            (format!("At {call}, the mutable borrow of {name} blocks direct access until it ends."),
             format!("Mutable borrow of {name} at {call}. Direct access blocked."))
        }
        Activate{loan,method:Some(m),..}=>{
            let call=if let Some(n)=m.constant {format!("{}({n})",m.method)}else{m.method.clone()};
            (format!("{call} borrows {} mutably.",loan.source.name),
             format!("Mutable borrow of {} for {call}.",loan.source.name))
        }
        Activate{loan,method:None,..}=>(
            format!("This call borrows {} mutably.",loan.source.name),
            format!("Mutable borrow of {} for the call.",loan.source.name)),
        Duration{loan,holder,..}=>{
            let k=noun(loan.kind);
            let h=&holder.name;
            (format!("The lifetime of the {k} reborrow created for {h} ends here on every path reaching this point."),
             format!("The {k} reborrow for {h} ends on every path here."))
        }
        End{loan,link:Some(EndLink::Analysis{unreachable,..}),..}=>{
            let p=&loan.source.name;
            let k=noun(loan.kind);
            if *unreachable{
                (format!("The borrow checker stops tracking the {k} borrow of {p} from the unreachable alternative."),
                 format!("Tracking ends for the unreachable alternative’s {k} borrow of {p}."))
            }else{
                (format!("The borrow checker stops tracking a possible {k} borrow of {p} from another path."),
                 format!("Tracking ends for the other path’s possible {k} borrow of {p}."))
            }
        }
        End{..} if proof.execution.kept_by.is_some()=>{
            let h=&proof.execution.kept_by.as_ref().unwrap().name;
            (format!("The borrow that {h} kept from an earlier pass ends here."),
             format!("The borrow {h} kept from an earlier pass ends."))
        }
        End{loan,link:Some(EndLink::Demand{region_after,region_before,..}),..}=>{
            let p=&loan.source.name;
            let k=noun(loan.kind);
            if *region_after{
                (format!("Local use of this {k} borrow of {p} ends here. Its lifetime continues."),
                 format!("Local use of the {k} borrow of {p} ends. Its lifetime continues."))
            }else if *region_before{
                (format!("The {k} borrow of {p} ends here if present."),
                 format!("The {k} borrow of {p} ends if present."))
            }else{
                (format!("Local use of the reference derived from the {k} borrow of {p} ends here."),
                 format!("Local use through the {k} borrow of {p} ends."))
            }
        }
        End{loan,link:Some(EndLink::Departure{..}),..}=>{
            let k=noun(loan.kind);
            let p=&loan.source.name;
            let when=proof.execution.drop_sequence.as_ref().map_or_else(
                || "after this step".to_owned(), |s|format!("when {} is dropped",s.holder.name));
            let line=format!("The {k} borrow of {p} ends {when}.");
            (line.clone(),line)
        }
        End{loan,link:Some(EndLink::StorageKilled{base,conditional,..}),..}=>{
            let h=&base.name;
            let p=&loan.source.name;
            let k=noun(loan.kind);
            let qual=if *conditional{"possible "}else{""};
            (format!("As {h} goes out of scope, Rust stops tracking the {qual}{k} reborrow of {p}. Its lifetime continues."),
             format!("Tracking of the {qual}{k} reborrow of {p} ends. Its lifetime continues."))
        }
        End{loan,link:Some(EndLink::Tracked{replacement,conditional,through_line,..}),..}=>{
            let k=noun(loan.kind);
            if let Some(base)=replacement{
                let h=&base.name;
                if *conditional{
                    (format!("Reassigning {h} ends tracking of a possible {k} reborrow through it. Its lifetime continues."),
                     format!("Tracking ends for a possible {k} reborrow through {h}. Its lifetime continues."))
                }else if let Some(line) = through_line {
                    (format!("Reassigning {h} ends tracking of the reborrow through {h} from L{line}. Its lifetime continues."),
                     format!("Tracking ends for the {k} reborrow through {h}. Its lifetime continues."))
                }else{
                    (format!("Reassigning {h} ends tracking of this {k} reborrow. Its lifetime continues."),
                     format!("Tracking ends for the {k} reborrow through {h}. Its lifetime continues."))
                }
            }else{
                let p=&loan.source.name;
                if *conditional{
                    (format!("Where still tracked, the {k} borrow of {p} ends here."),
                     format!("The {k} borrow of {p} ends where still tracked."))
                }else{
                    (format!("The {k} borrow of {p} ends here."),
                     format!("The {k} borrow of {p} ends."))
                }
            }
        }
        End{loan,link:Some(EndLink::Unused{holder,captured:true,..}),..}=>{
            let k=noun(loan.kind);
            let p=&loan.source.name;
            let h=&holder.name;
            (format!("The {k} borrow of {p} ends here. The closure in {h} captured a reference but remains unused."),
                format!("The {k} borrow of {p} ends. Closure {h} is unused."))
        }
        End{loan,link:Some(EndLink::Unused{holder,..}),..}=>{
            let k=noun(loan.kind);
            let p=&loan.source.name;
            let h=&holder.name;
            (format!("The {k} borrow of {p} ends with the reference stored in {h} unused."),
                format!("The {k} borrow of {p} ends with {h} unused."))
        }
        End{loan,link:Some(EndLink::Unwind{..}),..}=>{
            let k=noun(loan.kind);
            let p=&loan.via.as_ref().map_or(&loan.source,|v|&v.base).name;
            let action=if loan.via.is_some(){"reborrow"}else{"borrow"};
            let conditional=matches!(proof.fact(),End{possible:Some(_),..});
            let which=if conditional{"possible "}else{""};
            (format!("On unwind, the {which}{k} {action} of {p} ends."),
                format!("On unwind, {which}{k} {action} of {p} ends."))
        }
        End{link:Some(EndLink::Repointed{base}),..}=>{
            let q=&base.name;
            (format!("Reassigning {q} ends tracking of this loan through the old reference. The reborrow’s lifetime continues."),
             format!("Tracking through the old {q} ends. The reborrow’s lifetime continues."))
        }
        End{link:Some(EndLink::Retired{base,..}),..}=>{
            let q=&base.name;
            (format!("Rust stops tracking this loan through {q} when it goes out of scope. The reborrow’s lifetime continues."),
             format!("Loan tracking through {q} ends. The reborrow’s lifetime continues."))
        }
        End{loan:Loan{via:Some(via),..},possible,..}=>{
            let name=&via.base.name;
            if possible.is_some(){
                (format!("On paths that reborrowed {name} through the temporary, that {IMMUTABLE} reborrow ends here."),
                 format!("The temporary’s {IMMUTABLE} reborrow of {name} ends where present."))
            }else{
                (format!("The {IMMUTABLE} reborrow of {name} through the temporary ends here."),
                 format!("The temporary’s {IMMUTABLE} reborrow of {name} ends."))
            }
        }
        End{loan:Loan{index:None,source,..},possible:Some(_),..}=>(
            format!("Where present, the {IMMUTABLE} borrow of {} ends here.",source.name),
            format!("The {IMMUTABLE} borrow of {} ends where present.",source.name)),
        End{loan,possible:Some(_),..}=>{
            let k=noun(loan.kind);
            let p=&loan.source.name;
            let holder=loan.receiver.as_ref().map_or(String::new(),|r|format!(" created for {}",r.name));
            if let Some(line)=proof.execution.earlier_issue {
                (format!("The checker stops tracking L{line}’s possible {k} borrow of {p}{holder} here."),
                    format!("Tracking ends for L{line}’s possible {k} borrow of {p}{holder}."))
            }else{
                (format!("The checker stops tracking a possible {k} borrow of {p}{holder} here."),
                    format!("A possible {k} borrow of {p}{holder} ends."))
            }
        }
        End{loan,guard_end:Some(g),..}=>{
            let guard=if g.guard.exclusive{"RefMut"}else{"Ref"};
            let k=noun(loan.kind);
            let p=&loan.source.name;
            (format!("The {k} borrow of {p} ends when Rust drops the {guard} guard."),
             format!("The {k} borrow of {p} ends at the {guard} drop."))
        }
        End{link:Some(EndLink::Shared{input,prepared:Some(arg),..}),loan,secondary:Some(_),..}=>{
            let from=&input.source.name;
            let via=&loan.source.name;
            let goal=prepared_input(proof,arg);
            (format!("Both {IMMUTABLE} reborrows of {via} ({from}) used to prepare {goal} end here."),
             format!("Both {IMMUTABLE} reborrows of {via} ({from}) for {goal} end."))
        }
        End{link:Some(EndLink::Shared{input,prepared:Some(arg),..}),loan,..}=>{
            let from=&input.source.name;
            let via=&loan.source.name;
            let goal=prepared_input(proof,arg);
            (format!("The {IMMUTABLE} reborrow of {via} ({from}) used to prepare {goal} ends here."),
             format!("The {IMMUTABLE} reborrow of {via} ({from}) for {goal} ends."))
        }
        End{link:Some(EndLink::Shared{input,..}),loan,..}=>{
            let from=&input.source.name;
            let via=&loan.source.name;
            let for_whom=loan.receiver.as_ref().map_or(String::new(),|r|format!(" for {}",r.name));
            (format!("The {IMMUTABLE} reborrow of {via} (the value in {from}){for_whom} ends here."),
             format!("The {IMMUTABLE} reborrow of {via} ({from}){for_whom} ends."))
        }
        End{loan,secondary:Some(SecondaryEnd{prepared:Some(arg),..}),..}=>{
            let p=&loan.source.name;
            let goal=prepared_input(proof,arg);
            (format!("The {IMMUTABLE} borrow of {p} and its reborrow used to prepare {goal} end here."),
             format!("The {IMMUTABLE} borrow of {p} and its reborrow for {goal} end."))
        }
        End{loan,returning,purpose,secondary,operand,..}=>{
            let k=noun(loan.kind);
            let p=&loan.source.name;
            let which=if let Some(end)=&proof.execution.end_origin {
                use verify::end_origin::Origin;
                match &end.origin {
                    Origin::Parameter{name,callee}=>format!(" for {name} in {callee}"),
                    Origin::Index(expr)=>format!(" for {expr}"),
                    Origin::Method(_) if end.outcome.is_some()=>String::new(),
                    Origin::Method(name)=>format!(" for the call to {name}"),
                    Origin::Earlier(line)=>format!(" from L{line}"),
                }
            }else if let Some(line)=proof.execution.earlier_issue{format!(" from L{line}")}
                else if let Some(v)=purpose {format!(" used for {}",v.recipient.name)}
                else if let Some(arg)=operand{match arg{
                    EndOperand::Reborrow(_) if matches!(proof.execution.written, Some(verify::Written::ImplicitDeref)) =>
                        " used for dereferencing".to_owned(),
                    EndOperand::Reborrow(input)=>{
                        let goal=call_target(proof,&input.callee,input.argument);
                        if matches!(returning,Some(CallEnd::Named(name)) if *name==goal) &&
                            input.route.last().is_some_and(|q|matches!(proof.domain().witness,MarkWitness::Edge(a,_) if a==*q)){
                            String::new()
                        }else{format!(" used for {goal}")}
                    }
                    EndOperand::Component{dest,..}=>format!(" for {}",dest.name),
                    EndOperand::Formatting(_)=>" for formatting".to_owned(),
                    EndOperand::Parameter(i)=>match &proof.execution.input{
                        Some(slot) if slot.receiver || slot.distinct=>String::new(),
                        Some(slot) if slot.name.is_some()=>format!(" for {}",slot.name.as_ref().unwrap()),
                        _=>format!(" for argument {}", argument_number(proof, *i)),
                    },
                }}
                else {loan.receiver.as_ref().map_or(String::new(),|r|format!(" created for {}",r.name))};
            let (when,brief)=match returning{
                Some(CallEnd::Named(_)) if proof.execution.addition=>(
                    "when the addition finishes".into()," after the addition".into()),
                Some(CallEnd::Named(_)) if proof.execution.comparison.is_some()=>{
                    let test=proof.execution.comparison.as_ref().unwrap();
                    (format!("when the comparison {test} finishes"),format!(" after the comparison {test}"))
                }
                Some(CallEnd::Named(call))=>(format!("when {call} returns"),format!(" on return from {call}")),
                Some(CallEnd::InMacro(mac))=>(format!("when the call in {mac}! returns"),format!(" on return in {mac}!")),
                Some(CallEnd::Anonymous)=>("when the call returns".into()," on return".into()),
                None if proof.execution.assertion_end.is_some()=>("here".into(),String::new()),
                None if matches!(proof.domain().witness, MarkWitness::Union(_))=>("here on both paths".into()," on both paths".into()),
                None=>("here".into(),String::new()),
            };
            let brief=if prefix(proof).is_some_and(|s|
                format!("{s}The {k} borrow of {p}{which} ends{brief}.").split_whitespace().count()>25)
                && matches!(returning,Some(CallEnd::Named(_))){format!(" {when}")}else{brief};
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
                        format!("The {k} borrow made for {h} ends{brief}."))
                }
                return (format!("The {k} borrow of {p} for {h} ends {when}."),
                    format!("The {k} borrow of {p} for {h} ends{brief}."))
            }
            if let (Some(holder),None)=(&loan.reborrow_through,secondary){
                if proof.execution.byte_view.is_some()
                    && !matches!(proof.domain().witness, MarkWitness::Union(_))
                    && proof.execution.assertion_end.is_none()
                {
                    return (format!("The reborrow of {p} made for as_bytes ends here."),
                            format!("The as_bytes reborrow of {p} ends."))
                }
                return (format!("The immutable reborrow through {}{which} ends {when}.",holder.name),
                        format!("The immutable reborrow through {}{which} ends{brief}.",holder.name))
            }
            if secondary.is_some(){
                let goal=if matches!(operand,Some(EndOperand::Component{..})){which}else{String::new()};
                if !goal.is_empty() && matches!(returning,Some(CallEnd::InMacro(_))){
                    return (format!("The {IMMUTABLE} borrow of {p} and its {IMMUTABLE} reborrow{goal} end{brief}."),
                      format!("The {IMMUTABLE} borrow of {p} and its {IMMUTABLE} reborrow{goal} end{brief}."))
                }
                (format!("The {IMMUTABLE} borrow of {p} and its {IMMUTABLE} reborrow{goal} end {when}."),
                 format!("The {IMMUTABLE} borrow of {p} and its {IMMUTABLE} reborrow{goal} end{brief}."))
            }else{
                let short=format!("The {k} borrow of {p}{which} ends{brief}.");
                if long && matches!(returning,Some(CallEnd::InMacro(_))) {
                    return (short.clone(),short)
                }
                (format!("The {k} borrow of {p}{which} ends {when}."),short)
            }
        }
        CallerBoundary{holder,boundary,..} if proof.last_read.is_some()=>{
            let name=&holder.name;
            match boundary{
                Boundary::Alias{alias,..}=>(
                    format!("This is the last direct use of {}, and the {body_noun} no longer needs {name} directly.",alias.name),
                    format!("Last direct use of {}, no further use of {name} itself.",alias.name)),
                Boundary::Staged{callee,..}=>{
                    let call=if proof.execution.addition{"+"}else{callee};
                    (format!("The copy passed to {call} is the last direct use of {name}."),
                     format!("Last direct use of {name} for {call}."))
                }
                Boundary::Reborrow{..}=>(
                    format!("This reborrow is the last direct use of parameter {name}."),
                    format!("Last direct use of {name} for this reborrow.")),
                Boundary::BorrowSlot{..}=>(
                    format!("This borrow is the last direct use of {name}."),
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
                Boundary::CleanupRead{..}=>(
                    format!("After this drop, {body_mid} needs no further direct read of {h}."),
                    format!("No further direct read of {h} after this drop.")),
                Boundary::Slot{unwind:true,..}=>(
                    format!("If this call unwinds, cleanup needs no direct read of parameter {h}."),
                    format!("On unwind, no direct read of {h} remains.")),
                Boundary::Slot{..}=>(
                    format!("{body_start} needs no further direct read of the current reference in {h}."),
                    format!("No more direct reads of the current reference in {h}.")),
                Boundary::Reassigned{..}=>(
                    format!("The local need for the incoming reference ends here. Parameter {h} already holds its replacement."),
                    format!("Use of the incoming reference ends. {h} has been reassigned.")),
                Boundary::Demand{branch:true,..}=>(
                    format!("{body_start} needs no further direct use of the incoming reference or the current value of {h}."),
                    format!("No further direct use of the incoming reference or the current {h}.")),
                Boundary::Demand{..}=>(
                    format!("{body_start} needs no more direct uses of the reference originally passed as {h}."),
                    format!("No more direct uses of the incoming reference in {h}.")),
                Boundary::Carried{via,region,..}=>{
                    let q=&via.name;
                    if via.id==holder.id {
                        (format!("The {body_noun} needs no further direct use of the reference originally passed as {h}."),
                         format!("Last direct use of the incoming reference in {h}."))
                    }else if region.is_some(){
                        (format!("This reborrow through {q} ends here, with no further direct use of the incoming reference in {h}."),
                         format!("This reborrow through {q} ends. No more direct uses of the incoming {h}."))
                    }else{
                        (format!("After this use through {q}, the {body_noun} needs no further direct use of the incoming reference in {h}."),
                         format!("This use of {q} is the last direct use of the incoming {h}."))
                    }
                }
                Boundary::ThroughTry(_)=>(
                    format!("This is the last direct use of parameter {h}, whose reborrow ends here if ? fails and continues on success."),
                    format!("Last direct use of {h} (reborrow ends on ? failure and continues on success).")),
                Boundary::Direct=>(
                    format!("This is the last direct use of the caller’s reference in {h}."),
                    format!("Last direct use of parameter {h}.")),
                Boundary::Leg if proof.execution.local_test.is_some()=>(
                    format!("{h} isn’t used again."),
                    format!("{h} isn’t used again.")),
                Boundary::Leg=>(
                    format!("No further direct use of the reference parameter {h} is needed."),
                    format!("No further direct use of {h}.")),
                Boundary::Both=>(
                    format!("By the end of either branch, {body_mid} has finished using parameter {h} directly."),
                    format!("Direct uses of {h} stop on both branches.")),
                Boundary::UnusedReturn{..}=>(
                    format!("The {body_noun} returns without using the incoming reference in {h}."),
                    format!("The {body_noun} returns without using the reference in {h}.")),
                Boundary::Unused=>(
                    format!("{body_start} returns without using the caller’s reference in {h}."),
                    format!("{h} isn’t used.")),
                Boundary::Alias{alias,..}=>(
                    format!("{body_start} needs no further direct use of {h} or {}.",alias.name),
                    format!("No more direct uses of {h} or {}.",alias.name)),
                Boundary::Staged{callee,..}=>(
                    format!("By the time {callee} returns, {body_mid} has finished using {h} directly."),
                    format!("No more direct uses of {h} after {callee}.")),
                Boundary::BorrowSlot{..}=>(
                    format!("{body_start} stops using parameter {h} directly by the end of this borrow."),
                    format!("No more direct uses of {h} after this borrow.")),
                Boundary::Reborrow{..} if proof.execution.local_test.is_some()=>(
                    format!("By the end of this reborrow, the {body_noun} has finished using {h} directly."),
                    format!("No further direct use of {h} once this reborrow ends.")),
                Boundary::Reborrow{..}=>(
                    format!("By the end of this reborrow, the {body_noun} has finished using parameter {h} directly."),
                    format!("No further direct use of {h} once this reborrow ends.")),
            }
        }
        DirectLimit{holder,limit:ReferenceLimitKind::Mention,..}=>(
            format!("This is the last direct use of {}, even though _ leaves the value in place.",holder.name),
            format!("The _ pattern still needs {} here for the last time.",holder.name)),
        DirectLimit{holder,limit:ReferenceLimitKind::UnreadResult,..}=>(
            format!("If the call returns, the {body_noun} never uses the reference it puts in {}.",holder.name),
            format!("The returned reference in {} goes unused.",holder.name)),
        DirectLimit{holder,limit:ReferenceLimitKind::Unread,..}=>(
            format!("There are no further direct uses of this reference in {}.",holder.name),
            format!("No further direct use of this reference in {}.",holder.name)),
        DirectLimit{holder,limit:ReferenceLimitKind::TestedLocal,..}=>(
            format!("Matching the pattern is the last direct use of this reference in {}.",holder.name),
            format!("Last direct use of {} in the pattern.",holder.name)),
        DirectLimit{holder,limit:ReferenceLimitKind::Pattern,..}=>(
            format!("Past this pattern, there are no further direct uses of the current reference in {}.",holder.name),
            format!("No further direct use of the current {} past this pattern.",holder.name)),
        DirectLimit{holder,limit:ReferenceLimitKind::Branch,..}
            if proof.execution.local_test.is_some() || matches!(proof.cue(),Some(Cue::All(terms))
                if last_direct_condition(proof,terms).is_some())=>(
            format!("This value of {} isn’t used directly again.",holder.name),
            format!("No more direct uses of this value of {}.",holder.name)),
        DirectLimit{holder,limit:ReferenceLimitKind::Branch,..}=>(
            format!("There are no more direct uses of the current reference in {}.",holder.name),
            format!("No more direct uses of the current reference in {}.",holder.name)),

        DirectLimit{holder,limit:ReferenceLimitKind::Current,exposed:false}
            if proof.execution.local_test.is_some()=>(
            format!("This is the last direct use of {}.",holder.name),
            format!("Last direct use of {}.",holder.name)),
        DirectLimit{holder,limit:ReferenceLimitKind::Current,exposed:true}=>(
            format!("This is the last direct use of {}. Indirect uses count separately.",holder.name),
            format!("Last direct use of {}. Indirect uses count separately.",holder.name)),
        DirectLimit{holder,limit:ReferenceLimitKind::Updated,..}=>(
            format!("This uses the old reference in {} for the last time before replacing it.",holder.name),
            format!("Last direct use of the old reference in {}.",holder.name)),
        DirectLimit{holder,..}|LastUse{holder,..} if proof.execution.receiver_limit.is_some()=>{
            let name=&holder.name;
            match proof.execution.receiver_limit.as_ref().unwrap(){
                verify::ReceiverLimit::Old(method)=>(
                    format!("The reborrow for {method} is the last direct use of the old reference in {name}."),
                    format!("Last direct use of the old reference in {name} for {method}.")),
                verify::ReceiverLimit::New(expression)=>(
                    format!("{expression} is the last direct use of the new reference in {name}."),
                    format!("Last direct use of the new reference in {name} by {expression}.")),
            }
        }
        DirectLimit{holder,limit:ReferenceLimitKind::Current,exposed:false}
            if proof.execution.before_reassignment.is_some()=>(
            format!("This is the last direct use of the current reference in {} before reassignment.",holder.name),
            format!("Last direct use of the current reference in {} before reassignment.",holder.name)),
        DirectLimit{holder,limit:ReferenceLimitKind::Current,..}
            if matches!(proof.cue(),Some(Cue::Frontier{label:Some(ArmLabel::ShortCircuit(_)),..}))=>(
            format!("{}’s current reference is last used directly here.",holder.name),
            format!("Last direct use of {}’s current reference.",holder.name)),
        DirectLimit{holder,limit:ReferenceLimitKind::Current,..}=>(
            format!("This is the last direct use of the current reference in {}.",holder.name),
            format!("Last direct use of the current reference in {}.",holder.name)),
        LastUse{holder,..}=>(
            format!("This is the last direct use of the reference in {}.",holder.name),
            format!("Last direct use of {}.",holder.name)),
        Store{dest,..} if proof.execution.reborrow.is_some()=>{
            let bound=proof.execution.reborrow.as_ref().unwrap();
            let source=&bound.parent.source.name;
            let from=if bound.parent.kind==LoanKind::Mutable{format!("&mut {source}")}else{format!("&{source}")};
            let how=noun(bound.kind);
            let article=type_article(how);
            let receipt=format!("{} gets {article} {how} reborrow of {from}.",dest.name);
            let mut explain=if proof.execution.pending_let.is_some(){
                receipt.clone()
            }else{
                format!("{} gets {article} {how} reference by reborrowing {from}.",dest.name)
            };
            let mut brief=receipt;
            if let Some(end)=&bound.end{
                if end.tracking_only{
                    explain.push_str(" Rust stops tracking the reborrow separately. The original borrow continues.");
                    brief.push_str(" Tracking of the reborrow ends. The original borrow continues.");
                }else{
                    explain.push_str(" This reborrow ends here.");
                    brief.push_str(" This reborrow ends here.");
                }
            }
            (explain,brief)
        }
        Store{dest,..} if proof.execution.scalar.is_some()=>{
            let t=proof.execution.scalar.as_deref().unwrap();
            (format!("{} now holds {} {t}.",dest.name,type_article(t)),format!("{} holds {} {t}.",dest.name,type_article(t)))
        }
        Store{dest,origin:Some(StoreOrigin::Element{literal:true,..}),..}=>(
            format!("{} now holds the assigned value.",dest.name),
            format!("{} gets its value.",dest.name)),
        Store{dest,stored:Some(s),origin,..}=>{
            let here=&dest.name;
            let item=match origin{
                Some(StoreOrigin::StringAgain{assignment:Reassignment::Replaced{..},..})=>"the replacement String",
                Some(StoreOrigin::StringAgain{assignment:Reassignment::Restored{..},..})=>"a new String",
                Some(StoreOrigin::OwnedString|StoreOrigin::Member{string:true,..}|StoreOrigin::Element{string:true,..})=>"a String",
                _=>match dest.ty{ Category::Value=>"a value",Category::SharedRef=>immutable!("an ", " reference"),Category::MutRef=>"a mutable reference" }
            };
            match &s.source{
                Supply::Shared{through}=>(
                    format!("{here} now holds an {IMMUTABLE} reborrow through {}.",through.name),
                    format!("{here} gets an {IMMUTABLE} reborrow through {}.",through.name)),
                Supply::Selection(proof)=>{
                    let by=match proof.operation{ProjectionCall::Index=>"indexing",ProjectionCall::Deref=>"dereferencing"};
                    (format!("{here} now holds a copy of the value selected by {by} {}.",proof.input.name),
                     format!("{here} gets a copy from {by} {}.",proof.input.name))
                }
                Supply::Payload{part:Some(part),..}=>{
                    let nth=|i| if i==0{"first"}else{"second"};
                    let value=match *part{
                        ItemPart::Pair(i,true)=>format!("the value the pair’s {} field points to",nth(i)),
                        ItemPart::Pair(i,false)=>format!("the pair’s {} field",nth(i)),
                        ItemPart::Nested(i,j)=>format!("the {} field of the pair’s {} field",nth(j),nth(i)),
                        ItemPart::Pointee{..}=>"the value behind the iterator’s next reference".to_owned(),
                    };
                    let ty=proof.execution.result_type.as_deref().unwrap_or("value");
                    let (verb,what)=match (dest.ty,&s.mode){
                        (Category::SharedRef,Pass::Copy)=>("holds",format!("the {IMMUTABLE} reference copied from {value}")),
                        (Category::MutRef,Pass::Move)=>("holds",format!("the mutable reference moved from {value}")),
                        (_,Pass::Move) if matches!(origin,Some(StoreOrigin::OwnedString))=>
                            ("owns",format!("the String moved from {value}")),
                        (_,Pass::Move)=>("holds",format!("the {ty} moved from {value}")),
                        _ if matches!(part,ItemPart::Pair(_,true))=>
                            return (format!("{here} gets a copy of {value}."),format!("Copy {value} into {here}.")),
                        _ if matches!(part,ItemPart::Pointee{..})=>
                            ("holds",format!("the {ty} copied through the iterator’s next reference")),
                        _=>("holds",format!("the {ty} copied from {value}")),
                    };
                    (format!("{here} now {verb} {what}."),format!("{here} gets {what}."))
                }
                Supply::Payload{iterator:true,..} if dest.ty==Category::Value
                    && matches!(origin,Some(StoreOrigin::OwnedString)) && s.mode==Pass::Move=>(
                    format!("{here} now owns the String moved from the iterator’s next item."),
                    format!("{here} gets the String moved from the iterator’s next item.")),
                Supply::Payload{iterator:true,..} if dest.ty==Category::Value
                    && s.mode==Pass::Copy && proof.execution.result_type.is_some()=>{
                    let t=proof.execution.result_type.as_deref().unwrap();
                    (format!("{here} now holds a copy of the iterator’s next {t}."),
                     format!("{here} gets a copy of the iterator’s next {t}."))
                }
                Supply::Payload{variant,callee,question,iterator,..}=>{
                    let from=if *question{"the success payload of ?".to_owned()}else if *iterator{"the iterator’s next item".to_owned()}
                        else{format!("the {variant} payload of {callee}’s result")};
                    let supplied=match (dest.ty,&s.mode){
                        (Category::SharedRef,_)=>immutable!("the ", " reference copied"),
                        (Category::MutRef,_)=>"the mutable reference moved",
                        (_,Pass::Move)=>"the value moved",
                        _=>"a copy"
                    };
                    (format!("{here} now holds {supplied} from {from}."),format!("{here} gets {supplied} from {from}."))
                }
                Supply::Produced{callee,..}=>{
                    let verb=if item.ends_with("String"){"owns"}else{"holds"};
                    let callee=if proof.execution.addition{"+"}else{callee.as_str()};
                    if matches!(origin,Some(StoreOrigin::StringAgain{assignment:Reassignment::Restored{..},..})){
                        let explain=if proof.execution.refill.is_some()
                            && prefix(proof).is_some_and(|s|s.split_whitespace().count()>4) {
                            format!("{here} again owns a String from {callee}.")
                        }else{
                            format!("{here} owns a String from {callee} again after the move.")
                        };
                        (explain,format!("{here} gets a new String from {callee}."))
                    }else{
                        let label=match s.mode{Pass::Move=>"moved",Pass::Copy=>"copied",Pass::ByValue=>"received"};
                        let from=if proof.execution.addition{"the result of +".to_owned()}else{format!("{callee}’s result")};
                        (format!("{here} now {verb} {item} {label} from {from}."),format!("{here} gets {item} from {callee} ({label})."))
                    }
                }
                Supply::Binding(from)=>{
                    let source=&from.name;
                    match s.mode{
                        Pass::Copy|Pass::ByValue=>{
                            let what=match dest.ty{Category::SharedRef=>immutable!("the ", " reference in "),_=>""};
                            (format!("{here} now holds a copy of {what}{source}."),format!("{here} gets a copy of {what}{source}."))
                        }
                        Pass::Move=>(format!("{here} now holds {item} moved from {source}."),format!("{here} gets {item} moved from {source}.")),
                    }
                }
            }
        }
        Store{dest,origin:Some(StoreOrigin::Aggregate{form:Construction::Struct(name),arity,constants,record_copy:Some(false),expanded}),..}=>{
            if let Some(MacroField{mac,name:field,..})=expanded{
                let d=&dest.name;
                let article=type_article(name);
                return (format!("{d} now owns {article} {name} with {field} set by the {mac}! expression."),
                    format!("{d} owns {article} {name} with {field} from the {mac}! expression."))
            }
            let d=&dest.name;
            let article=type_article(name);
            let (detail,short)=if !constants || *arity==0 {
                (String::new(),String::new())
            }else if *arity==1{
                (" Its field is set.".into()," One field set.".into())
            }else{
                (format!(" All {arity} fields are set."),format!(" {arity} fields set."))
            };
            (format!("{d} now owns {article} {name}.{detail}"),format!("{d} owns a new {name}.{short}"))
        }
        Store{dest,origin:Some(StoreOrigin::Aggregate{form,arity,constants,record_copy,..}),..}=>{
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
            let inputs=if *constants{" from constants"}else{""};
            (format!("{d} now holds {form} with {arity} {member}{suffix}{inputs}."),
             format!("{d} holds {form} ({arity} {member}{suffix})."))
        }
        Store{dest,origin:Some(StoreOrigin::ReturnedAdt{type_name,copy,..}),..}=>{
            let action=if *copy{"holds"}else{"owns"};
            let article=type_article(type_name);
            (format!("{} now {action} {article} {type_name}.",dest.name),
             format!("{} {action} {article} {type_name}.",dest.name))
        }
        Store{dest,origin:Some(StoreOrigin::Update{binding}),..}=>(
            format!("This assignment changes {} and requires mut on {binding}.",dest.name),
            format!("Update {} (requires mut on {binding}).",dest.name)),
        Store{dest,origin:Some(StoreOrigin::StaticStr),..}=>(
            format!("{} now holds an {IMMUTABLE} reference to a string literal.",dest.name),
            format!("{} holds a string literal.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::ConstantStr),..}=>(
            format!("{} now holds an {IMMUTABLE} reference to a string constant.",dest.name),
            format!("{} holds a static string slice.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::NamedConstant{item}),..}=>(
            format!("{} now holds a copy of {item}.",dest.name),
            format!("{} gets a copy of {item}.",dest.name)),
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
                    format!("The return value is the {op}{part} using a copy of {name}."))
            }else if dest.components.is_empty(){
                (format!("The caller receives {what} on return."),format!("Give the caller {what}."))
            }else{
                (format!("The caller receives {what} in {}.",dest.name),format!("The {body_noun} returns {what} in {}.",dest.name))
            }
        }
        StaticAccess{name,action,..}=>match action {
            StaticAction::Write{moved,replaced,another}=>{
                let (explain,brief)=if let Some(source)=moved {
                    (format!("Move from {} to {name}.",source.name),format!("Move from {} to {name}.",source.name))
                }else{
                    let det=if *another{"Another"}else{"This"};
                    let prefix=if *another{"Another write"}else{"Write"};
                    (format!("{det} assignment writes a new value to {name}."),format!("{prefix} to {name}."))
                };
                if replaced.is_some(){
                    (format!("The old value in {name} is dropped. {explain}"),format!("Old value in {name} dropped. {brief}"))
                }else{(explain,brief)}
            }
            StaticAction::Copy=>(
                format!("This copies the value in {name}."),
                format!("Copy from {name}.")),
            StaticAction::Lend{callee,mutable,..}=>{
                let how=if *mutable{"mutably"}else{IMMUTABLY};
                (format!("{callee} borrows {name} {how}."),
                 format!("{callee} borrows {name} {how}."))
            }
        },
        StaticInit{dest,mutable,value,..}=>{
            let initial=if *mutable{" initially"}else{""};
            let content=match value{
                InitialContents::Literal=>format!("an {IMMUTABLE} reference to a string literal"),
                InitialContents::Produced{callee}=>format!("the result of {callee}"),
                InitialContents::Array{count}=>format!("an array with {count} element{}",if *count==1{""}else{"s"}),
                InitialContents::Struct{name,fields}=>format!("a struct of type {name} with {fields} field{}",if *fields==1{""}else{"s"}),
                InitialContents::Reference{slice}=>{
                    let target=if *slice{" to a slice"}else{""};
                    format!("{}{target}",with_article(what(dest.ty)))
                }
                InitialContents::Value{label}=>held_value(label),
            };
            let text=format!("{}{initial} holds {content}.",dest.name);
            (text.clone(),text)
        }
        StaticCopy{item,dest,initialized:Some(_),..}=>(
            format!("Copying into {} leaves static {item} holding its initial immutable reference.",dest.name),
            format!("Static {item} keeps its initial immutable reference when {} copies it.",dest.name)),
        StaticCopy{item,dest,..}=>(
            format!("Copying the {} into {} leaves the static {item} intact.",what(dest.ty),dest.name),
            format!("{} gets a copy. Nothing moves out of static {item}.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::StaticRead{item,..}),..}=>(
            format!("{} now holds a copy of the {} in the static {item}.",dest.name,what(dest.ty)),
            format!("{} gets a copy of static {item}.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::Closure),..}=>(
            format!("{} now holds a closure.",dest.name),
            format!("{} holds a closure.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::Scalar|StoreOrigin::Member{constant:true,..}),..}=>(
            format!("{} now holds the assigned value.",dest.name),
            format!("{} gets its value.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::StringAgain{assignment:Reassignment::Replaced{..},..}),..}=>(
            format!("{} now owns the replacement String.",dest.name),
            format!("{} owns the replacement String.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::StringAgain{assignment:Reassignment::Restored{..},..}),..}=>(
            format!("{} owns a String again after the move.",dest.name),
            format!("{} owns a new String.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::OwnedString|StoreOrigin::Member{string:true,..}),..}=>(
            format!("{} now owns a String.",dest.name),
            format!("{} owns a String.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::Member{copied_from:Some(_),..}),..} if dest.ty==Category::Value=>(
            format!("{} now holds a copy.",dest.name),
            format!("{} gets a copy.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::Formatted{..}),..}=>(
            format!("{} now holds the string that format! creates.",dest.name),
            format!("{} owns the format! result.",dest.name)),
        Store{dest,origin:Some(StoreOrigin::Vector{list:Some(list),..}),..}=>{
            let n=list.arity;
            let elements=if n==1{"element"}else{"elements"};
            (format!("{} now owns the new Vec and its {n} {elements}.",dest.name),
                format!("{} owns the Vec and its {n} {elements}.",dest.name))
        }
        Store{dest,origin:Some(StoreOrigin::Vector{..}),..}=>(
            format!("{} now owns the Vec that vec! creates.",dest.name),
            format!("{} owns the vec! result.",dest.name)),
        // A constructed-member proof can already explain the vector
        // entering into_iter. Let its complete chain have priority
        // when the combined description is checked for length.
        Store{iterator:true,..} if proof.execution.iterator_vector && proof.execution.construction.is_none()=>(
            "Rust moves the Vec that vec! creates into the for loop. The loop gets its items from this iterator.".into(),
            "Move from the vec! result to the for loop. The loop receives its iterator.".into()),
        Store{iterator:true,..}=>(
            "The loop gets its items from this iterator.".into(),"The loop receives its iterator.".into()),
        Store{dest,..} if proof.execution.result_type.is_some()=>{
            let t=proof.execution.result_type.as_deref().unwrap();
            if let Some(name)=t.strip_prefix("function item "){
                return (format!("{} now holds {name} as a function.",dest.name),
                    format!("{} gets {name} as a function.",dest.name))
            }
            let action=if t=="closure"{"owns"}else{"holds"};
            let article=if proof.execution.overwrite.is_some() && proof.execution.refill.is_none() &&
                !dest.id.projection.is_empty(){"the new"}else{type_article(t)};
            (format!("{} now {action} {article} {t}.",dest.name),
                format!("{} {action} {article} {t}.",dest.name))
        }
        Store{dest,origin:None,..} if proof.execution.static_ref.is_some()=>{
            let (name,_)=proof.execution.static_ref.as_ref().unwrap();
            (format!("{} now holds an immutable reference to the static {name}.",dest.name),
             format!("{} gets an immutable reference to the static {name}.",dest.name))
        }
        Store{dest,..}=>indexed_receipt(proof, (
            format!("{} now holds {}.",dest.name,with_article(what(dest.ty))),
            format!("{1} gets {0}.",with_article(what(dest.ty)),dest.name))),
        IndirectWrite{anchor,via,replaced:Some(r),..}=>{
            let dest=&r.lhs;
            let value=match &r.value{
                WrittenValue::Moved(p)=>format!("the value moved from {}",p.name),
                WrittenValue::Returned(f)=>format!("{f}’s result"),
                WrittenValue::Constructed(tag)=>format!("the new {tag} value"),
            };
            proof.execution.through.as_deref()
                .and_then(|old| through_receipt(proof, old, &value)).unwrap_or_else(|| {
                let (mut explain,mut brief)=(String::new(),String::new());
                if matches!(via,WriteRoute::Guard(_)){
                    explain=format!("Using the mutable RefCell borrow via {}, ",anchor.name);
                    brief=format!("The write uses the RefMut from {}. ",anchor.name);
                }
                (format!("{explain}Rust drops the old value in {dest} before storing {value}."),
                 format!("{brief}Old value in {dest} dropped. The assignment stores {value}."))
                })
        }
        IndirectWrite{via:WriteRoute::Assignment,..}=>unreachable!("assignment without replacement proof"),
        IndirectWrite{anchor,via:WriteRoute::ReplacedElement{..},..}=>(
            format!("Rust drops the old element of {} before storing the new one.",anchor.name),
            format!("Drop the old element of {} before replacing it.",anchor.name)),
        IndirectWrite{anchor,via:WriteRoute::Indexed(via),..}=>{
            let suffix=via.as_ref().map_or(String::new(),|h|format!(" through {}",h.name));
            (format!("This assignment changes an element of {}{suffix}.",anchor.name),
                format!("Write to an element of {}{suffix}.",anchor.name))
        }
        IndirectWrite{anchor,via:WriteRoute::RawPointer,..}=>(
            format!("This writes through the raw pointer {}.",anchor.name),
            format!("Write through raw pointer {}.",anchor.name)),
        IndirectWrite{anchor,via:WriteRoute::Pointer(target),..}=>{
            let name=if target.id.projection.len()==1{format!("through the mutable reference {}",anchor.name)}
                else{format!("to {} through the mutable reference {}",target.name,anchor.name)};
            (format!("This writes {name}."),format!("Write {name}."))
        }
        IndirectWrite{anchor,via:WriteRoute::Guard(_),..}=>(
            format!("This writes through the mutable RefCell borrow obtained via {}.",anchor.name),
            format!("The write uses the RefMut obtained via {}.",anchor.name)),
        IndirectWrite{anchor,via:WriteRoute::Item(h),..}=>(
            format!("This writes through {}, a mutable reference yielded by the loop over {}.",h.name,anchor.name),
            format!("The loop over {} writes through {}.",anchor.name,h.name)),
        IndirectWrite{anchor,via:WriteRoute::Calls{holder,first,second},..}=>(
            format!("This writes through {}, which {} returned after {} borrowed {}.",holder.name,second,first,anchor.name),
            format!("The write uses {} from {} on the result of {}.",holder.name,second,first)),
        ReferentWrite{target,holder,source:Some(q),..}=>(
            format!("Writing through {} makes {} point to {}.",holder.name,target.name,q.name),
            format!("{} now points to {}.",target.name,q.name)),
        ReferentWrite{target,holder,..}=>(
            format!("This writes a new value to {} through {}.",target.name,holder.name),
            format!("{} is updated through {}.",target.name,holder.name)),
        WriteThrough{closure:Some((_,name)),..}=>(
            format!("The FnMut closure writes to {name} through its captured mutable reference."),
            if prefix(proof).is_none() {
                format!("{name} written through the FnMut closure’s mutable capture.")
            } else {
                format!("{name} is written through the FnMut closure’s mutable capture.")
            }),
        WriteThrough{dest,..}=>(
            format!("This assignment writes a new {} to {}.",what(dest.ty),dest.name),
            format!("{} is written here.",dest.name)),
        Drop{decision:DropDecision::Inside{frame,future:Some((_,_,_,arg)),..},..}=>(
            format!("If {frame} runs to completion, it drops the value from parameter {arg}."),
            format!("{frame} drops parameter {arg} on normal completion.")),
        Drop{place,decision:DropDecision::Inside{frame,..},..}=>(
            format!("Inside {frame}, Rust drops {} here.",place.name),
            format!("{} dropped inside {frame}.",place.name)),
        Drop{place,decision:DropDecision::Runtime{how,..},..}=>{
            let p=&place.name;
            match how{
                Lowering::Member{owner}=>(format!("Rust drops {p} as part of {}.",owner.name),format!("{p} dropped with {}.",owner.name)),
                Lowering::Whole=>(format!("Rust drops {p} here."),format!("{p} dropped.")),
                Lowering::Flag if proof.execution.retained_slice.is_some()=>{
                    let text=format!("Rust drops {p} only if it still holds a value.");
                    (text.clone(),text)
                }
                Lowering::Flag=>(format!("Rust checks a drop flag before dropping {p}."),format!("{p} dropped only if its flag is set.")),
                Lowering::Discriminant if proof.execution.brief_empty_variant=>(
                    format!("There’s nothing left in {p} to drop."),format!("Nothing to drop in {p} here.")),
                Lowering::Discriminant=>(format!("Rust must check the variant before dropping {p}."),format!("Dropping {p} requires a variant check.")),
                Lowering::Parts=>(format!("Rust drops the remaining initialized parts of {p} separately."),format!("Initialized parts of {p} dropped.")),
                Lowering::ConditionalParts=>(format!("Rust checks which parts of {p} still need dropping."),format!("Only initialized parts of {p} are dropped.")),
                Lowering::Allocation=>{
                    let parts=proof.execution.drop_step.as_ref()
                        .map_or(&[][..], |step| step.payload.as_slice());
                    box_payload_order(place,parts,false)
                },
                Lowering::ConditionalAllocation=>(format!("Rust checks a drop flag before running the Box destructor for {p}."),format!("The Box in {p} is dropped if its flag is set.")),
            }
        }
        Drop{place,decision:DropDecision::Variant{..},flag:false,..} if proof.execution.empty_tag.is_some()=>{
            let variant=&proof.execution.empty_tag.as_ref().unwrap().2;
            let text=format!("{} is {variant} here, so there’s no payload to drop.",place.name);
            (text.clone(),text)
        }
        Drop{place,decision:DropDecision::Variant{variant},flag:false,..} if proof.execution.variant_gate==Some(true)=>{
            let label=&place.name;
            let name=&variant.variant;
            let mut text=format!("Rust checks {label}’s variant. For {name}, Rust drops the payload only if its flag is set.");
            if prefix(proof).is_some_and(|cue| cue.split_whitespace().count()+text.split_whitespace().count()>25) {
                text=format!("Rust checks {label}. For {name}, the drop flag determines whether the contents are dropped.");
            }
            (text.clone(),text)
        }
        Drop{place,decision:DropDecision::Variant{..},flag:false,..}=>(
            format!("Rust checks the variant of {} to decide what to drop.",place.name),
            format!("Rust checks the variant of {}.",place.name)),
        Drop{place,decision:DropDecision::Variant{..},flag:true,..} if proof.execution.selected_payload.is_some()=>(
            format!("Rust drops {}.",place.name),
            format!("{} dropped.",place.name)),
        Drop{place,decision:DropDecision::Variant{..},flag:true,..}=>(
            format!("Rust drops {} only if its drop flag is set.",place.name),
            format!("{} dropped only if its flag is set.",place.name)),
        Drop{place,decision:DropDecision::Direct,flag:true,..} if proof.execution.empty_drop=>(
            format!("Rust skips {} here because it holds no value.",place.name),
            format!("Nothing to drop in {} here.",place.name)),
        Drop{place,decision:DropDecision::Direct,flag:true,temporary:false,..} if proof.execution.definite_drop==Some(true)=>
            drop_on_return(proof,&place.name),
        Drop{place,decision:DropDecision::Direct,flag:true,..} if proof.execution.definite_drop.is_some()=>(
            format!("Rust drops {} here.",place.name),format!("{} dropped.",place.name)),
        Drop{place,flag,..} if *flag=>{
            let long=format!("Rust checks a drop flag and drops {} only if it still holds a value.",place.name);
            let explain=if prefix(proof).is_some_and(|cue|cue.split_whitespace().count()+long.split_whitespace().count()>25) {
                format!("Rust checks a drop flag and drops {} only if initialized.",place.name)
            }else{long};
            (explain,format!("{} dropped if initialized.",place.name))
        },
        Drop{place,decision:DropDecision::BoxDestructor,..}=>{
            let parts=proof.execution.drop_step.as_ref()
                .map_or(&[][..], |step| step.payload.as_slice());
            box_payload_order(place,parts,false)
        },
        Drop{place,decision:DropDecision::Replacement{..},..}=>{
            let name=&place.name;
            match &proof.execution.prior_variant {
                Some(verify::PriorVariant::Empty { name: variant, installed: true, .. }) => (
                    format!("{name} held {variant}, so there is nothing to drop."),
                    format!("Nothing to drop in {variant}.")),
                Some(verify::PriorVariant::Empty { name: variant, .. }) => (
                    format!("{name} gets a new value. It held {variant}, so there is nothing to drop."),
                    format!("{name} gets a new value. Nothing to drop in {variant}.")),
                Some(verify::PriorVariant::Uncertain) => (
                    format!("Rust drops the old resource in {name}, if any, before replacing the value."),
                    format!("Old resource in {name} dropped, if any.")),
                None => (
                    format!("Rust drops the old value in {name} before replacing it."),
                    format!("Old value in {name} dropped.")),
            }
        }
        Drop{decision:DropDecision::Unwind{staged:Some(source),..},..}=>(
            format!("Rust drops the value moved from {} during cleanup.",source.name),
            format!("Value moved from {} dropped during cleanup.",source.name)),
        Drop{place,decision:DropDecision::Unwind{..},..}=>(
            format!("{} is dropped during unwind cleanup.",place.name),
            format!("{} dropped during cleanup.",place.name)),
        Drop{place,decision:DropDecision::Fields{..},..}=>(
            format!("Rust drops the initialized fields of {} separately.",place.name),
            format!("Initialized fields of {} dropped.",place.name)),
        Drop{place,decision:DropDecision::ConditionalFields{..},..}=>(
            format!("Rust checks a drop flag to drop only the initialized parts of {}.",place.name),
            format!("Only initialized parts of {} dropped.",place.name)),
        Drop{decision:DropDecision::Partial{parts},temporary:true,..}=>(
            format!("Rust skips {} and drops the remaining initialized fields.",parts.skipped.name),
            format!("Initialized fields dropped, skipping {}.",parts.skipped.name)),
        Drop{place,decision:DropDecision::Partial{parts},..} if parts.moved=>{
            let moved=if proof.execution.moved_elements.is_empty(){format!("{} was moved out.",parts.skipped.name)}
                else{moved_fields(&proof.execution.moved_elements,false,false)};
            (format!("The remaining fields of {} are dropped. {moved}",place.name),
             format!("{moved} Remaining fields of {} dropped.",place.name))
        }
        Drop{place,decision:DropDecision::Partial{parts},..}=>(
            format!("Rust drops the initialized fields of {} and skips uninitialized {}.",place.name,parts.skipped.name),
            format!("Initialized fields of {} dropped, skipping {}.",place.name,parts.skipped.name)),
        Drop{decision:DropDecision::Guard{guard:g},..}=>{
            let kind=if g.exclusive{"RefMut"}else{"Ref"};
            (format!("Rust drops the temporary {kind} guard here."),format!("The {kind} guard is dropped."))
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
            (format!("Rust drops {which}."),format!("{which} is dropped."))
        }
        Drop{temporary:true,decision:DropDecision::Direct,flag:false,..} if proof.execution.empty_temporary.is_some()=>{
            let tag = proof.execution.empty_temporary.as_ref().unwrap();
            (format!("this temporary holds {tag}, so there is nothing to drop."),
             format!("Nothing to drop in {tag}."))
        }
        Drop{temporary:true,decision:DropDecision::Direct,flag:false,..} if proof.execution.shared_iterator_drop=>(
            "Rust drops this iterator once, on early exit or when next() returns None.".into(),
            "One iterator drop on early exit or when next() returns None.".into()),
        Drop{place,temporary:true,..}=>(
            format!("Rust drops {} here.",place.name),format!("{} dropped.",place.name)),
        Drop{place,decision:DropDecision::Direct,scope_resource:Some(true),..}
            if proof.execution.scope_contents.is_some()=>{
            let (a,b)=drop_contents(proof);
            (format!("{} goes out of scope. {a}",place.name),format!("{} goes out of scope. {b}",place.name))
        }
        Drop{place,scope_resource:Some(resource),..}=>{
            let (long,short) = if *resource {
                resource_drop(proof)
            } else {
                ("Its value is dropped.".to_owned(), "Value dropped.".to_owned())
            };
            (format!("{} goes out of scope. {long}",place.name),
             format!("{} goes out of scope. {short}",place.name))
        }
        Drop{place,..}=>(
            format!("The value in {} is dropped here.",place.name),
            format!("{} dropped.",place.name)),
        StorageEnd{place,..} if proof.execution.guard_exits.is_some()=>{
            let where_ = if proof.execution.guard_exits.as_deref().and_then(|p|p.passed) == Some(true) {
                "here"
            } else {
                "then"
            };
            (format!("{} goes out of scope {where_}.", place.name),
             format!("{} leaves scope {where_}.", place.name))
        }
        StorageEnd{place,..} if proof.execution.skipped_binding => (
            format!("If {0} is bound, {0} goes out of scope.",place.name),
            format!("If {0} is bound, {0} leaves scope.",place.name)),
        StorageEnd{place,parameter:true,..}=>(
            format!("Parameter {} goes out of scope when the {body_noun} returns.",place.name),
            format!("{} goes out of scope on return.",place.name)),
        StorageEnd{place,..} if proof.execution.bound_returns.is_some()=>{
            let name=&place.name;
            match proof.execution.bound_returns.as_deref().unwrap(){
                verify::scope_exit::BoundReturns::Skipped=>
                    without_initializing(proof,name,&format!(" Rust skips binding {name}.")),
                verify::scope_exit::BoundReturns::Declared=>
                    without_initializing(proof,name,&format!(" {name} was in scope but unreadable.")),
                verify::scope_exit::BoundReturns::ByStage(exits)=>{
                    let text=if exits.iter().all(|s|s.1){
                        format!("Rust skips binding {name} if ? returns early during {name}’s initializer. Once bound, {name} leaves scope when ? returns early.")
                    }else{
                        format!("Rust skips binding {name} if a return interrupts {name}’s initializer. Once bound, {name} leaves scope on return.")
                    };
                    (text.clone(),text)
                }
                verify::scope_exit::BoundReturns::DuringOrAfter=>{
                    let text=format!("Rust skips binding {name} if it’s still evaluating {name}’s initializer. Otherwise {name} leaves scope.");
                    (text.clone(),text)
                }
                verify::scope_exit::BoundReturns::Later(exits)=>{
                    if let Some((a,b)) = question_stages(proof) {
                        let words=format!("When L{a}’s ? takes the early exit, {name} isn’t in scope yet. When L{b}’s ? takes the early exit, {name} goes out of scope.");
                        return (words.clone(),words);
                    }
                    let at=if exits.iter().all(|s|s.1){"When ? returns early on"}else{"On return at"};
                    let rows=exits.iter().map(|s|s.0).collect::<BTreeSet<_>>().into_iter()
                        .map(|l|format!("L{l}")).collect::<Vec<_>>();
                    let lines=connect(&rows.iter().map(String::as_str).collect::<Vec<_>>(),"or");
                    let lead=format!("Rust hasn’t bound {name} yet. {at} {lines}, {name}");
                    let full=format!("{lead} goes out of scope.");
                    let short=format!("{lead} leaves scope.");
                    if prefix(proof).is_some_and(|s|s.split_whitespace().count()+full.split_whitespace().count()>25){
                        (short.clone(),short)
                    }else{(full,short)}
                }
            }
        }
        StorageEnd{place,initialized:Some(false),..}=>without_initializing(proof,&place.name,""),
        StorageEnd{place,..} if names_return(proof)=>{
            let p=&place.name;
            let which=return_lines(proof);
            (format!("{p} goes out of scope on return at {which}."),format!("{p} leaves scope on return at {which}."))
        }
        StorageEnd{place,initialized:None,..} if !proof.execution.early_exits.is_empty()
            || proof.execution.jump.is_some()=>(
            format!("The scope for {} ends.",place.name),
            format!("End of scope for {}.",place.name)),
        StorageEnd{place,initialized:None,..}=>(
            format!("The scope for {} ends here.",place.name),
            format!("End of scope for {}.",place.name)),
        StorageEnd{place,..}=>{
            let name = &place.name;
            match proof.execution.chain_step.as_ref() {
                Some(verify::ChainStep::LeftOnFalse(line,_))=>(
                    format!("{name} goes out of scope after the move on L{line}."),
                    format!("{name} leaves scope after the move on L{line}.")),
                _=>(format!("{name} goes out of scope."), format!("{name} leaves scope.")),
            }
        }
        Access{place,..} if proof.execution.reborrow_entry.is_some() && !proof.execution.brief_read_only=>{
            let r=&place.name;
            (format!("*{r} is {IMMUTABLY} borrowed as this branch starts. You can’t assign to *{r} or borrow it mutably then."),
             format!("*{r} is {IMMUTABLY} borrowed on entry. No assignment to *{r} or mutable borrow of *{r} then."))
        }
        Access{place,..} if proof.execution.reborrow_entry.is_some()=>{
            let r=&place.name;
            (format!("*{r} is immutably borrowed as this branch starts. You can’t change *{r} through {r} while that borrow lasts."),
             format!("*{r} is immutably borrowed on entry to this branch. You can’t change it then."))
        }
        Access{place,access:super::Access::ReferenceSlot,..} if proof.execution.field_borrows.is_some()=>{
            let detail=proof.execution.field_borrows.as_ref().unwrap();
            let r=&place.name;
            let from=match detail.lines.as_slice() {
                [] => None,
                [line] => Some(format!("the mutable reborrow from L{line}")),
                _ => Some(format!("a mutable reborrow through {r}")),
            };
            if let Some(from)=from {
                return (format!("{r} holds a mutable reference here. While {from} lasts, you can’t use {r} as a whole."),
                        format!("While {from} lasts, you can’t use {r} as a whole."));
            }
            let a=&detail.loans[0].source.name;
            let (long,short)=match detail.loans.get(1) {
                None => (
                    format!("While {a} is mutably borrowed, you can’t use {a} through {r} or borrow the whole target."),
                    format!("Mutable borrow of {a}. No use of {a} through {r} or borrow of the whole target.")
                ),
                Some(second) if second.kind==LoanKind::Mutable=>{
                    let b=&second.source.name;
                    (format!("While {a} and {b} are mutably borrowed, you can’t use either through {r} or borrow the whole target."),
                     format!("Mutable borrows of {a} and {b}. No use of either through {r} or borrow of the whole target."))
                }
                Some(second)=>{
                    let b=&second.source.name;
                    (format!("Through {r}, you can’t use mutably borrowed {a}, assign to immutably borrowed {b} or borrow the whole target."),
                     format!("Through {r}, no use of mutably borrowed {a}, assignment to immutably borrowed {b} or borrow of the whole target."))
                }
            };
            (format!("{r} holds a mutable reference here. {long}"),format!("{r} holds a mutable reference. {short}"))
        }
        Access{place,access:super::Access::ReferenceSlot,..}
            if proof.execution.shared_target.is_some() && !proof.execution.brief_read_only=>{
            let r=&place.name;
            (format!("*{r} is {IMMUTABLY} borrowed here. You can’t assign to *{r} or borrow it mutably."),
             format!("*{r} is {IMMUTABLY} borrowed. No assignment to *{r} or mutable borrow of *{r}."))
        }
        Access{place,access:super::Access::ReferenceSlot,..} if proof.execution.shared_target.is_some()=>{
            let r=&place.name;
            (format!("*{r} is immutably borrowed here. You can’t change *{r} using {r}."),
             format!("*{r} is immutably borrowed. You can’t change *{r} using {r}."))
        }
        Access{place,access:super::Access::Read,..}
            if proof.execution.shared_target.is_some() && !proof.execution.brief_read_only=>{
            let r=&place.name;
            (format!("*{r} is {IMMUTABLY} borrowed here. You can read through {r}, but can’t assign to *{r} or borrow it mutably."),
             format!("*{r} is {IMMUTABLY} borrowed. You can read through {r}. No assignment to *{r} or mutable borrow of *{r}."))
        }
        Access{place,access:super::Access::Read,..} if proof.execution.shared_target.is_some()=>{
            let r=&place.name;
            (format!("*{r} is immutably borrowed here. You can read through {r}, but you can’t change *{r} through it."),
             format!("*{r} is immutably borrowed. You can read through {r}, but can’t write through it."))
        }
        Access{iterator:true,access:super::Access::Read,..}=>(
            "The loop holds this iterator between iterations.".into(),
            "The loop holds its iterator here.".into()),
        Access{place,gap:Some(free),copy:true,..} if free.writable=>(
            format!("You can read, copy, borrow or change {} here.",place.name),
            format!("Read, copy, borrow or change {} here.",place.name)),
        Access{place,gap:Some(free),owned_type:None,..} if free.writable && free.movable=>(
            format!("You can read, borrow, change or move {} here.",place.name),
            format!("Read, borrow, change or move {} here.",place.name)),
        Access{place,gap:Some(_),owned_type:None,..}=>stroke_value(proof, &place.name),
        Access{place,gap:None,access:super::Access::SharedDuring|super::Access::Read,..} if proof.execution.scalar.is_some()=>{
            let t=proof.execution.scalar.as_deref().unwrap();
            let p=&place.name;
            (format!("{p} holds {} {t} here.",type_article(t)),format!("{p} holds {} {t}.",type_article(t)))
        }
        Access{place,gap:None,owned_type,access:super::Access::SharedDuring|super::Access::Read,..}
            if proof.execution.mutable_owner=>{
                let p=&place.name;
                match owned_type{
                    Some(t)=>(format!("{p} owns its {t}."),format!("{p} owns its {t}.")),
                    None=>stroke_value(proof,p),
                }
            }
        Access{place,gap:Some(free),owned_type:Some(ty),..}=>{
            let p=&place.name;
            if let Some((line,to,_))=&proof.execution.next_move {
                let dest=&to.name;
                return (format!("{p} owns its {ty} here, until it moves to {dest} on L{line}."),
                    format!("{p} owns its {ty} until the move to {dest} on L{line}."))
            }
            if let Some((line,callee,_,_))=&proof.execution.next_call {
                return (format!("{p} owns its {ty} here, until it moves into {callee} on L{line}."),
                    format!("{p} owns its {ty} until the move into {callee} on L{line}."))
            }
            if free.writable && free.movable {
                (format!("{p} owns its {ty} here. You can read, borrow, change or move it."),
                    format!("{p} owns its {ty}. You can read, borrow, change or move it."))
            }else{
                (format!("{p} owns its {ty}."),format!("{p} owns its {ty}."))
            }
        }
        Access{place,access,readable_fields,copy,holder:borrower,owned_type,..}=>{
            let p=&place.name;
            let actual;
            let access=if let Some(name)=proof.execution.real_partial.as_ref().filter(|_|!matches!(access,super::Access::Refilled{..})){
                actual=super::Access::Partial{missing:name.clone(),readable:None};
                &actual
            }else{access};
            let mut siblings=readable_fields.iter().collect::<Vec<_>>();
            if let Some((_,_,extra))=&proof.execution.field_gap {
                siblings.extend(extra);
                siblings.sort_by(|a,b|a.id.cmp(&b.id));
            }
            let fields=siblings.iter().map(|r|r.name.as_str()).collect::<Vec<_>>();
            let readable=match fields.as_slice(){
                []=>None,[one]=>Some(one.to_string()),[a,b]=>Some(format!("{a} and {b}")),
                [rest @ ..,last]=>Some(format!("{}, and {last}",rest.join(", ")))
            };
            match access {
                super::Access::BeforeBinding{binding,last,..}=>(
                    if proof.execution.shadows_binding {
                        format!("The new {binding} isn’t in scope until its let ends.")
                    } else {
                        format!("{binding} isn’t in scope until its let ends.")
                    },
                    if proof.execution.crosses_binding {
                        format!("{binding} comes into scope after the let on L{last}.")
                    } else {
                        format!("{binding} isn’t in scope yet.")
                    }),
                super::Access::Crossing{target,through,specific:false,..}=>{
                    let name=&target.name;
                    let action=if *through{format!("use {name} through {p}")}else{format!("use {name} directly")};
                    (format!("A mutable borrow of {name} from the previous iteration can reach here. While it lasts, you can’t {action}."),
                     format!("During a mutable borrow of {name} from the previous iteration, you can’t {action}."))
                }
                super::Access::Crossing{target,line,mutable,through,reserved,carried,imaginary,conditional,..}=>{
                    let name=&target.name;
                    let kind=if *mutable{"mutable"}else{IMMUTABLE};
                    let what=if *reserved{"planned mutable borrow".to_owned()}else{format!("{kind} borrow")};
                    let when=if *carried{" from the previous iteration"}else{""};
                    let action=if *mutable && !*reserved{"use it directly"}else if *copy{"change it or borrow it mutably"}
                        else{"move it, change it or borrow it mutably"};
                    if *through{
                        let action=if *mutable{"access"}else{"change"};
                        (format!("While L{line}’s {kind} reborrow through {p} lasts, you can’t {action} *{p} through {p}."),
                         format!("During L{line}’s reborrow, you can’t {action} *{p} through {p}."))
                    }else if *conditional&& !*imaginary{
                        (format!("L{line}’s {what} of {name} can reach here. While it lasts, you can’t {action}."),
                         format!("L{line}’s {what} of {name} may still count. During it, you can’t {action}."))
                    }else if *imaginary{
                        (format!("Rust checks L{line}’s {what} of {name} even here. While it counts, you can’t {action}."),
                         format!("Rust still counts L{line}’s {what} of {name}. You can’t {action} during it."))
                    }else{
                        (format!("Rust accounts for L{line}’s {what} of {name}{when}. While it lasts, you can’t {action}."),
                         format!("During L{line}’s {what} of {name}{when}, you can’t {action}."))
                    }
                }
                super::Access::Constraint{target,mutable:true,line,..} |
                super::Access::Contact{target,mutable:true,line,..} if proof.execution.capture_loan.is_some()=>{
                    let name=&target.name;
                    let (kind,access)=if let super::Access::Contact{via:Some(reference),..}=access{
                        ("borrows",format!("use {name} through {}",reference.name))
                    }else if matches!(access,super::Access::Constraint{through:true,..}){
                        ("reborrows",format!("use {name} through {p}"))
                    }else if target.id!=place.id && place.id.contains(&target.id){
                        ("borrows",format!("use {p} as a whole"))
                    }else{
                        ("borrows",format!("use {p} directly"))
                    };
                    if matches!(proof.execution.capture_loan,Some((_,LoanKind::Unique))){
                        (format!("The closure has unique access to {name} from L{line}. While it does, you can’t {access} outside the closure."),
                         format!("Unique closure access to {name} from L{line}. You can’t {access} outside the closure during this borrow."))
                    }else{
                        (format!("The closure {kind} {name} mutably on L{line}. During this borrow, you can’t {access} outside the closure."),
                         format!("Closure {kind} {name} mutably on L{line}. You can’t {access} outside the closure during this borrow."))
                    }
                }
                super::Access::Contact{target,line,reserved,..} if proof.execution.completed_method.is_some()=>{
                    let method=&proof.execution.completed_method.as_ref().unwrap().method;
                    let name=&target.name;
                    let then=if *reserved{
                        if *copy{"While reserved, it prevented assignment and mutable borrowing."}
                        else{"While reserved, it prevented moves, assignment and mutable borrowing."}
                    }else{"During the call, you couldn’t use it directly."};
                    (format!("L{line}’s {method} has returned, ending its mutable borrow of {name}. {then}"),
                     format!("{method} returned. L{line}’s mutable borrow of {name} ended."))
                }
                super::Access::Contact{via:Some(_),window:None,..}=>(
                    format!("This line tracks {p}."),format!("This line tracks {p}.")),
                super::Access::Contact{target,line,via:Some(_),window:Some(window),mutable,reserved,..}=>{
                    let raw=&target.name;
                    let name=match raw.strip_prefix("the ").and_then(|s|s.split_once(" part of ")){
                        Some((tag,slot)) if !tag.contains(' ')=>format!("the value inside {slot}’s {tag}"),
                        _=>raw.clone(),
                    };
                    let subject=name.strip_prefix("the ").map_or_else(||name.clone(),|rest|format!("The {rest}"));
                    if window.until_call {
                        (format!("L{line} reserves a mutable borrow of {name}. Until the call starts, you can read {name}, but you can’t change it or borrow it mutably."),
                         format!("L{line} reserves a mutable borrow of {name}. Read only until the call starts."))
                    }else if *reserved{
                        (format!("L{line} reserves a mutable borrow of {name}. Here you can read {name}, but you can’t change it or borrow it mutably."),
                         format!("L{line} reserves a mutable borrow of {name}. Read only here."))
                    }else if *mutable{
                        (format!("{subject} is mutably borrowed. You can’t use it directly here."),
                         format!("No direct access to {name}."))
                    }else{
                        (format!("{subject} is immutably borrowed. You can’t change it or borrow it mutably here."),
                         format!("No change or mutable borrow of {name}."))
                    }
                }
                super::Access::Contact{target,line,via:None,mutable,reserved,pattern,..}=>{
                    let kind=if *reserved{"planned mutable borrow"}else if *mutable{"mutable borrow"}else{"immutable borrow"};
                        let name=&target.name;
                        let action=if *mutable && !*reserved{"use it directly"}else if *copy{"assign to it or borrow it mutably"}
                            else{"move it, assign to it or borrow it mutably"};
                        if *pattern{
                            (format!("Rust checks L{line}’s {kind} of {name} despite the unreachable arm. During it, you can’t {action}."),
                             format!("Rust checks L{line}’s unreachable {kind} of {name}. You can’t {action} during it."))
                        }else{
                            (format!("While L{line}’s {kind} of {name} lasts, you can’t {action}."),
                             format!("During L{line}’s {kind} of {name}, you can’t {action}."))
                        }
                }
                super::Access::CheckedLoan{target,line,mutable,pattern,reserved,..}=>{
                    let x=&target.name;
                    let action=if *mutable && !*reserved{"use it directly"}else if *copy{"change it or borrow it mutably"}
                        else{"move it, change it or borrow it mutably"};
                    let kind=if *mutable{"mutable"}else{IMMUTABLE};
                    if *pattern{
                        (format!("Rust counts the {kind} borrow of {x} in L{line}’s pattern. Until it ends you can’t {action}."),
                         format!("Rust checks L{line}’s {kind} pattern borrow of {x}. You can’t {action} during it."))
                    }else if *reserved{
                        (format!("L{line} needs to borrow {x} mutably. You can’t {action} here."),
                         format!("L{line} needs mutable access to {x}. You can’t {action} here."))
                    }else{
                        let how=if *mutable{"mutably"}else{IMMUTABLY};
                        if let Some(name)=&proof.execution.borrow_assignment{
                            (format!("When the assignment to {name} on L{line} borrows {x} {how}, you can’t {action} until that borrow ends."),
                             format!("During the {kind} borrow of {x} for {name} on L{line}, you can’t {action}."))
                        }else{
                            (format!("When Rust borrows {x} {how} on L{line}, you can’t {action} until that borrow ends."),
                             format!("During the {kind} borrow of {x} on L{line}, you can’t {action}."))
                        }
                    }
                }
                super::Access::AtBranch{target,line,mutable,ending,..}=>{
                    let kind=if *mutable{"mutable"}else{IMMUTABLE};
                    let x=&target.name;
                    let effect=if *mutable{"use it directly"}else if *copy{"change it or borrow it mutably"}
                        else{"move it, change it or borrow it mutably"};
                    if *ending{
                        (format!("The {kind} borrow of {x} from L{line} ends on this branch. Until then you can’t {effect}."),
                         format!("L{line}’s {kind} borrow of {x} ends here. Until then you can’t {effect}."))
                    }else{
                        (format!("As this branch starts, L{line}’s {kind} borrow of {x} means you can’t {effect}."),
                         format!("{x} starts this branch borrowed. You can’t {effect} during L{line}’s {kind} borrow."))
                    }
                }
                super::Access::Pending{method,line,callback:Some(super::Callback{kept:true,..}),..}=>(
                    format!("{method} on L{line} borrows {p} mutably. You can’t use {p} inside the closure."),
                    format!("{method} borrows {p} mutably. You can’t use {p} inside the closure.")),
                super::Access::Pending{method,line,callback:Some(_),..}=>(
                    format!("{method} on L{line} borrows {p} mutably while the closure runs. You can’t use {p} inside the closure."),
                    format!("{method} borrows {p} mutably. You can’t use {p} inside the closure.")),
                super::Access::Pending{method,line,..}=>{
                    let actions=if *copy{"change it or borrow it mutably"}else{"move it, change it or borrow it mutably"};
                    (format!("{method} on L{line} needs to borrow {p} mutably. You can’t {actions} here."),
                     format!("{method} needs to borrow {p} mutably. You can’t {actions}."))
                }
                super::Access::ArmValue{arm}=>{
                    let value=match owned_type{
                        Some(t) if !*copy=>format!("{p} still owns its {t}"),
                        _=>format!("{p} still holds a value"),
                    };
                    (format!("In {arm}, {value} before the paths rejoin."),format!("In {arm}, {value}."))
                }
                super::Access::CheckedWithPart{whole,line,child,taken}=>{
                    let q=&whole.name;
                    let x=&child.name;
                    (format!("Rust counts L{line}’s move of {q} though it never runs. {x} can move on L{taken}. After the branches meet, you can’t read {p}."),
                     format!("L{line}’s move of {q} never runs but counts. {x} may move on L{taken}. No read of {p} after the branches meet."))
                }
                super::Access::CheckedField{field,readable,line,..}=>{
                    let x=&field.name;
                    let y=&readable.name;
                    (format!("Rust counts L{line}’s move of {x} even though that line never runs. After the branches meet, you can read {y} but not all of {p}."),
                     format!("The move of {x} on L{line} never runs but counts. {y} stays readable, not all of {p}."))
                }
                super::Access::CheckedMove{line,only_dead}=>{
                    let subject=if *only_dead{"that line"}else{"the move"};
                    (format!("Rust counts the move of {p} on L{line} even though {subject} never runs. After the branches meet, you can’t read {p}."),
                     format!("The move of {p} on L{line} never runs but counts. After the branches meet, you can’t read {p}."))
                }
                super::Access::LoopBack{..}=>(
                    format!("Every path that repeats the loop leaves {p} initialized for the next iteration."),
                    format!("{p} is initialized going into the next iteration.")),
                super::Access::Constraint{target,mutable,..} if proof.execution.test_borrow=>{
                    let kind=if *mutable{"mutable"}else{IMMUTABLE};
                    (format!("The {kind} borrow of {} reaches this test, before the paths split.",target.name),
                     format!("{}’s {kind} borrow reaches the test.",target.name))
                }
                super::Access::Constraint{target,mutable:false,through:false,..}
                    if proof.execution.simultaneous_loan.is_some()=>{
                    let shared=&target.name;
                    let exclusive=&proof.execution.simultaneous_loan.as_ref().unwrap()[1].source.name;
                    (format!("{shared} is borrowed immutably and {exclusive} mutably. While both borrows last, you can’t use {p} as a whole."),
                     format!("{shared} borrowed immutably, {exclusive} mutably. {p} can’t be used as a whole."))
                }
                super::Access::Constraint{target,mutable:false,through:false,..}
                    if target.id!=place.id && place.id.contains(&target.id)=>{
                    let field=&target.name;
                    let whole=if *copy{"replace"}else{"move"};
                    let change=if proof.execution.brief_read_only{"change"}else{"assign to"};
                    let via=borrower.as_ref().map_or(String::new(),|h|format!(" through {}",h.name));
                    let full=format!("While {field} is borrowed {IMMUTABLY}{via}, you can’t {whole} {p} as a whole, {change} {field} or borrow {field} mutably.");
                    let short=format!("During {field}’s {IMMUTABLE} borrow, you can’t {whole} all of {p}, {change} {field} or borrow {field} mutably.");
                    if fits_heading(proof,&full,&short){
                        (full,short)
                    }else{
                        // Repeating a projected name three times can displace
                        // the entire restriction from the hit polygon. Keep
                        // the whole-owner conflict separate from operations
                        // on a disjoint sibling or through interior mutability.
                        let block=if *copy{"replace or mutably borrow"}else{"move, replace or mutably borrow"};
                        let (during,brief)=if let Some(h)=borrower{
                            (format!("While {} borrows {field} {IMMUTABLY}",h.name),
                             format!("During {}’s {IMMUTABLE} borrow of {field}",h.name))
                        }else{
                            (format!("While {field} is borrowed {IMMUTABLY}"),
                             format!("During the {IMMUTABLE} borrow of {field}"))
                        };
                        (format!("{during}, you can’t {block} {p} or reassign that part."),
                         format!("{brief}, you can’t {block} {p}."))
                    }
                }
                super::Access::Constraint{specific:false,mutable:true,through:false,..}
                    if proof.execution.pattern_loan.is_some() => {
                    let pair = proof.execution.pattern_loan.as_ref().unwrap();
                    let h = &pair.alternatives[0].receiver.as_ref().unwrap().name;
                    (format!("{h} mutably borrows the String in {p}.0 or {p}.1. You can’t use {p} as a whole during this borrow."),
                     format!("{h} borrows from {p}.0 or {p}.1 mutably. No whole-{p} use."))
                }
                super::Access::Constraint{specific:false,target,mutable,through,..}=>{
                    let how=if *mutable{"mutable"}else{"immutable"};
                    let change=if proof.execution.brief_read_only{"change"}else{"assign to"};
                    let effect=if *through {
                        let verb=if *mutable{"use"}else{change};
                        format!("{verb} {} through {p}",target.name)
                    }else if *mutable{format!("use {p} as a whole")}
                    else if target.id!=place.id && place.id.contains(&target.id){format!("replace {p} as a whole or {change} {}",target.name)}
                    else if *copy{format!("{change} {p} or borrow it mutably")}
                    else{format!("move {p}, {change} it or borrow it mutably")};
                    (format!("While the {how} borrow of {} lasts, you can’t {effect}.",target.name),
                     format!("During {}’s {how} borrow, you can’t {effect}.",target.name))
                }
                super::Access::Constraint{target,mutable:true,through:true,specific:true,..}
                    if proof.execution.lent_through_slot=>{
                    let field=&target.name;
                    (format!("{p} holds a mutable reference here. While {field} is borrowed mutably, you can’t use {p} as a whole."),
                     format!("{field} borrowed mutably. You can’t use {p} as a whole during this borrow."))
                }
                super::Access::Constraint{target,mutable,line,through:true,..}=>{
                    let who=borrower.as_ref().map_or(String::new(),|n|format!(" in {}",n.name));
                    if *mutable{
                        (format!("While the mutable reborrow{who} from L{line} lasts, you can’t use {} through {p}.",target.name),
                        format!("Mutable reborrow from L{line}. No access through {p} while it lasts."))
                    }else if !proof.execution.brief_read_only{
                        (format!("While the {IMMUTABLE} reborrow{who} from L{line} lasts, you can’t assign to {} through {p}.",target.name),
                         format!("Immutable reborrow from L{line}. No assignment through {p} while it lasts."))
                    }else{
                        (format!("While the immutable reborrow{who} from L{line} lasts, you can’t change {} through {p}.",target.name),
                        format!("Immutable reborrow from L{line}. No writes through {p} while it lasts."))
                    }
                }
                super::Access::Constraint{target,mutable,line,..}=>{
                    let how=if *mutable{"mutable"}else{"immutable"};
                    let via=borrower.as_ref().map_or(String::new(),|n|format!(" in {}",n.name));
                    let change=if proof.execution.brief_read_only{"change"}else{"assign to"};
                    let effect=if *mutable{
                        let use_as=if place.id.contains(&target.id) && place!=target{"as a whole"}else{"directly"};
                        format!("use {p} {use_as}")
                    }else if *copy{format!("{change} {p} or borrow it mutably")}
                    else{format!("move {p}, {change} it or borrow it mutably")};
                    let long=if proof.execution.qualified_lender {
                        format!("While L{line}’s {how} borrow of {}{via} lasts, you can’t {effect}.",target.name)
                    } else {
                        format!("While the {how} borrow of {}{via} from L{line} lasts, you can’t {effect}.",target.name)
                    };
                    let detail=if long.split_whitespace().count()>25{
                        let part=if target.id==place.id{p.clone()}else if place.id.contains(&target.id){
                            format!("part of {p}")
                        }else{target.name.clone()};
                        format!("L{line} borrows {part}{via} {}. Until it ends, you can’t {effect}.",
                            if *mutable{"mutably"}else{IMMUTABLY})
                    }else{long};
                    let brief=format!("During {}’s {how} borrow from L{line}, you can’t {effect}.",target.name);
                    let brief=if brief.split_whitespace().count()>24{
                        format!("L{line}’s {how} borrow affects {p}. Until it ends, you can’t {effect}.")
                    }else{brief};
                    (detail,brief)
                }
                super::Access::Reborrowed{holder}=>{
                    let via=holder.as_ref().map_or(String::new(),|h|format!(" in {}",h.name));
                    (format!("While the mutable reborrow{via} lasts, you can’t access the borrowed value through {p}."),
                     format!("{p} reborrowed{via}. No access through {p}."))
                }
                super::Access::StaticReadDenied=>{
                    let s=format!("Rust won’t let you read {p} here.");
                    (s.clone(),s)
                }
                super::Access::ConditionalTemporary=>("Only some paths create this temporary.".into(),"Only some paths create this temporary.".into()),
                super::Access::TemporaryPartial{..}=>(
                    "Part of this temporary was moved out, so you can’t use it as a whole.".into(),
                    "Temporary partly moved; can’t use it as a whole.".into()),
                super::Access::NotYet=>(format!("{p} has no value yet."),format!("{p} has no value yet.")),
                super::Access::Initialized | super::Access::StoredValue | super::Access::FieldOfReference { .. } | super::Access::ReferenceSlot
                    if proof.execution.holder_conflict.is_some() => holder::warning(proof,p,*copy,owned_type.as_ref()),
                super::Access::FieldOfReference{root,entry_read_write:true,..}=>(
                    format!("You can read and change {p} through {} here.",root.name),
                    format!("Read or change {p} through {}.",root.name)),
                super::Access::FieldOfReference{root,after_direct_use:Some(_),..}=>{
                    let name=&root.name;
                    (format!("The {body_noun} has finished using {name} directly. The {p} column continues until {name} goes out of scope."),
                     format!("{p} stays on the diagram past the last direct use of {name}."))
                }
                super::Access::FieldOfReference{root,after_direct_use:None,..}=>{
                    let kind=if root.ty==Category::MutRef{"mutable"}else{"immutable"};
                    let name=&root.name;
                    (format!("{p} is a field of the value behind the {kind} reference {name}."),
                     format!("{p} is reached through the {kind} reference {name}."))
                }
                super::Access::Initialized=>match owned_type{
                    Some(t) if !*copy=>(format!("{p} owns its {t}."),format!("{p} owns its {t}.")),
                    Some(t)=>{let ty=held_value(t);(format!("{p} holds {ty} here."),format!("{p} holds {ty}."))},
                    None=>stroke_value(proof,p),
                },
                super::Access::StoredValue=>(format!("{p} still holds a value."),format!("{p} holds a value.")),
                // A loan during evaluation of a boundary statement
                // need not extend into the gap after that statement.
                super::Access::SharedDuring if *copy && place.ty==Category::Value=>
                    (format!("{p} holds a value of a Copy type."),format!("{p} holds a Copy value.")),
                super::Access::Read if proof.execution.across_for_header=>{
                    let text=format!("On each pass, {p} holds an immutable reference.");
                    (text.clone(),text)
                }
                super::Access::SharedDuring|super::Access::Read=>match owned_type {
                    Some(ty) if *copy=>(format!("{p} owns its {ty} here. This value’s type implements Copy."),
                        format!("{p} owns its {ty}. Its type is Copy.")),
                    Some(ty)=>(format!("{p} owns its {ty}."),format!("{p} owns its {ty}.")),
                    None if *copy && place.ty==Category::Value=>(format!("{p} holds a value of a Copy type."),format!("{p} holds a Copy value.")),
                    None if proof.execution.stroke_value.is_some()=>stroke_value(proof,p),
                    None=>(format!("{p} holds {} here.",with_article(what(place.ty))),
                        format!("{p} holds {}.",with_article(what(place.ty)))) ,
                },
                super::Access::Moved { possible:true } | super::Access::Refilled { part:None, partial:false }
                    if proof.execution.loop_join.is_some() => (
                        format!("After the loop, Rust treats {p} as possibly moved. You can’t read it then."),
                        format!("After the loop, Rust treats {p} as possibly moved. No read then.")),
                super::Access::Refilled{part,partial}=>{
                    if let Some(q)=proof.execution.real_partial.as_ref(){
                        let moved=&q.name;
                        return (format!("{moved} was moved out. You can’t use {p} as a whole until {moved} is definitely initialized again."),
                            format!("{moved} moved out. Reading all of {p} requires reinitializing {moved}."))
                    }
                    let needed=part.as_ref().map_or(p.as_str(),|q|q.name.as_str());
                    if *partial {
                        (format!("Part of {p} may have been moved out. You can’t use {p} as a whole until {needed} is definitely initialized again."),
                         format!("Partial move. Reading all of {p} requires reinitializing {needed}."))
                    }else{
                        (format!("{p} may have been moved out. You can’t read it until it’s definitely initialized again."),
                         format!("{p} may have moved. No read until it has a value again."))
                    }
                }
                super::Access::UntilDead=>(
                    format!("{p} may have been moved out. You can’t read this binding again before it goes out of scope."),
                    format!("Possible move of {p}. No further read of this binding.")),
                super::Access::ReferenceSlot if place.ty==Category::SharedRef=>(
                    format!("{p} holds an immutable reference."),format!("{p}, immutable reference.")),
                super::Access::ReferenceSlot=>{
                    let kind=if place.ty==Category::MutRef{"a mutable"}else{"an immutable"};
                    (format!("{p} holds {kind} reference here."),format!("{p} holds {kind} reference."))
                }
                super::Access::Moved{possible:true} if proof.execution.block_join.is_some()=>(
                    format!("At the block’s exit, {p} may have been moved out, so you can’t read it."),
                    format!("At the block’s exit, {p} may have moved. No read there.")),
                super::Access::Moved{possible:true}=>(
                    format!("{p} may have been moved out on an earlier path, so you can’t read it here."),
                    format!("{p} may have moved. No read here.")),
                super::Access::MovedOrUnassigned { .. } => (
                    format!("{p} was either moved out or never given a value. You can’t use it here."),
                    format!("{p} was moved or never given a value.")),
                super::Access::Moved{possible:false}=>(
                    format!("{p} was moved out, so you can’t read it here."),
                    format!("{p} moved, no read here.")),
                super::Access::BoxContents{possible}=>{
                    let verb=if *possible{"may have been"}else{"were"};
                    let (whole, short) = retained_box(proof, p);
                    (format!("The contents of {p} {verb} moved out. {whole}"),
                     format!("Contents {verb} moved out of {p}. {short}"))
                }
                super::Access::Partial{missing,..} if proof.execution.retained_box=>{
                    let fields=match proof.execution.moved_elements.as_slice(){
                        []=>std::slice::from_ref(missing),
                        fields=>fields,
                    };
                    let tail=readable.as_ref().map_or(String::new(),|r|format!(" You can still read {r}."));
                    let short=readable.as_ref().map_or(String::new(),|r|format!(" {r} still usable."));
                    let (whole, brief) = retained_box(proof, p);
                    (format!("{} {whole}{tail}",moved_fields(fields,false,false)),
                     format!("{} {brief}{short}",moved_fields(fields,false,true)))
                }
                super::Access::PartMoved{..} if proof.execution.variant_pairs.is_some()=>{
                    let ([a,b],pair)=proof.execution.variant_pairs.as_ref().unwrap();
                    let (moved,brief)=match pair {
                        Some([x,y])=>{
                            let fields=format!("{a}’s {x} field or {b}’s {y} field");
                            (format!("{fields} moved out, possibly both fields of that variant."),
                             format!("{fields} moved out, possibly both fields of that variant."))
                        }
                        None=>(format!("Both fields of {a} or both fields of {b} were moved out."),
                               format!("Both fields of {a} or both fields of {b} moved out.")),
                    };
                    (format!("{moved} You can’t use {p} as a whole."),format!("{brief} No whole use of {p}."))
                }
                super::Access::PartMoved{missing:Some(first),..}|super::Access::Partial{missing:first,..}
                    if !proof.execution.conditional_fields.is_empty()=>{
                    let other=field_list(&proof.execution.conditional_fields,true);
                    let names=match proof.execution.moved_elements.as_slice(){
                        []=>std::slice::from_ref(first),
                        fields=>fields,
                    };
                    let possible=matches!(access,super::Access::PartMoved{..});
                    let tail=readable.as_ref().map_or(String::new(),|r|format!(" You can still read {r}."));
                    let short=readable.as_ref().map_or(String::new(),|r|format!(" {r} still usable."));
                    if let Some((row, _, _)) = proof.execution.closing_move {
                        (format!("By the end of L{row}, {} {other} may have been moved out. You can’t use {p} as a whole.{tail}",moved_fields(names,possible,false)),
                         format!("By the end of L{row}, {} Possible move of {other}. No whole use of {p}.{short}",moved_fields(names,possible,true)))
                    }else if proof.execution.exhaustive_pair {
                        (format!("{} Either {other} was moved out. You can’t use {p} as a whole.{tail}",moved_fields(names,possible,false)),
                         format!("{} Either {other} moved out. No whole use of {p}.{short}",moved_fields(names,possible,true)))
                    }else{
                        (format!("{} {other} may have been moved out. You can’t use {p} as a whole.{tail}",moved_fields(names,possible,false)),
                         format!("{} Possible move of {other}. No whole use of {p}.{short}",moved_fields(names,possible,true)))
                    }
                }
                super::Access::PartMoved{..} if !proof.execution.exclusive_moves.is_empty()=>{
                    let options=alternative_fields(&proof.execution.exclusive_moves,p);
                    let tail=readable.as_ref().map_or(String::new(),|r|format!(" You can still read {r}."));
                    let short=readable.as_ref().map_or(String::new(),|r|format!(" {r} still usable."));
                    if proof.execution.one_moved {
                        (format!("Either {options} was moved out. You can’t use {p} as a whole.{tail}"),
                         format!("Either {options} moved out. No whole use of {p}.{short}"))
                    }else{
                        (format!("{options} may have been moved out. You can’t use {p} as a whole.{tail}"),
                         format!("Possible move of {options}. No whole use of {p}.{short}"))
                    }
                }
                super::Access::PartMoved{..}|super::Access::Partial{..} if !proof.execution.moved_elements.is_empty()=>{
                    let moved=&proof.execution.moved_elements;
                    let possible=matches!(access,super::Access::PartMoved{..});
                    let when=match &proof.execution.field_gap{
                        Some((line,true,_))=>format!("After the assignment on L{line}, "),
                        Some((line,false,_))=>format!("Before L{line}, "),
                        _=>String::new(),
                    };
                    let you=if when.is_empty(){"You"}else{"you"};
                    let tail=readable.as_ref().map_or(String::new(),|r|format!(" {when}{you} can still read {r}."));
                    let short=readable.as_ref().map_or(String::new(),|r|format!(" {when}{r} still usable."));
                    (format!("{} You can’t use {p} as a whole.{tail}",moved_fields(moved,possible,false)),
                     format!("{} No whole use of {p}.{short}",moved_fields(moved,possible,true)))
                }
                super::Access::PartMoved{..}|super::Access::Partial{..} if proof.execution.field_gap.is_some()=>{
                    let (line,after,_)=proof.execution.field_gap.as_ref().unwrap();
                    let before=if *after{"After the assignment on"}else{"Before"};
                    let fields=readable.unwrap();
                    let moved=match access{
                        super::Access::Partial{missing,..}=>format!("{} moved out",missing.name),
                        _=>format!("Part of {p} may have moved"),
                    };
                    (format!("{moved}. You can’t use {p} as a whole. {before} L{line}, you can still read {fields}."),
                     format!("{moved}. No whole use of {p}. {before} L{line}, {fields} still usable."))
                }
                super::Access::PartMoved{missing,..}=>{
                    let tail=readable.as_ref().map_or(String::new(),|r|format!(" You can still read {r}."));
                    let short=readable.as_ref().map_or(String::new(),|r|format!(" {r} still usable."));
                    let part=missing.as_ref().map_or_else(||format!("Part of {p}"),|m|m.name.clone());
                    (format!("{part} may have been moved out. You can’t use {p} as a whole.{tail}"),
                    if missing.is_some(){format!("Possible move of {part}. No whole use of {p}.{short}")}else{format!("Possible partial move. No whole use of {p}.{short}")})
                }
                super::Access::Partial{missing:part,..} if p=="this temporary"=>
                    partial_temporary(proof,&part.name,false),
                super::Access::Partial{missing:part,..}=>match readable {
                    Some(other)=>(format!("{} was moved out, so you can’t use {p} as a whole. You can still read {other}.",part.name),
                      format!("{} moved out. {other} still usable.",part.name)),
                    None=>(format!("{} was moved out, so you can’t use {p} as a whole.",part.name),
                      format!("{} moved out. No whole use of {p}.",part.name))
                },
                super::Access::SharedLoan|super::Access::ExclusiveLoan
                    if proof.execution.tracked_holder.is_some() && proof.execution.capture_loan.is_none()
                        && (!proof.execution.carriers.is_empty() || borrower.is_some())=>{
                    let tracked=proof.execution.tracked_holder.as_ref().unwrap();
                    let holders=if proof.execution.carriers.is_empty() {
                        vec![borrower.as_ref().unwrap().name.as_str()]
                    }else{
                        proof.execution.carriers.iter().map(|(n,_)|n.name.as_str()).collect::<Vec<_>>()
                    };
                    let who=names(&holders);
                    let exclusive=matches!(access,super::Access::ExclusiveLoan);
                    let how=if exclusive{"mutably"}else{IMMUTABLY};
                    let keeps=if holders.len()==1{"keeps"}else{"keep"};
                    let brief=format!("{who} {keeps} {p} {how} borrowed.");
                    let (state,short)=if let Some(field)=&tracked.field {
                        let field=&field.name;
                        (format!("Even after the write to {field}, Rust keeps {p} {how} borrowed for {who}."),
                         format!("The write to {field} leaves {p} {how} borrowed for {who}."))
                    }else if tracked.signature {
                        (format!("The signature keeps {p} {how} borrowed for {who}."),brief)
                    }else{
                        (format!("Rust keeps {p} {how} borrowed for uses of {who}."),brief)
                    };
                    if exclusive {
                        (format!("{state} You can’t use {p} directly here."),format!("{short} No direct use."))
                    }else{
                        if !proof.execution.brief_read_only {
                            return (shared_calls(proof,&state,p,*copy),short);
                        }
                        let right=if *copy{format!("You can read or copy {p}. No reassignment or mutable borrow.")}
                            else{format!("You can read {p}, but can’t move, reassign or mutably borrow it.")};
                        (format!("{state} {right}"),short)
                    }
                }
                super::Access::ExclusiveLoan if proof.execution.result_holder.is_some()=>{
                    let h=&proof.execution.result_holder.as_ref().unwrap().name;
                    let target=if proof.execution.carriers.is_empty(){
                        proof.execution.exclusive.as_ref().unwrap_or(place)
                    }else{place};
                    let suffix=if place.id.contains(&target.id) && target.id!=place.id{" as a whole"}else{" directly"};
                    (format!("Using {h} keeps {}’s mutable borrow active. You can’t use {p}{suffix} here.",target.name),
                     if suffix==" directly"{format!("{h} keeps {} mutably borrowed. No direct access to {p}.",target.name)}
                     else{format!("{h} keeps {} mutably borrowed. No use of {p}{suffix}.",target.name)})
                }
                super::Access::SharedLoan|super::Access::ExclusiveLoan if !proof.execution.carriers.is_empty() &&
                    proof.execution.capture_loan.is_none()=>{
                    let holders=proof.execution.carriers.iter().map(|(n,_)|n.name.as_str()).collect::<Vec<_>>();
                    let through=match holders.as_slice(){
                        [one]=>one.to_string(),
                        [a,b]=>format!("{a} and {b}"),
                        [a,b,c]=>format!("{a}, {b} and {c}"),
                        _=>unreachable!()
                    };
                    if matches!(access,super::Access::ExclusiveLoan) &&
                        proof.execution.carriers.iter().any(|(n,_)|n.ty==Category::SharedRef){
                        // Polonius proves that a use of this holder keeps
                        // the mutable loan live. Its type can still be &
                        // (even &&mut), which never grants mutable access.
                        let (kind,keeps)=if holders.len()==1{("The immutable reference ","keeps")}else{("","keep")};
                        (format!("{kind}{through} {keeps} the mutable borrow of {p} active. You can’t use {p} directly here."),
                         format!("{kind}{through} {keeps} {p} mutably borrowed. No direct use."))
                    }else if matches!(access,super::Access::ExclusiveLoan){
                        (format!("{p} is mutably borrowed through {through}. You can’t use {p} directly here."),
                         format!("{p} is mutably borrowed through {through}. No direct use."))
                    }else{
                        let start=format!("{p} is borrowed {IMMUTABLY} through {through}.");
                        if proof.execution.brief_read_only {
                            let right=if *copy{format!("You can read or copy {p}, but can’t assign to it or borrow it mutably.")}
                                else{format!("You can read {p}, but can’t move it, assign to it or borrow it mutably.")};
                            (format!("{start} {right}"),format!("{p} is read-only while borrowed through {through}."))
                        } else {
                            (shared_calls(proof,&start,p,*copy),format!("{start} {}",shared_limits(*copy)))
                        }
                    }
                }
                super::Access::SharedLoan if !proof.execution.brief_read_only=>{
                    let start=if let Some(who)=borrower {
                        format!("{p} is borrowed {IMMUTABLY} through {}.",who.name)
                    }else if *copy{
                        format!("{p} is {IMMUTABLY} borrowed.")
                    }else{
                        format!("{p} is borrowed {IMMUTABLY}.")
                    };
                    (shared_calls(proof,&start,p,*copy),format!("{start} {}",shared_limits(*copy)))
                }
                super::Access::SharedLoan if borrower.is_some() && *copy=>{
                    let who=&borrower.as_ref().unwrap().name;
                    (format!("{p} is borrowed immutably through {who}. You can read or copy {p}, but can’t assign to it or borrow it mutably."),
                     format!("{p} is read-only through the immutable borrow in {who}."))
                }
                super::Access::SharedLoan if borrower.is_some() && !*copy=>{
                    let who=&borrower.as_ref().unwrap().name;
                    (format!("{p} is borrowed immutably through {who}. You can read {p}, but can’t move it, assign to it or borrow it mutably."),
                     format!("{p} is borrowed through {who}. Read-only here."))
                }
                super::Access::SharedLoan if *copy=>(
                    format!("{p} is {IMMUTABLY} borrowed. You can read or copy {p}, but you can’t assign to it or borrow it mutably."),
                    format!("{p} is {IMMUTABLY} borrowed. Read-only here.")),
                super::Access::SharedLoan=>(
                    format!("{p} is borrowed {IMMUTABLY}. You can read {p}, but you can’t move it, assign to it or borrow it mutably."),
                    format!("{p} is read-only during the {IMMUTABLE} borrow.")),
                super::Access::ExclusiveLoan if proof.execution.capture_loan.is_some()=>{
                    let target=proof.execution.exclusive.as_ref().unwrap();
                    if matches!(proof.execution.capture_loan,Some((_,LoanKind::Unique))){
                        (format!("The closure has unique access through {}.",target.name),
                         format!("Unique closure access through {}.",target.name))
                    }else{
                        (format!("The closure borrows {} mutably.",target.name),
                         format!("Closure borrows {} mutably.",target.name))
                    }
                }
                super::Access::ExclusiveLoan if borrower.is_some() || proof.execution.exclusive.as_ref().is_some_and(|q|q!=place)=>{
                    let target=proof.execution.exclusive.as_ref().unwrap_or(place);
                    let suffix=if place.id.contains(&target.id) && target.id!=place.id{" as a whole"}else{" directly"};
                    let via=borrower.as_ref().map_or(String::new(),|h|format!(" through {}",h.name));
                    (format!("{} is mutably borrowed{via}. You can’t use {p}{suffix} here.",target.name),
                     if suffix==" directly"{format!("Mutable borrow of {}{via}. No direct access to {p}.",target.name)}
                     else{format!("Mutable borrow of {}{via}. No use of {p}{suffix}.",target.name)})
                }
                super::Access::ExclusiveLoan=>(
                    format!("{p} is mutably borrowed. You can’t use it directly here."),
                    format!("No direct access to {p}.")),
                super::Access::Unavailable if proof.execution.bypass_assignment.is_some()=>(
                    format!("On this path, {p} holds a String. At the join, Rust treats {p} as possibly unassigned. You can’t read it then."),
                    format!("{p} holds a String on this path. At the join, no read of {p}.")),
                super::Access::Unavailable=>(
                    format!("{p} may have no value here. You can’t read it until it has a value."),
                    format!("{p} may have no value. No read here.")),

            }
        }
        PartTaken{temporary:true,part,..}=>partial_temporary(proof,&part.name,true),
        PartTaken{place,part,..}=>{
            let full=format!("Moving {} out means you can’t use {} as a whole.",part.name,place.name);
            let brief=format!("{} moved out. You can’t use {} as a whole.",part.name,place.name);
            if fits_heading(proof,&full,&brief){(full,brief)}else{
                let words=format!("{} moved out. You can’t use all of {}.",part.name,place.name);
                (words.clone(),words)
            }
        }
        FieldsMoved{place,..}=>{
            let full=format!("All fields moved. Neither {} nor any of its fields can be used as a value.",place.name);
            let brief=format!("All fields moved out of {}. No value left to read.",place.name);
            if fits_heading(proof,&full,&brief){(full,brief)}else{
                (format!("All fields moved. You can’t use {} or any field as a value.",place.name),brief)
            }
        }
        Join{place,..} if proof.execution.join_store=>(
            format!("At the join, only some paths bring an initialized {} to this assignment.",place.name),
            format!("At the join, {} may be uninitialized before assignment.",place.name)),
        Join{place,moved:Some(parent),..} if parent.id!=place.id=>(
            format!("At the join, {} may have been moved out. You can’t read {} through it.",parent.name,place.name),
            format!("At the join, a possible move of {} prevents reading {}.",parent.name,place.name)),
        Join{place,moved:Some(_),..}=>(
            format!("At the join, {} may have been moved out. Only some incoming paths leave it initialized, so you can’t read it.",place.name),
            format!("At the join, {} isn’t initialized on every path because of a possible move.",place.name)),
        Join{place,..}=>(
            format!("At the join, only some incoming paths leave {} fully initialized, so you can’t use it as a whole.",place.name),
            if proof.execution.brief_whole_only{format!("At the join, {} isn’t initialized on every path. No whole use.",place.name)}
            else{format!("At the join, {} isn’t fully initialized on every path. No whole use.",place.name)}),
        HeldThrough{loan,holder,second:Some(other),..}=>(
            format!("Rust keeps {} and {} borrowed through the last direct use of {}.",loan.source.name,other.source.name,holder.name),
            format!("{} and {} stay borrowed through {}’s last direct use.",loan.source.name,other.source.name,holder.name)),
        HeldThrough{loan,holder,..}=>(
            format!("Rust keeps {} borrowed through the last direct use of {}.",loan.source.name,holder.name),
            format!("{} stays borrowed through {}’s last direct use.",loan.source.name,holder.name)),
        Signature{callee,input:Some(a),second:Some((_,b)),..}=>{
            let full=format!("In {callee}’s signature, both parameters (from {} and {}) share a lifetime with the return type.",a.name,b.name);
            let brief=format!("{callee} ties both inputs (from {} and {}) to its result by lifetime.",a.name,b.name);
            if fits_heading(proof,&full,&brief){(full,brief)}else{(brief.clone(),brief)}
        }
        Signature{callee,argument,input,receiver,..}=>{
            let slot=if *receiver{"the receiver".to_owned()}
                else if let Some(n)=proof.execution.input.as_ref().and_then(|x|x.name.as_ref()){n.clone()}
                else{format!("parameter {argument}")};
            let name=input.as_ref().map_or(String::new(),|p|format!(" (from {})",p.name));
            (format!("In {callee}’s signature, {slot}{name} shares a lifetime with the return type."),
             format!("{callee} ties {slot}{name} to its result by lifetime."))
        }
    }
}

// The receipt identifies who now holds the reference. A separate
// Ref borrows the target of the actual indexing result.
fn indexed_receipt(proof: &verify::Proven, words: (String, String)) -> (String, String) {
    // Retain the existing receipt and any let timing. A long path
    // condition must not push the original fact over the word limit.
    let lead = prefix(proof).map_or(0, |s| s.split_whitespace().count());
    let binding = if proof.execution.pending_let.is_some() { 3 } else { 0 };
    let fits = |s: &str| lead + binding + s.split_whitespace().count() <= 25;
    if let Some(adjustment) = &proof.execution.adjustment {
        if let Some(owner) = &adjustment.slice_owner {
            let full = format!("{} Rust reborrows the str slice that Deref returns for {}.", words.0, owner.name);
            let brief = format!("{} Reborrow of the str slice from {}.", words.1, owner.name);
            return if fits(&full) && fits(&brief) { (full, brief) } else { words };
        }
    }
    let Some(item) = &proof.execution.operator_place else { return words };
    let mut full = format!("{} Rust reborrows the reference to {item} returned by indexing.", words.0);
    let brief = format!("{} Reborrow of the reference to {item}.", words.1);
    if !fits(&full) {
        full = format!("{} Rust reborrows the reference to {item}.", words.0);
    }
    if fits(&full) && fits(&brief) { (full, brief) } else { words }
}

fn indexed_return(proof: &verify::Proven, kind: &str, item: &str) -> (String, String) {
    let body_start = body_words(proof).1;
    let lead = prefix(proof).map_or(0, |s| s.split_whitespace().count());
    let start = format!("{body_start} returns {kind} to {item}");
    let mut full = format!("{start} by reborrowing the result of indexing.");
    if lead + full.split_whitespace().count() > 25 {
        full = format!("{start} (a reborrow).");
    }
    (full, format!("Return {kind} to {item} (a reborrow)."))
}

fn handoff(d: &Delivery, proof:&verify::Proven) -> (String, String) {
    let body_noun = body_words(proof).0;
    if proof.execution.iterator_part {
        if let (ItemOrigin::Projection { part, .. }, Recipient::Binding { dest, .. }) =
            (&d.origin, &d.destination)
        {
            let mode = if d.mode == Pass::Move { "Move" } else { "Copy" };
            let text = format!("{mode} from {} to {}.", part.name, dest.name);
            return (text.clone(), text);
        }
    }
    let operator_place=proof.execution.operator_place.as_ref();
    if let (Some(item), Some(parcel), ItemOrigin::Borrow { kind, source, .. }) =
        (operator_place, &d.parcel, &d.origin)
    {
        let how = with_article(if *kind == LoanKind::Shared { IMMUTABLE } else { "mutable" });
        if matches!(parcel, Parcel::Static { .. }) {
            return (
                format!("Rust takes {how} reference to {item}. The {body_noun} returns a reborrow of that reference."),
                format!("Take {how} reference to {item}, then return a reborrow."),
            );
        }
        if matches!(parcel, Parcel::ReturnBorrow { .. }) {
            use crate::facts::EndProjection as P;
            if matches!(source.id.projection.as_slice(), [P::Deref, P::Field(_)]) {
                let full = format!("Using the reference from indexing, Rust takes {how} reference to {item} and returns a reborrow.");
                let brief = format!("Take {how} reference to {item} through the indexing result, then return a reborrow.");
                let lead = prefix(proof).map_or(0, |s| s.split_whitespace().count());
                return if lead + full.split_whitespace().count() <= 25 {
                    (full, brief)
                } else {
                    (brief.clone(), brief)
                };
            }
            return indexed_return(proof, &format!("{how} reference"), item);
        }
    }
    if let (Some(Parcel::InterruptedVector{index,..}),ItemOrigin::Binding{place,mode})=(&d.parcel,&d.origin) {
        let action=if *mode==Pass::Move{"moves"}else{"copies"};
        return (
            format!("vec! {action} {} for element {index}. A later element never finishes, so the vector isn’t built.",place.name),
            format!("vec! {action} {} for element {index}. The vector never finishes.",place.name)
        )
    }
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
                component_label(field,&format!("{inner} inside the returned {outer}"))
            }
            _ => dest.name.clone(),
        },
        Recipient::Argument { callee, slot } => {
            let (name, parts) = match (callee.as_str(), *slot, d.components.as_slice()) {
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
                (".await", 0, parts) => (".await".into(), parts),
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
                    call_target(proof,callee,slot+1),
                    d.components.as_slice(),
                ),
            };
            argument_component(proof, callee, name, parts)
        }
    };
    if target=="the Some value for the return value" {
        target="the returned Some".into();
    }
    let source = match &d.origin {
        ItemOrigin::Binding { place, mode } => match mode {
            Pass::Move => format!("the value moved from {}", place.name),
            Pass::Copy => format!("a copy of {}", place.name),
            Pass::ByValue if place.name.starts_with("the contents of ") => place.name.clone(),
            Pass::ByValue => format!("the value from {}", place.name),
        },
        ItemOrigin::Borrow { kind, source, .. } => {
            let k = if *kind == LoanKind::Shared {
                IMMUTABLE
            } else {
                "mutable"
            };
            format!("{a_k} reference to {}", source.name,a_k=with_article(k))
        }
        ItemOrigin::Projection { part, .. } => operator_place.unwrap_or(&part.name).clone(),
        ItemOrigin::Call { callee, .. } => format!("the result of {callee}"),
        ItemOrigin::Constant => "a constant".to_owned(),
    };
    if target==".await" && d.components.is_empty() && d.mode==Pass::Move {
        return (format!("The .await expression takes ownership of {source}."),
            format!("Move {source} into .await."))
    }
    if let Some(Parcel::Formatting { proof }) = &d.parcel {
        return (
            format!("{}! uses {source} for formatting.", proof.mac),
            format!("Format through {source} in {}!.", proof.mac),
        );
    }
    if let Some(Parcel::Assertion { failure, .. }) = &d.parcel {
        if let ItemOrigin::Borrow {source,kind:LoanKind::Shared,..}=&d.origin {
            let verb=if *failure{"for the failure report"}else{"for comparison"};
            let place=&source.name;
            return (format!("{target} borrows {place} {IMMUTABLY} {verb}."),
                format!("{target} borrows {place} {IMMUTABLY} {verb}."));
        }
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
                "{callee} needs to borrow {} mutably.",
                source.name
            ),
            format!("Mutable borrow of {} for {callee}.", source.name),
        );
    }
    if matches!(d.parcel, Some(Parcel::Invocation { deref: Some(_), .. })) {
        if !d.definitions.is_empty() {
            return (
                format!("This passes {source} to Deref for {target}."),
                format!("{source} goes to Deref for {target}."),
            );
        }
        return (
            format!("This prepares {source} for Deref in {target}."),
            format!("Deref uses {source} to prepare {target}."),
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
                "Rust reborrows {} mutably for {target}.",
                source.name
            ),
            format!(
                "Mutable reborrow of {} for {target}.",
                source.name
            ),
        );
    }
    if d.reborrow.is_some() && matches!(d.parcel, Some(Parcel::Success {..})) {
        if d.source_side {
            return (format!("Rust moves the success value of ? and reborrows through it mutably for {target}."),
                format!("Move the success value of ? and reborrow it mutably for {target}."));
        }
        return (format!("Rust passes a mutable reborrow through the success value of ? to {target}."),
            format!("A mutable reborrow through the success value goes to {target}."));
    }
    if let ItemOrigin::Binding{place,mode:Pass::Move}=&d.origin {
        let name=&place.name;
        if name.split_whitespace().count()+target.split_whitespace().count()<=12{
            if d.reborrow.is_some(){
                return (format!("The value moved from {name} supplies a reborrow for {target}."),
                    format!("Reborrow the value moved from {name} for {target}."))
            }
            if matches!(d.parcel,Some(Parcel::Pending{..})){
                if proof.execution.joined_payload {
                    let text=format!("{name} moves into {target}.");
                    return (text.clone(),text)
                }
                return (format!("Rust moves {name}. If the assignment completes, its value goes to {target}."),
                    format!("Move {name} for a possible assignment to {target}."))
            }
            if d.binding_read.is_some() && !d.source_side && d.parcel.is_none(){
                return (format!("The value for {target} comes from moving {name}."),
                    format!("Move {name} for {target}."))
            }
        }
    }
    if d.reborrow.is_some() {
        if let ItemOrigin::Borrow{kind,source:base,..}=&d.origin {
            let how=if *kind==LoanKind::Shared{IMMUTABLY}else{"mutably"};
            return (format!("Rust borrows {} {how} for a reborrow into {target}.",base.name),
                format!("Borrow {} {how} for a reborrow into {target}.",base.name));
        }
        return (
            format!("This prepares {source} to reborrow for {target}."),
            format!("Reborrow through {source} for {target}."),
        );
    }
    if d.binding_read.is_some() {
        if d.source_side {
            return (
                format!("This supplies {source} for {target} before the let finishes."),
                format!("{source} prepared for {target}."),
            );
        }
        if matches!(d.parcel, Some(Parcel::Carried { .. })) {
            return (
                format!("The move carries {source} into {target} before binding."),
                format!("{source} moves into {target} before binding."),
            );
        }
        if target.split_whitespace().count() + source.split_whitespace().count() >= 11 {
            return (
                format!("This prepares {source} for {target}."),
                format!("{source} prepared for {target}."),
            );
        }
        if matches!(d.origin, ItemOrigin::Borrow { .. }) && !d.components.is_empty() {
            return (
                format!("This prepares {source} for {target}."),
                format!("{source} prepared for {target}."),
            );
        }
        return (
            format!("This prepares {source} for {target} before binding."),
            format!("{target} gets {source} at binding."),
        );
    }
    match &d.parcel {
        Some(Parcel::Pending { .. }) => {
            return (
                format!("This prepares {source} for {target} if the assignment is reached."),
                format!("{source} prepared for a possible assignment to {target}."),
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
                format!("The {body_noun} returns the {operation}{part} using {source}."),
            );
        }
        Some(Parcel::YieldCopy) => {
            return (
                format!("This copies the yielded {IMMUTABLE} reference into {target}."),
                format!("{target} gets a copy of the yielded reference."),
            )
        }
        Some(Parcel::YieldLoan { kind, .. }) => {
            let k = if *kind == LoanKind::Mutable {
                "mutable"
            } else {
                IMMUTABLE
            };
            return (
                format!("{target} gets {a_k} reference to {source}.",a_k=with_article(k)),
                format!("{target} borrows {source} ({k})."),
            );
        }
        Some(Parcel::Lifetime { target: ty }) => {
            return (
                format!("For {target}, {source} is already {ty}. Rust checks its lifetime."),
                format!("For {target}, {source} is already {ty}."),
            )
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
                format!("{target} uses the value of {item}."),
            )
        }
        Some(Parcel::Static {
            item, slice: false, ..
        }) if matches!(&d.destination,Recipient::Binding{root,..} if root.local==rustc_middle::mir::RETURN_PLACE)
            && d.components.is_empty()
            && matches!(&d.origin,ItemOrigin::Borrow{source,kind:LoanKind::Shared,..} if &source.name==item) =>
        {
            return (
                format!("This returns an {IMMUTABLE} reference to the static {item}."),
                format!("The {body_noun} returns an {IMMUTABLE} reference to {item}."),
            )
        }
        Some(Parcel::Static { slice: true, .. }) => {
            return (
                format!("This returns a slice made from {source}."),
                format!("The {body_noun} returns a slice made from {source}."),
            )
        }
        Some(Parcel::Static { .. }) if !matches!(&d.destination,Recipient::Binding{root,..} if root.local==rustc_middle::mir::RETURN_PLACE) => {
            return if d.source_side {
                (
                    format!("This prepares {source} for {target}."),
                    format!("{source} prepared for {target}."),
                )
            } else {
                (
                    format!("This sets {target} to {source}."),
                    format!("{target} gets {source}."),
                )
            }
        }
        Some(Parcel::Static { .. }) if d.source_side => {
            return (
                format!("This makes {source} for the caller."),
                format!("{source} prepared for return."),
            )
        }
        Some(Parcel::Static { .. }) if d.components.is_empty() => {
            return (
                format!("This returns {source}."),
                format!("The {body_noun} returns {source}."),
            )
        }
        Some(Parcel::Success { arrival, .. }) => {
            let action = if d.mode == Pass::Move { "move" } else { "copy" };
            if arrival.is_some() {
                return (
                    format!("This passes the prepared success value to {target}."),
                    format!("The success value goes to {target}."),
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
                format!("{source} supplies element {index} of the new vector."),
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
                    format!("The original value returns to {target} with {owner}."),
                );
            }
            if by.is_some()
                && source.split_whitespace().count() + owner.split_whitespace().count() > 12
            {
                return (
                    format!("The move carries {source} into {target}."),
                    format!("{source} carried into {target} by move."),
                );
            }
            return (
                format!("Moving {owner} carries {source} into {target}."),
                format!("{source} goes to {target} with {owner}."),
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
                format!("{target} refers to {source} in a temporary."),
            );
        }
        _ => (),
    }
    if d.extracted && (d.source_side || d.receipt) {
        if matches!(d.origin, ItemOrigin::Projection { .. }) && d.mode == Pass::Move
            && matches!(d.destination, Recipient::Binding{..}) {
            return (
                format!("This moves {source} into a temporary. If Rust binds {target}, it gets that value."),
                format!("Move from {source} into a temporary. If bound, {target} gets that value."),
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
            if let Some((_, n)) = proof.execution.pattern_choice
                .filter(|&(at, _)| at != d.read && proof.delivery() == Some(at)) {
                let text = format!(
                    "With the {} pattern, {target} gets the value moved from {} into the temporary.",
                    ordinal(n), place.name
                );
                return (text.clone(), text);
            }
            return (
                format!(
                    "This moves {} into a temporary. The assignment to {target} uses that value.",
                    place.name
                ),
                format!("{} moves into a temporary for {target}.", place.name),
            );
        }
        return (format!("This prepares {source} in a temporary. The assignment to {target} uses that value."),
            format!("{source} prepared in a temporary for {target}."));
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
                format!("{} moves into a temporary for the invocation.", place.name),
            );
        }
        return (
            format!("This prepares {source} for the invocation."),
            format!("{source} prepared for the invocation."),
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
            format!("{target} moved out for reuse in the assignment."),
        );
    }
    if d.source_side || d.receipt {
        let explain = format!("This provides {source} for {target}.");
        let mut brief = format!("{source} supplies {target}.");
        // Only these templates introduce an indefinite article.
        if matches!(d.origin, ItemOrigin::Binding { mode: Pass::Copy, .. }
            | ItemOrigin::Borrow { .. } | ItemOrigin::Constant)
        {
            brief[..1].make_ascii_uppercase();
        }
        return (explain, brief);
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
                format!("The original value moves back into {target}."),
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


// A phrase spans adjacent facts, with a separate checked byte range
// for each step. It cannot absorb another call or another region.
#[derive(PartialEq,Eq,Debug,Serialize)]
pub(super) enum Phrase{
    Scope(Box<verify::book_scope::Detail>),
    GuardLoan{binding:String},
    GuardExits,
    EitherScope,
    SharedPattern {
        subject: String,
        variant: String,
        #[serde(serialize_with="location")]
        test: Location,
        #[serde(serialize_with="location")]
        bind: Location,
        #[serde(serialize_with="location")]
        split: Location,
    },
    FirstMatch {
        written:String,
        #[serde(serialize_with="location")]
        call:Location,
        #[serde(serialize_with="location")]
        test:Location,
        #[serde(serialize_with="location")]
        bind:Location,
    },
    FirstMatchEnd,
    AfterInvocation(Box<verify::scope_exit::Invocation>),
    InInvocation(Box<verify::scope_exit::Invocation>),
    MacroExit { part: verify::scope_exit::MacroPart, proof: Box<verify::scope_exit::Expansion> },
    Condition(Box<verify::scope_exit::Reading>),
    RepeatedInput(Box<verify::scope_exit::InputWords>),
    ScopeAfterQuestion {
        #[serde(serialize_with="location")]
        failure: Location,
        #[serde(serialize_with="location")]
        write: Location,
    },
    EitherOutcome,
    OptionMember,
    SomeConstant,
    VectorReborrow,
    VectorElement,
    VectorPosition,
    VectorHolds,
    MethodResult,
    PatternReference,
    PatternUse { mac: String },
    PatternEnds,
    TrueMove,
    FalseMove,
    Unavailable,
    EitherMove,
    FieldOwner,
    FieldReceipt,
    FieldOrigin,
    PackedValue,
    PackedArgument{nested:bool},
    StaticSource,
    StaticReceipt,
    SliceFor{callee:String},
    NonCopyReason,
    NonCopyMove,
    TryExit,
    TryRead,
    BothSome,
    NoWhole,
    CommonScope,
    CommonEmpty,
    ArgumentPayload {
        #[serde(serialize_with="location")]
        end: Location,
        #[serde(serialize_with="locations")]
        earlier: Vec<Location>,
    },
    EmptyArgument,
    EmptyParameter,
    OptionOwner,
    OptionValue,
    Coerced{callee:String},
    AsParameter,
    SourceLoan,
    Adapted{param:String},
    FinalCall,
    LastDirect,
    BothPaths,
    ReturnCopy,
    Input(MutableInput),
    Pointer,
    Address,
    Subject{call:String},
    Action{ending:bool,direct:bool},
    UnnamedCall,
    DuringCall,
    Build,
    DuringBuild,
    Finish,
    Slice,
    Coercion,
}
fn repeated_input(part: &verify::scope_exit::InputWords, body_noun: &str) -> (String, String) {
    let count = part.steps.len();
    let op = &part.steps[0].operation.written;
    let name = op.strip_suffix('?').unwrap();
    let stride = if part.together { 2 } else { 1 };
    if part.index < count * stride {
        let (lead, short, ordinal) = match part.index / stride {
            0 => ("When Rust matches Some,", "On Some,", "first"),
            1 => ("If it succeeds with true,", "If it gives true,", "second"),
            2 => {
                return if part.together && part.index % 2 == 0 {
                    (
                        format!("If the second {op} succeeds with true,"),
                        format!("If the second {op} gives true,"),
                    )
                } else {
                    let (a, b) = if part.together {
                        (String::new(), String::new())
                    } else {
                        (
                            format!("If the second {op} succeeds with true, "),
                            format!("If the second {op} gives true, "),
                        )
                    };
                    (
                        format!("{a}the third {op} receives a copy of {name}."),
                        format!("{b}pass a copy of {name} to the third {op}."),
                    )
                }
            }
            _ => unreachable!(),
        };
        if part.together && part.index % 2 == 0 {
            return (lead.into(), short.into());
        }
        let explain = format!("the {ordinal} {op} receives a copy of {name}.");
        let brief = format!("pass a copy of {name} to the {ordinal} {op}.");
        return if part.together {
            (explain, brief)
        } else {
            (format!("{lead} {explain}"), format!("{short} {brief}"))
        };
    }
    match (count, part.index - count * stride) {
        (2, 0) => (format!("If either {op} fails,"), "If either fails,".into()),
        (2, 1) => (format!("the {body_noun} returns None."), "return None.".into()),
        (3, 0) => (format!("If any {op} fails,"), "If any fails,".into()),
        (3, 1) => (format!("the {body_noun}"), "return".into()),
        (3, 2) => ("returns None.".into(), "None.".into()),
        _ => unreachable!(),
    }
}

impl Phrase{
    fn words(&self,p:&verify::Proven,under_arm:bool)->(String,String){
        let body_noun = body_words(p).0;
        let lead=if under_arm{None}else{prefix(p)};
        let head=lead.as_deref().unwrap_or("");
        let cap=if lead.is_some(){"mutable"}else{"Mutable"};
        let required=|loan:&Loan|loan.needs_mut.as_ref().map(|n|format!(" (requires mut on {n})")).unwrap_or_default();
        match (self,p.fact()){
            (Self::Scope(detail),fact)=>book_scope::words(detail,fact,body_noun),
            (Self::GuardLoan{binding},Fact::End{loan,..})=>{
                let s=format!("The guard’s {IMMUTABLE} borrow of {} for {binding}",loan.source.name);
                (s.clone(),s)
            }
            (Self::GuardExits,Fact::End{..})=>("ends here on both paths.".into(),"ends on both paths.".into()),
            (Self::MacroExit{part:verify::scope_exit::MacroPart::PriorStore,..},Fact::Store{..})
            |(Self::MacroExit{part:verify::scope_exit::MacroPart::LaterExit,..},Fact::Drop{..})
            |(Self::MacroExit{..},Fact::Result{..})=>standalone(p,under_arm),
            (Self::MacroExit{part,proof},Fact::Copy{..}|Fact::Handoff{..})=>{
                use verify::scope_exit::MacroPart::*;
                let written=&proof.written;
                let name=proof.operand();
                match part{
                    FirstCopy=>("When Rust matches Some,".into(),"On Some,".into()),
                    NextCopy=>("If it succeeds with true,".into(),"If it gives true,".into()),
                    FirstInput|NextInput=>{
                        let position=if matches!(part,FirstInput){"first"}else{"second"};
                        (format!("the {position} ? inside {written} receives a copy of {name}."),
                         format!("pass a copy of {name} to the {position} ? inside {written}."))
                    }
                    GuardedInput=>(
                        format!("If {written} reaches the ? operator, that operator receives a copy of {name}."),
                        format!("If {written} reaches the ? operator, pass a copy of {name} to it.")),
                    _=>unreachable!(),
                }
            }
            (Self::MacroExit{part:verify::scope_exit::MacroPart::Parameter,..},Fact::StorageEnd{place,..})=>(
                format!("Parameter {} goes out of scope",place.name),format!("{} goes out of scope",place.name)),
            (Self::MacroExit{part:verify::scope_exit::MacroPart::When,..},Fact::NoPayload{..})=>(
                format!("when the {body_noun} returns."),"on return.".into()),
            (Self::MacroExit{part:verify::scope_exit::MacroPart::Empty,..},Fact::NoPayload{..})=>(
                "Any String it held was moved out, so nothing is dropped.".into(),"No String left to drop.".into()),
            (Self::MacroExit{part,proof},Fact::Drop{place,..})=>{
                use verify::scope_exit::MacroPart::*;
                let name=&place.name;
                let text=match part {
                    Both=>{
                        let row=proof.prior.map(|_|format!(" on L{}",proof.line)).unwrap_or_default();
                        format!("When {}{row} finishes without returning early, {name} goes out of scope on both paths.",proof.written)
                    }
                    Complete=>format!("If {name} is bound and the condition finishes without returning early, {name} goes out of scope."),
                    Early=>format!("When {} returns early, {name} goes out of scope.",proof.written),
                    Resource|EarlyDrop=>return resource_drop(p),
                    _=>unreachable!(),
                };
                (text.clone(),text)
            }
            (Self::AfterInvocation(info),Fact::Drop{place,..})=>{
                let text=format!("When {} finishes without returning early, {} goes out of scope",info.written,place.name);
                (text.clone(),text)
            }
            (Self::InInvocation(_),Fact::Drop{..}|Fact::Result{..})=>standalone(p,under_arm),
            (Self::InInvocation(_),Fact::NoPayload{place,..})=>{
                let name=&place.name;
                (format!("{head}any String in {name} was moved out. There's nothing left in {name} to drop."),
                    format!("{head}{name} has no String left to drop."))
            }
            (Self::InInvocation(info),Fact::Handoff{delivery})=>{
                let ItemOrigin::Binding{place,..}=&delivery.origin else{unreachable!()};
                let (article,verb)=if head.is_empty(){("The","Pass")}else{("the","pass")};
                (format!("{head}{article} ? operator inside {} receives a copy of {}.",info.written,place.name),
                    format!("{head}{verb} a copy of {} to ? inside {}.",place.name,info.written))
            }
            (Self::RepeatedInput(part),Fact::Copy{..}|Fact::Handoff{..}|Fact::Result{..})=>repeated_input(part,body_noun),
            (Self::Condition(reading),Fact::Drop{place,..}|Fact::StorageEnd{place,..})=>{
                use verify::scope_exit::Outcome::*;
                let name=&place.name;
                match reading.outcome {
                    Success=>{
                        let s=format!("When {} succeeds, {name} goes out of scope",reading.operand());
                        (s.clone(),s)
                    }
                    Finished=>{
                        let s=format!("If {name} is bound and the condition finishes without returning early, {name} goes out of scope.");
                        (s.clone(),s)
                    }
                    CopyCondition=>{
                        let s=format!("If {name} is bound and the condition finishes without returning early,");
                        (s.clone(),s)
                    }
                    CopyEnd=>{
                        let s=format!("{name} goes out of scope.");
                        (s.clone(),s)
                    }
                    Resource=>resource_drop(p),
                    Second=>{
                        let s=format!("When the second {} succeeds, {name} goes out of scope",reading.operand());
                        (s.clone(),s)
                    }
                    LaterLine=>{
                        let s=format!("When {} on L{} succeeds, {name} goes out of scope",reading.operand(),reading.condition.qualified_line.unwrap());
                        (s.clone(),s)
                    }
                    AfterBody=>{
                        let s=format!("If {name} is bound and the {body_noun} reaches the end without returning early, {name} goes out of scope.");
                        (s.clone(),s)
                    }
                    Spent if matches!(p.fact(),Fact::StorageEnd{..})=>{
                        let s=format!("{head}{name} goes out of scope.");
                        (s.clone(),s)
                    }
                    Negative|Failed|ThirdFailure|LineFailure|FirstFailure|SecondFailure|Rejected|Spent=>{
                        let (long, short) = resource_drop(p);
                        (format!("{head}{name} goes out of scope. {long}"),
                         format!("{head}{name} goes out of scope. {short}"))
                    }
                    Positive=>match p.fact(){
                        Fact::Drop{decision:DropDecision::ConditionalFields{..},..}=>{
                            let test=reading.guard().unwrap();
                            (format!("{head}Rust checks which fields {name} still holds. If {test} is true, {name}.1 was moved out, so Rust drops only {name}.0."),
                             format!("{head}Rust checks which fields {name} still holds. If {test} is true, {name}.1 moved out and {name}.0 is dropped."))
                        }
                        Fact::Drop{decision:DropDecision::Partial{parts},..}=>{
                            let (gone,left)=(&parts.skipped.name,&parts.retained.name);
                            (format!("{head}{gone} was moved out, so Rust drops only {left}."),
                             format!("{head}{gone} moved out; {left} dropped."))
                        }
                        Fact::Drop{flag:true,..}=>match &reading.guarded_move {
                            Some(m) => {
                                let test = &m.tested.name;
                                let keep = !m.value;
                                (format!("{head}Rust drops {name} here only if {test} is {keep}."),
                                 format!("{head}{name} is dropped here only if {test} is {keep}."))
                            }
                            None => (
                                format!("{head}Rust checks a drop flag and drops {name} only if it still holds a value."),
                                format!("{head}{name} dropped if initialized.")),
                        },
                        _=>unreachable!(),
                    },
                    // The two halves share the complete proof of the
                    // guarded destruction and its storage end.
                    End if reading.guard().is_some()=>(
                        format!("{head}{name}.0 was moved out, so Rust drops only {name}.1. Then {name} goes out of scope."),
                        format!("{head}{name}.0 moved out and {name}.1 is dropped. Then {name} leaves scope.")),
                    End=>(format!("{head}{name} goes out of scope."),format!("{head}{name} leaves scope.")),
                }
            }
            (Self::SharedPattern{subject,variant,..},Fact::StorageEnd{..})=>{
                let head=format!("When {subject} matches {variant},");
                (head.clone(),head)
            }
            (Self::FirstMatch{written,..},Fact::StorageEnd{..})=>{
                let head=format!("When {written} returns Some,");
                (head.clone(),head)
            }
            (Self::FirstMatchEnd,Fact::StorageEnd{place,..})=>(
                format!("{} goes out of scope.",place.name),format!("{} leaves scope.",place.name)),
            (Self::ScopeAfterQuestion{..},Fact::Drop{place,..}|Fact::StorageEnd{place,..})=>{
                let s=format!("When ? succeeds, {} goes out of scope",place.name);
                (s.clone(),s)
            }
            (Self::EitherScope,Fact::Drop{place,..}|Fact::StorageEnd{place,..})=>{
                let s=format!("{} goes out of scope",place.name);
                (s.clone(),s)
            }
            (Self::EitherOutcome,Fact::Drop{scope_resource:Some(true),..})=>{
                let (a,b)=drop_contents(p);
                (format!("on both paths. {a}"),format!("on both paths. {b}"))
            }
            (Self::EitherOutcome,Fact::StorageEnd{..})=>("on both paths.".into(),"on both paths.".into()),
            (Self::VectorPosition, Fact::Handoff { delivery }) => {
                let Some(Parcel::Vector { index, .. }) = delivery.parcel else { unreachable!() };
                let part = |name| {
                    let mut text = argument_component(p, "vec!", name, &delivery.components);
                    if lead.is_none() {
                        text[..1].make_ascii_uppercase();
                    }
                    format!("{head}{text}")
                };
                (part(format!("element {index} of the new vector")), part(format!("vector element {index}")))
            }
            (Self::OptionMember, Fact::Store { dest, .. }) => {
                let s = format!("{} now holds a value of type Option.", dest.name);
                (s.clone(), s)
            }
            (Self::SomeConstant, Fact::Handoff { .. }) =>
                ("Its Some payload is the constant written here.".into(),
                 "Its Some payload is a constant.".into()),
            (Self::VectorHolds, Fact::Handoff { .. }) =>
                ("holds this reference.".into(), "holds this reference.".into()),
            (Self::VectorReborrow, Fact::Handoff { delivery }) => {
                let ItemOrigin::Borrow { kind, source, .. } = &delivery.origin else { unreachable!() };
                let (how, permission) = match kind {
                    LoanKind::Shared => (IMMUTABLY, IMMUTABLE),
                    LoanKind::Mutable => ("mutably", "mutable"),
                    LoanKind::Unique => unreachable!(),
                };
                let mut short = format!("{permission} reborrow of {}", source.name);
                if lead.is_none() {
                    short[..1].make_ascii_uppercase();
                }
                (format!("{head}Rust reborrows {} {how}", source.name), format!("{head}{short}"))
            }
            (Self::VectorElement, Fact::Handoff { delivery }) => {
                let Some(Parcel::Vector { index, .. }) = delivery.parcel else { unreachable!() };
                let part = |name| argument_component(p, "vec!", name, &delivery.components);
                let full = part(format!("element {index} of the new vector"));
                let brief = part(format!("vector element {index}"));
                (format!("for {full}."), format!("for {brief}."))
            }
            (Self::MethodResult,Fact::Relay{callee,receiver,..})=>{
                let s=format!("{head}{callee}’s result goes to {receiver}.");
                (s.clone(),s)
            }
            (Self::PatternReference,Fact::Store{dest,..})=>{
                let interval=p.execution.interval.as_ref().expect("pattern reborrow");
                let s=format!("{head}{} holds an {IMMUTABLE} reference to {}.",dest.name,interval.loan.source.name);
                (s.clone(),s)
            }
            (Self::PatternUse{mac},Fact::LastUse{holder,..})=>{
                let name=&holder.name;
                let start=format!("{head}{mac}! borrows {name} {IMMUTABLY}");
                (format!("{start} for formatting. This is the last direct use of {name}."),
                 format!("{start}. Last direct use of {name}."))
            }
            (Self::PatternEnds,Fact::End{returning:Some(CallEnd::InMacro(mac)),..})=>{
                let s=format!("{head}Both borrows end when {mac}! returns.");
                (s.clone(),s)
            }
            (Self::TrueMove | Self::FalseMove, Fact::Handoff { delivery }) => {
                let ItemOrigin::Binding { place, .. } = &delivery.origin else { unreachable!() };
                let [Component::Variant { variant_name, .. }] = delivery.components.as_slice() else { unreachable!() };
                let Some(Cue::Boolean { tested, .. }) = p.cue() else { unreachable!() };
                let x = &place.name;
                let dest = &p.execution.result_owner.as_ref().unwrap().name;
                let text = if *self == Self::TrueMove {
                    format!("{x} moves into {dest} as {variant_name}({x}) when {} is true,", tested.name)
                } else {
                    format!("and as {variant_name}({x}) otherwise.")
                };
                (text.clone(), text)
            }
            (Self::Unavailable, Fact::Consumed { source, .. }) => {
                let text = format!("You can’t use {}", source.name);
                (text.clone(), text)
            }
            (Self::EitherMove, Fact::Consumed { .. }) =>
                ("after either move.".into(), "after either move.".into()),
            (Self::BothSome, Fact::PartTaken { place, .. }) => {
                let text = format!("{head}both fields of {}’s Some part move out,", place.name);
                (text.clone(), text)
            }
            (Self::NoWhole, Fact::PartTaken { place, .. }) => {
                let text = format!("so you can’t use {} as a whole.", place.name);
                (text.clone(), text)
            }
            (Self::FieldOwner,Fact::Store{dest,..})=>(
                format!("{} now owns a String,",dest.name), format!("{} owns a String,",dest.name)),
            (Self::FieldReceipt,Fact::Handoff{delivery:d})=>{
                let ItemOrigin::Projection{part,..}=&d.origin else{unreachable!()};
                let field=part.name.split_once(" of the result of ").unwrap().0.to_owned();
                (field.clone(),field)
            },
            (Self::FieldOrigin,Fact::Handoff{delivery:d})=>{
                let ItemOrigin::Projection{part,..}=&d.origin else{unreachable!()};
                let value=format!("of {}’s result.",part.name.split_once(" of the result of ").unwrap().1);
                (value.clone(),value)
            },
            (Self::StaticSource,Fact::StaticCopy{dest,..})=>{
                (format!("{} now holds a copy",dest.name),format!("{} gets a copy",dest.name))
            }
            (Self::StaticReceipt,Fact::Store{dest,origin:Some(StoreOrigin::StaticRead{item,..}),..})=>{
                let value=match dest.ty{
                    Category::Value=>"value",Category::SharedRef=>"immutable reference",Category::MutRef=>"mutable reference"
                };
                (format!("of the {value} in the static {item}."),format!("of static {item}."))

            }
            (Self::PackedValue,Fact::Relay{mode:RelayMode::Packed{parts,..},callee,receiver,..})=>{
                let Component::Variant{variant_name,index,..}=&parts[0] else{unreachable!()};
                if p.execution.boxed_fields.is_some() {
                    let pos = ordinal(index+1);
                    let text = format!("The {callee} result moves into the {pos} field of {variant_name}(…),");
                    return (text.clone(), text);
                }
                let x=match (p.execution.packed_type,callee.as_str(),receiver.as_str()){
                    (Some("Box"),"Box::new","Box::new")=>"The inner Box".to_owned(),
                    (Some("String"),"String::from",_)=>"The new String".to_owned(),
                    _=>format!("The result of {callee}"),
                };
                let text=format!("{x} moves into {variant_name}(…),");
                (text.clone(),text)
            }
            (Self::PackedArgument{nested},Fact::Constructed{passed,..})=>{
                let to=&passed.callee;
                let text=if *nested {format!("which moves into the outer {to}.")}
                    else {format!("which is passed to {to}.")};
                (text.clone(),text)
            }
            (Self::SliceFor{callee},Fact::Reserve{loan,..})=>{
                let text=format!("{head}{callee} borrows {} mutably,",loan.source.name);
                (text.clone(),text)
            }
            (Self::NonCopyReason,Fact::CopyBehavior{ty,..})=>{
                let label=if matches!(ty.as_str(),"tuple"|"array"){format!("This {ty}")}
                    else if ty=="String"{ty.clone()}else{format!("This {ty} value")};
                (format!("{label} isn’t Copy,"),format!("{label} isn’t Copy,"))
            }
            (Self::NonCopyMove,Fact::Consumed{source,recipient:Some(to),mutable,..})=>{
                let x=&source.name;
                let dest=&to.name;
                let until=if *mutable{" until you assign it a new value"}else{" after this"};
                let short=if *mutable{" until reassigned"}else{""};
                (format!("so {x}’s value moves to {dest}. You can’t use {x}{until}."),
                 format!("so {x} moves to {dest}. Unusable{short}."))
            }
            (Self::TryExit,Fact::CallerBoundary{boundary:Boundary::ThroughTry(t),..})=>{
                match &t.carrier{
                    Some((x,n))=>(
                        format!("This reborrow ends here if ? fails. If ? succeeds, it continues through {} until L{n}.",x.name),
                        format!("Reborrow ends on ? failure or continues through {} until L{n}.",x.name)),
                    None=>("The reborrow ends here if ? fails and continues on success.".into(),
                        "Reborrow ends on ? failure and continues on success.".into())
                }
            }
            (Self::TryRead,Fact::DirectLimit{holder,..})=>(
                format!("This is {}’s last direct use.",holder.name),format!("Last direct use of {}.",holder.name)),
            (Self::CommonScope,Fact::NoPayload{place,..})=>(
                format!("{} goes out of scope.",place.name),format!("{} leaves scope.",place.name)),
            (Self::CommonEmpty,Fact::NoPayload{..})=>(
                "Nothing is left to drop.".into(),"Nothing dropped.".into()),
            (Self::EmptyParameter,Fact::NoPayload{..})=>(
                "Nothing is left to drop.".into(),"Nothing dropped.".into()),
            (Self::ArgumentPayload { earlier, .. }, Fact::NoPayload { place, .. }) => {
                if earlier.is_empty() {
                    ("Any String it held was moved out, so nothing is dropped.".into(),
                        "No String left to drop.".into())
                } else {
                    (format!("If the {body_noun} reaches the end without returning early, any String in {} has moved out, so nothing is left to drop.", place.name),
                        "Without an early return, no String is left to drop.".into())
                }
            }
            (Self::EmptyArgument,Fact::NoPayload{place,..})=>{
                let part=if lead.is_some(){"any"}else{"Any"};
                let name=&place.name;
                (format!("{head}{part} String in {name} was moved out. There’s nothing left in {name} to drop."),
                    format!("{head}{name} has no String left to drop."))
            }
            (Self::OptionOwner,Fact::Store{dest,..})=>if p.execution.pending_let.is_some(){
                (format!("{} owns",dest.name),format!("{} gets",dest.name))
            }else{
                (format!("{} now owns",dest.name),format!("{} owns",dest.name))
            },
            (Self::OptionValue,Fact::Store{..})=>if let Some(end)=p.execution.pending_let{
                (format!("Some(String) once the let ends on L{end}."),format!("Some(String) on L{end}."))
            }else{("Some(String).".into(),"Some(String).".into())},
            (Self::Coerced{callee},Fact::Borrow{loan,..})=>{
                let x=&loan.source.name;
                (format!("{callee} borrows {x} immutably"),format!("Immutable borrow of {x}"))
            }
            (Self::AsParameter,Fact::Relay{receiver,..})=>{
                let name=p.execution.input.as_ref().and_then(|i|i.name.as_ref()).unwrap();
                (format!("as {name}."),format!("for {name} in {receiver}."))
            }
            (Self::SourceLoan,Fact::Borrow{loan,..})=>{
                let x=&loan.source.name;
                (format!("The call borrows {x} immutably"),format!("The call borrows {x} immutably"))
            }
            (Self::Adapted{param},Fact::Relay{..})=>(
                "to supply a reference".into(),format!("for {param}")),
            (Self::FinalCall,Fact::Relay{receiver,..})=>{
                let name=p.execution.input.as_ref().and_then(|i|i.name.as_ref()).unwrap();
                (format!("for {name} in {receiver}."),format!("in {receiver}."))
            }
            (Self::LastDirect,Fact::CallerBoundary{holder,..})=>(
                format!("The {body_noun} won’t use {} directly",holder.name),
                format!("Last direct use of {}",holder.name)),
            (Self::BothPaths,Fact::DirectLimit{..})=>(
                "after either branch.".into(),"on both paths.".into()),
            (Self::ReturnCopy,Fact::DirectLimit{holder,..})=>{
                let x=&holder.name;
                (format!("{head}{x} is copied to the return value."),
                    format!("{head}{} {x} to the return value.",if head.is_empty(){"Copy"}else{"copy"}))
            }
            (Self::Pointer,Fact::Borrow{loan,..})=>{
                let x=&loan.source.name;
                let (a,b)=(format!("Rust borrows {x} {IMMUTABLY}"),format!("{x} borrowed {IMMUTABLY}"));
                let (a,b)=if let Some(verify::PointerInput::Conversion {conversion})=&p.execution.pointer_input {
                    pointer_input::describe(conversion,a,b)
                }else{(a,b)};
                (format!("{head}{a}"),format!("{head}{b}"))
            }
            (Self::Address,Fact::End{..})=>{
                let arg=p.execution.pointer_input.as_ref().and_then(verify::PointerInput::fresh).unwrap();
                let which=if arg.argument==1{"first"}else{"second"};
                let call=arg.spelling.as_ref().unwrap_or(&arg.callee);
                (format!("until it forms the {which} raw pointer for {call}."),
                 format!("until the {which} raw pointer for {call} is ready."))
            }
            (Self::Input(arg),Fact::Borrow{loan,..})=>{
                let x=&loan.source.name;
                let why=required(loan);
                (format!("{head}{} borrows {x} mutably{why}",arg.callee),
                    format!("{head}{cap} borrow of {x} for {}{why}",arg.callee))
            }
            (Self::Subject{call},Fact::Reserve{loan,..})=>{
                let x=&loan.source.name;
                (format!("{head}{call} borrows {x}"),format!("{head}{cap} borrow of {x}"))
            }
            (Self::UnnamedCall,Fact::Reserve{loan,..})=>{
                let x=&loan.source.name;
                let this=if lead.is_some(){"this"}else{"This"};
                (format!("{head}{this} call borrows {x}"),format!("{head}{cap} borrow of {x}"))
            }
            (Self::DuringCall,Fact::Activate{loan,method:None,site:ActivationSite::Call})=>{
                let why=required(loan);
                (format!("mutably{why}."),format!("for the call{why}."))
            }
            (Self::Build,Fact::Reserve{loan,..})=>{
                let x=&loan.source.name;
                (format!("{head}Rust borrows {x} mutably"),format!("{head}{cap} borrow of {x}"))
            }
            (Self::DuringBuild,Fact::Activate{loan,site:ActivationSite::Aggregate,..})=>{
                let why=required(loan);
                (format!("as the reference enters the new value{why}."),format!("during construction{why}."))
            }
            (Self::Action{ending,direct},Fact::Activate{loan,method:Some(m),..})=>{
                let why=required(loan);
                let mut end=if *ending{""}else{"."};
                let mut short=end;
                if *direct{
                    end=". You can’t use it directly during the borrow.";
                    short=". No direct access during the borrow.";
                }
                let call=m.constant.map_or_else(||m.method.clone(),|n|format!("{}({n})",m.method));
                (format!("mutably{why}{end}"),format!("for {call}{why}{short}"))
            }
            (Self::Finish,Fact::End{..}) if p.execution.iterator_outcome=>(
                "until the call returns. next returns Some(item) or None.".into(),
                "until return. next returns Some or None.".into()),
            (Self::Finish,Fact::End{..})=>("until the call returns.".into(),"until return.".into()),
            (Self::Slice,Fact::Reserve{loan,..})=>{
                let x=&loan.source.name;
                let who="Rust";
                (format!("{head}{who} borrows {x} mutably"),format!("{head}{cap} borrow of {x}"))
            }
            (Self::Coercion,Fact::Activate{loan,site:ActivationSite::SliceInput(_),..})=>{
                let why=required(loan);
                (format!("as a slice{why}."),format!("as a slice{why}."))
            }
            (Self::Coercion,Fact::Activate{loan,..})=>{
                let why=required(loan);
                (format!("to form a slice reference{why}."),format!("for a slice{why}."))
            }
            _=>unreachable!("joint sentence needs both proof subjects")
        }
    }
}
// A named destination can be several assignments downstream of a
// move to a temporary. Join only to a proven, unique complete route
// with the very same source operand, guard and arm.
pub(super) fn transfer<'a>(p:&verify::Proven,lines:&'a [verify::Proven])->Option<&'a verify::Proven>{
    let Fact::Consumed{source,recipient:None,replaced:false,macro_name:None,..}=p.fact() else{return None};
    if p.capture().is_some() || p.execution.poll.is_some(){return None}
    let mut moves=lines.iter().filter(|q|matches!(q.fact(),Fact::Move{source:from,..} if source==from) &&
        p.domain().body.def_index()==q.domain().body.def_index() && p.domain().witness==q.domain().witness &&
        p.arm()==q.arm() && p.cue()==q.cue() && q.delivery().is_some());
    let q=moves.next()?;
    moves.next().is_none().then_some(q)
}

// The reference bound by a pattern and the reference used to format
// that binding are different. State their shared end only after both
// certificates reach the very same return edge.
fn pattern_loans(lines:&mut [verify::Proven],ids:&[usize]){
    use verify::temporary_loans::Limit;
    let &[first,j,third,ref rest @ ..] = ids else{return};
    let (i,k)=if matches!(lines[first].fact(),Fact::End{..}){(third,first)}else{(first,third)};
    let (a,b,c)=(&lines[i],&lines[j],&lines[k]);
    let (Fact::Store{dest,origin:None,stored:None,..},
         Fact::LastUse{holder,definition},
         Fact::End{loan,returning:Some(CallEnd::InMacro(call)),secondary:None,
             possible:None,purpose:None,operand:None,guard_end:None,link:None}) =
         (a.fact(),b.fact(),c.fact()) else{return};
    let Some(h)=&a.execution.interval else{return};
    let Limit::Payload{mac,..}=&h.limit else{return};
    let MarkWitness::Point(Cut::At(issue))=b.domain().witness else{return};
    let Some(site)=&c.expansion else{return};
    if site.effect!=h.from || site.mac!=*mac ||
        a.cue().is_none() && prefix(a).is_some() ||
        !matches!(mac.as_str(),"print"|"println"|"eprint"|"eprintln") ||
        !lines.iter().any(|q|matches!(q.fact(),Fact::Borrow{loan:from,to:None,formatting:Some(fmt),..}
            if from==loan && fmt.mac==*mac) && q.domain().body.def_index()==a.domain().body.def_index()
            && q.domain().witness==b.domain().witness && q.cue()==a.cue() && q.arm()==a.arm()) ||
        dest!=holder || h.loan.receiver.as_ref()!=Some(dest) || &loan.source!=dest ||
        h.loan.kind!=LoanKind::Shared || loan.kind!=LoanKind::Shared ||
        loan.index.is_none() || loan.region==h.loan.region || loan.issue!=format!("{issue:?}") ||
        definition!=&h.loan.issue || *call!=*mac ||
        a.domain().witness!=MarkWitness::Point(Cut::At(h.issue)) ||
        c.domain().witness!=MarkWitness::Edge(h.from,h.to) ||
        !rest.iter().all(|&id|matches!(lines[id].fact(),Fact::StorageEnd{place,..} if place==holder)) ||
        ids.iter().any(|&id|{
            let p=&lines[id];
            p.domain().body.def_index()!=a.domain().body.def_index() || p.cue()!=a.cue() ||
            p.arm()!=a.arm() || prefix(p)!=prefix(a) || p.execution.phrase.is_some() ||
            p.contrast.is_some() || p.departure.is_some() || p.capture().is_some() ||
            p.expansion.is_some() && id!=k || p.both.is_some()
        }) {
        return
    }
    let mac=mac.clone();
    lines[i].execution.phrase=Some(Phrase::PatternReference);
    lines[j].execution.phrase=Some(Phrase::PatternUse{mac});
    lines[k].execution.phrase=Some(Phrase::PatternEnds);
    // Layout can have placed the end on the original dot before its
    // definition. Only reorder the now-proven chain on this one dot.
    if first!=i {lines.swap(first,third)}
}

// Keep both issue points, including when the same lender also appears
// in another slot on this mark. The forward proof of a reborrow must
// meet the backward trace of that reference at the very same issue.
fn vector_loan(a: &verify::Proven, b: &verify::Proven) -> bool {
    let (Fact::Handoff { delivery: x }, Fact::Handoff { delivery: y }) =
        (a.fact(), b.fact()) else { return false };
    let (Some(Parcel::Vector { index, list, reborrow_input: Some(input), .. }),
        ItemOrigin::Borrow { source, kind, issue, producer },
        ItemOrigin::Borrow { source: other, kind: how, issue: next, producer: from }) =
        (&x.parcel, &x.origin, &y.origin) else { return false };
    *index < list.arity && x.parcel == y.parcel && x.destination == y.destination
        && matches!(&x.destination, Recipient::Argument { slot: 0, callee } if callee == "vec!")
        && source == other && kind == how && *kind != LoanKind::Unique && producer == from
        && x.read == *issue && y.read == *next && issue != next
        && x.reborrow.as_deref() == Some(format!("{next:?}").as_str()) && y.reborrow.is_none()
        && x.input.as_ref() == Some(&source.id)
        && y.input.as_ref() == Some(input) && input.projection == [crate::facts::EndProjection::Deref]
        && y.definitions.split_first() == Some((issue, x.definitions.as_slice()))
        && a.route() == b.route()
        && a.domain().body.def_index() == b.domain().body.def_index()
        && a.domain().witness == MarkWitness::Point(Cut::At(*issue))
        && b.domain().witness == MarkWitness::Point(Cut::At(*next))
        && a.cue() == b.cue() && a.arm() == b.arm() && prefix(a) == prefix(b)
        && x.components == y.components
        && [x,y].iter().all(|d| d.source_side && !d.receipt
            && d.selection.is_empty() && d.binding_read.is_none())
        && [a,b].iter().all(|p| p.execution.phrase.is_none() && p.contrast.is_none()
            && p.departure.is_none() && p.capture().is_none() && p.both.is_none())
}

// “This reference” needs the actual loan just introduced on this
// mark. Two references to the same lender can have different issues.
fn introduced_reference(start: &verify::Proven, handoff: &verify::Proven) -> bool {
    let Fact::Borrow { loan, to: None, usage: None, formatting: None } = start.fact() else {
        return false;
    };
    let Fact::Handoff { delivery } = handoff.fact() else { return false };
    let ItemOrigin::Borrow { issue, kind, source, .. } = &delivery.origin else { return false };
    loan.index.is_some() && loan.issue == format!("{issue:?}")
        && loan.kind == *kind && &loan.source == source
        && start.domain().witness == handoff.domain().witness
        && start.domain().body == handoff.domain().body
        && start.cue() == handoff.cue() && start.arm() == handoff.arm()
        && prefix(start) == prefix(handoff) && start.execution.phrase.is_none()
        && start.contrast.is_none() && start.departure.is_none()
        && start.both.is_none() && start.capture().is_none()
        && source.id.projection.is_empty() && loan.reborrow_through.is_none()
        && loan.via.is_none() && loan.receiver.is_none()
        && (delivery.components.is_empty()
            || matches!(delivery.components.as_slice(), [Component::Field { field, .. }]
                if field.parse::<usize>().is_err()))
}

pub(super) fn shared_lazy_heading(lines:&mut [verify::Proven]) {
    let mut marks=BTreeMap::<usize,Vec<usize>>::new();
    for p in lines.iter() {
        if matches!(p.cue(),Some(Cue::Frontier{label:Some(ArmLabel::ShortCircuit(_)
            |ArmLabel::Inner{..}|ArmLabel::Wildcard),..})) {
            marks.entry(p.node()).or_default();
        }
    }
    if marks.is_empty(){return}
    for (i,p) in lines.iter().enumerate(){
        if let Some(ids)=marks.get_mut(&p.node()){ids.push(i)}
    }
    // A receiver's last direct use can precede the call on the same
    // dot. A store and its destination can also share a dot. State
    // the common heading once, only with the identical two entrances
    // proved for every constituent, including the call's return.
    for ids in marks.values() {
        let [head, rest @ ..] = ids.as_slice() else {continue};
        let first=&lines[*head];
        if matches!(first.fact(), Fact::DirectLimit{..} | Fact::Store{..} | Fact::Consumed{..} | Fact::Handoff{..} | Fact::Borrow{..})
            && first.arm().is_none() && !first.execution.continuation
            && prefix(first).is_some()
            && rest.iter().all(|&j| lines[j].cue()==first.cue()
                 && lines[j].domain().body==first.domain().body
                 && (matches!(lines[j].fact(),Fact::CopyBehavior{..}) || prefix(&lines[j])==prefix(first))
                 && lines[j].arm()==first.arm()) {
            let paired=if let Fact::Handoff{delivery:d}=first.fact(){
                first.execution.joined_payload && rest.iter().all(|&j| {
                    lines[j].domain().witness==first.domain().witness
                        && matches!(lines[j].fact(),Fact::Consumed{source,..}
                            |Fact::CopyBehavior{subject:source,copy:false,..}
                            if matches!(&d.origin,ItemOrigin::Binding{place,..} if place.id==source.id))
                })
            }else{false};
            for &j in rest {
                if matches!(lines[j].fact(),Fact::CopyBehavior{..}){continue}
                lines[j].execution.shared_frontier=true;
                if paired && matches!(lines[j].fact(), Fact::Consumed{..}){
                    lines[j].execution.joined_payload=true;
                }
            }
        }
    }
}

// "Its" refers to the field immediately before it. Both proofs have
// to end at the very same aggregate write, with no other receiver.
fn some_member(store: &verify::Proven, payload: &verify::Proven) -> bool {
    let Fact::Store {
        dest, stored: None,
        origin: Some(StoreOrigin::Member {
            copied_from: None, string: false, constant: false, ..
        }), ..
    } = store.fact() else { return false };
    let Fact::Handoff { delivery: part } = payload.fact() else { return false };
    let Recipient::Binding { root, dest: slot } = &part.destination else { return false };
    let [field, Component::Variant { variant_name, index: 0, arity: 1, .. }] =
        part.components.as_slice() else { return false };
    let [write] = store.route() else { return false };
    store.execution.result_type.as_deref() == Some("Option")
        && variant_name == "Some" && dest.components.as_slice() == std::slice::from_ref(field)
        && slot.components == part.components && root.local == dest.id.local
        && root.projection.is_empty() && dest.id.contains(&slot.id)
        && matches!(part.origin, ItemOrigin::Constant)
        && !part.source_side && !part.receipt && part.operand == Some(0)
        && payload.route() == [part.read, *write]
        && store.domain().body == payload.domain().body
        && store.domain().witness == payload.domain().witness
        && [store, payload].iter().all(|p| p.execution.phrase.is_none()
            && p.arm().is_none() && p.cue().is_none() && prefix(p).is_none())
}

pub(super) fn combine(lines:&mut [verify::Proven]){
    let mut marks=BTreeMap::<usize,Vec<usize>>::new();
    for (i,p) in lines.iter().enumerate(){marks.entry(p.node()).or_default().push(i)}
    // A decision that receives a relocated failure end must
    // introduce its own borrow before the two outcomes are read.
    for ids in marks.values(){
        let &[i,j,k]=ids.as_slice() else{continue};
        let Fact::Borrow{loan,..}=lines[k].fact() else{continue};
        if matches!(lines[i].fact(),Fact::End{loan:q,..} if q==loan)
            && [i,j].iter().all(|&z|{
                let p=&lines[z];
                p.domain().body==lines[k].domain().body && p.execution.test_row.is_some() &&
                p.execution.end_origin.as_ref().and_then(|e|e.outcome.as_ref()).is_some_and(|o|o.choice=="None")
            }){
            lines.swap(j,k);
            lines.swap(i,j);
        }
    }
    for ids in marks.values(){pattern_loans(lines,ids)}
    for ids in marks.values() { tracking_cut::before_drops(lines, ids) }
    for ids in marks.values() {
        if let &[i, j] = ids.as_slice() {
            if some_member(&lines[i], &lines[j]) {
                lines[i].execution.phrase = Some(Phrase::OptionMember);
                lines[j].execution.phrase = Some(Phrase::SomeConstant);
            }
        }
        for pair in ids.windows(2) {
            let (i,j) = (pair[0],pair[1]);
            if vector_loan(&lines[i], &lines[j]) {
                let (first, last) = match ids.as_slice() {
                    &[start, a, b] if (a, b) == (i, j)
                        && introduced_reference(&lines[start], &lines[i]) =>
                        (Phrase::VectorPosition, Phrase::VectorHolds),
                    _ => (Phrase::VectorReborrow, Phrase::VectorElement),
                };
                lines[i].execution.phrase = Some(first);
                lines[j].execution.phrase = Some(last);
            }
        }
    }
    // Omit a repeated receiver only immediately after its own borrow
    // on the same mark. The full transfer remains in the certificate.
    for ids in marks.values(){
        let &[i,j]=ids.as_slice() else{continue};
        let (a,b)=(&lines[i],&lines[j]);
        let (Fact::Borrow{loan,to:Some(Destination::Call{callee,argument:1,..}),usage:None,formatting:None},
            Fact::Relay{callee:maker,mode:RelayMode::Method{source,how:Pass::ByValue},argument:1,..})=
            (a.fact(),b.fact()) else{continue};
        if source==&loan.source && maker==callee && a.route().len()==2 && b.route().starts_with(a.route())
            && a.domain().body.def_index()==b.domain().body.def_index() &&
            a.arm()==b.arm() && a.cue()==b.cue() && prefix(a)==prefix(b) &&
            [a,b].iter().all(|q|q.execution.input.as_ref().is_some_and(|s|s.receiver)
                && q.execution.phrase.is_none() && q.execution.written.is_none() &&
                q.contrast.is_none() && q.capture().is_none() && q.departure.is_none()) {
            lines[j].execution.phrase=Some(Phrase::MethodResult);
        }
    }
    // Ref and RawPtr are consecutive statements. Keep their two
    // proofs together even if a different loan ends on the same row.
    for ids in marks.values(){
        for (k,&i) in ids.iter().enumerate(){
            let a=&lines[i];
            let Fact::Borrow{loan,to:None,usage:None,formatting:None}=a.fact()else{continue};
            let MarkWitness::Point(Cut::At(issue))=a.domain().witness else{continue};
            let Some(j)=(k+1..ids.len()).find(|&j|{
                let b=&lines[ids[j]];
                b.execution.pointer_input.as_ref().and_then(verify::PointerInput::fresh).is_some_and(|p|
                    p.address==issue.successor_within_block()) &&
                    matches!(b.fact(),Fact::End{loan:last,..} if last==loan) &&
                    a.domain().body.def_index()==b.domain().body.def_index() &&
                    a.arm()==b.arm() && a.cue()==b.cue() && prefix(a)==prefix(b)
            })else{continue};
            for z in (k+2..=j).rev(){lines.swap(ids[z],ids[z-1])}
        }
    }
    // Equal sort keys can put the call before its own borrow. Correct
    // only adjacent samples of the very same uninterrupted loan.
    for ids in marks.values(){
        for pair in ids.windows(2){
            let (i,j)=(pair[0],pair[1]);
            let (a,b)=(&lines[i],&lines[j]);
            if let (Fact::Activate{loan,..},Fact::Reserve{loan:start,..})=(a.fact(),b.fact()){
                if loan==start && a.domain().body.def_index()==b.domain().body.def_index()
                    && a.arm()==b.arm() && a.cue()==b.cue() && prefix(a)==prefix(b)
                    && a.execution.phrase.is_none() && b.execution.phrase.is_none()
                    && matches!(b.domain().witness,MarkWitness::Point(Cut::At(at))
                        if a.execution.simple_activation==Some(at)){
                    lines.swap(i,j);
                }
            }
        }
    }
    // Link the source consequence only to a transfer already
    // checked on the same operand, including any temporary stage.
    for i in 0..lines.len(){
        let p=&lines[i];
        let Some(q)=transfer(p,lines) else{continue};
        if let Fact::Move{to:Destination::Place(dest),..}=q.fact() {
            // Refer to the newly built owner only when that literal's
            // construction is itself proven, for this exact delivery.
            if p.execution.assignment_order.is_none() && q.literal_input()
                && !dest.components.is_empty()
                && dest.components.iter().all(|x|matches!(x,Component::Tuple(_)|Component::Field{..}|Component::Array{..}))
                && lines.iter().any(|s|s.domain().body==q.domain().body &&
                    matches!(s.domain().witness,MarkWitness::Point(Cut::At(at)) if q.delivery()==Some(at)) &&
                    matches!(s.fact(),Fact::Store{dest:root,origin:Some(StoreOrigin::Aggregate{..}),..}
                        if root.id.projection.is_empty() && root.id.contains(&dest.id))) {
                let field=dest.clone();
                let p=&mut lines[i];
                p.execution.consumed_place=Some(field);
                let (a,b)=render(p);
                if a.split_whitespace().count()>25 || b.split_whitespace().count()>25 {
                    p.execution.consumed_place=None;
                }
            }
            continue;
        }
        let Fact::Move{to:Destination::Call{callee,for_loop:false,..},..}=q.fact() else{continue};
        let n=prefix(p).map_or(0,|x|x.split_whitespace().count());
        if q.execution.addition {
            let p=&mut lines[i];
            p.execution.consumed_call=Some("+".into());
            let (a,b)=render(p);
            if a.split_whitespace().count()>25 || b.split_whitespace().count()>25{p.execution.consumed_call=None}
        }else if callee.split_whitespace().count()==1 &&
            !matches!(callee.as_str(),"deref"|"deref_mut"|".await"){
            let name=callee.clone();
            let p=&mut lines[i];
            p.execution.consumed_call=Some(name);
            // A longer verified condition need not cost the destination.
            // Retain it only if both complete forms still fit.
            if n>6 {
                let (a,b)=render(p);
                if [a,b].iter().any(|s|s.split_whitespace().count()>25) {
                    p.execution.consumed_call=None
                }
            }
        }
    }
    for ids in marks.values(){
        if ids.iter().any(|&i|lines[i].execution.refill.is_some() || lines[i].execution.input_end.is_some() || lines[i].execution.input_drop.is_some() || lines[i].execution.cleanup_end.is_some() || lines[i].execution.retained_slice.is_some() || lines[i].execution.dispatch.is_some() || !lines[i].execution.parts.is_empty()){continue}
        for &i in ids{
            let a=&lines[i];
            let Fact::CallerBoundary{holder,boundary:Boundary::ThroughTry(_),..}=a.fact() else{continue};
            let MarkWitness::Edge(at,_)=a.domain().witness else{continue};
            let Some(&j)=ids.iter().find(|&&j|{
                let b=&lines[j];
                matches!(b.fact(),Fact::DirectLimit{holder:h,limit:ReferenceLimitKind::Current,exposed:false} if h==holder)
                && b.domain().witness==MarkWitness::Point(Cut::At(at))
                && a.domain().body.def_index()==b.domain().body.def_index()
                && [a,b].iter().all(|p|p.arm().is_none() && prefix(p).is_none() && p.contrast.is_none() &&
                    p.execution.poll.is_none() && p.capture().is_none() && p.departure.is_none())
            }) else{continue};
            lines[i].execution.phrase=Some(Phrase::TryExit);
            lines[j].execution.phrase=Some(Phrase::TryRead);
            // Name the direct use at the issue before stating the later
            // failure and success outcomes of the paired reborrow.
            if ids.windows(2).any(|w|w==[i,j]) {lines.swap(i,j)}
        }
        // The unconditional argument scope already supplies this
        // boundary. Keep the per-arm drop proof in its own sentence.
        for &i in ids {
            let p=&lines[i];
            let Fact::NoPayload{place,..}=p.fact() else{continue};
            if !p.execution.moved_string && p.execution.drop_regions.is_empty() &&
                matches!(p.fact(),Fact::NoPayload{known:None,variant:None,boxed:false,checked:true,subject,..} if *subject==place.id) &&
                p.arm().is_none() && prefix(p).is_none() && p.capture().is_none() &&
                ids.windows(2).any(|pair|pair[1]==i && {
                    let q=&lines[pair[0]];
                    q.domain().body.def_index()==p.domain().body.def_index() && q.capture().is_none() &&
                    q.arm().is_none() && prefix(q).is_none() &&
                    matches!(q.fact(),Fact::StorageEnd{place:h,parameter:true,..} if h==place)
                }){
                lines[i].execution.phrase=Some(Phrase::EmptyParameter);
                continue
            }
            if p.execution.moved_string && p.execution.drop_regions.is_empty() &&
                p.contrast.is_none() && p.both.is_none() &&
                prefix(p).is_some_and(|s|s.split_whitespace().count()<=8) &&
                ids.iter().any(|&j|{
                    let q=&lines[j];
                    q.domain().body.def_index()==p.domain().body.def_index() &&
                    q.arm().is_none() && prefix(q).is_none() &&
                    matches!(q.fact(),Fact::StorageEnd{place:h,parameter:true,..} if h==place)
                }){
                lines[i].execution.phrase=Some(Phrase::EmptyArgument);
            }
        }
        // Describe one Option construction once. The transfer needs
        // its own checked arrow from the very same call and scratch
        // operand so shortening the receipt loses no provenance.
        for pair in ids.windows(2){
            let (i,j)=(pair[0],pair[1]);
            let (a,b)=(&lines[i],&lines[j]);
            if a.domain().body.def_index()!=b.domain().body.def_index() || a.arm()!=b.arm() ||
                a.cue()!=b.cue() || a.execution.phrase.is_some() || b.execution.phrase.is_some() ||
                [a,b].iter().any(|p|p.arm().is_some() || prefix(p).is_some() || p.expansion.is_some() ||
                    p.capture().is_some() || p.execution.poll.is_some()){continue}
            match (a.fact(),b.fact()){
                (Fact::StaticCopy{dest,item,source,address,..},
                 Fact::Store{dest:d,origin:Some(StoreOrigin::StaticRead{item:x,source:s,address:h}),..})
                    if (d,x,s,h)==(dest,item,source,address) && a.route()==b.route() && a.domain().witness==b.domain().witness=>{
                    lines[i].execution.phrase=Some(Phrase::StaticSource);
                    lines[j].execution.phrase=Some(Phrase::StaticReceipt);
                }
                (Fact::Relay{mode:RelayMode::Packed{parts,how:Pass::Move},callee,receiver,argument,passed},
                 Fact::Constructed{passed:target,variant,tag,fields,slot,tuple:true,..})=>{
                    let [Component::Variant{variant:v,arity,variant_name,..}]=parts.as_slice() else{continue};
                    if a.route().len()!=3 || b.route()!=&a.route()[1..] || passed!=slot || receiver!=&target.callee ||
                        *argument!=target.argument || variant_name!=variant || arity!=fields || tag!=v ||
                        *argument!=1 || !matches!(b.domain().witness,MarkWitness::Point(Cut::At(at)) if format!("{at:?}")==target.at){continue}
                    let nested=callee=="Box::new" && receiver==callee && a.execution.packed_type==Some("Box")
                        && a.execution.boxed_fields.is_none();
                    lines[i].execution.phrase=Some(Phrase::PackedValue);
                    lines[j].execution.phrase=Some(Phrase::PackedArgument{nested});
                }
                _=>{}
            }
        }
        for pair in ids.windows(2){
            let (i,j)=(pair[0],pair[1]);
            let (a,b)=(&lines[i],&lines[j]);
            let Fact::Store{dest:root,origin:Some(StoreOrigin::Aggregate{form:Construction::Variant{index,name},
                arity:1,constants:false,..}),stored:None,..}=a.fact() else{continue};
            let Fact::Store{dest,origin:Some(StoreOrigin::Element{aggregate,string:true,operand:0,..}),
                stored:Some(value),..}=b.fact() else{continue};
            let [Component::Variant{variant,option_string:true,arity:1,index:0,..}]=dest.components.as_slice() else{continue};
            let Supply::Produced{at,normal,callee}=&value.source else{continue};
            let body=a.domain().body.def_index();
            if a.execution.pending_let!=b.execution.pending_let ||
                name!="Some" || variant!=index || root.id!=*aggregate || !root.id.contains(&dest.id) ||
                a.domain().witness!=b.domain().witness || value.mode!=Pass::Move ||
                b.domain().body.def_index()!=body || [a,b].iter().any(|p|p.arm().is_some() || prefix(p).is_some()) ||
                !lines.iter().any(|q|q.domain().body.def_index()==body && q.arm().is_none() &&
                    matches!(q.domain().mark,MarkRef::Arrow(_)) &&
                    matches!(q.domain().witness,MarkWitness::Edge(x,y) if x==*at && y==*normal) &&
                    matches!(q.fact(),Fact::Result{callee:f,dest:d,
                        via:ResultPath::Staged{source,operand:0,copy:false,..}} if f==callee && d==dest && *source==value.input)){
                continue
            }
            lines[i].execution.phrase=Some(Phrase::OptionOwner);
            lines[j].execution.phrase=Some(Phrase::OptionValue);
        }
        for trio in ids.windows(3){
            let (i,j,k)=(trio[0],trio[1],trio[2]);
            let (a,b,c)=(&lines[i],&lines[j],&lines[k]);
            let (Fact::Store{dest,origin:Some(StoreOrigin::OwnedString),..},
                Fact::Handoff{delivery:x},Fact::Handoff{delivery:y})=(a.fact(),b.fact(),c.fact()) else{continue};
            let (ItemOrigin::Projection{part,..},Recipient::Binding{dest:target,..})=(&x.origin,&x.destination) else{continue};
            if !b.execution.destructuring || !c.execution.destructuring || dest!=target ||
                !part.name.split_once(" of the result of ").is_some_and(|(_,f)|f.split_whitespace().count()==1) ||
                part.name.split_whitespace().count()>13 || x.origin!=y.origin || x.destination!=y.destination ||
                x.source_side || !y.source_side || !y.extracted || x.mode!=Pass::Move || y.mode!=Pass::Move ||
                a.domain().witness!=b.domain().witness || b.route()!=c.route() || b.delivery()!=Some(x.read) ||
                [a,b,c].iter().any(|p|p.execution.phrase.is_some() || p.contrast.is_some() || p.arm().is_some() ||
                    p.capture().is_some() || prefix(p).is_some() || p.domain().body.def_index()!=a.domain().body.def_index()){continue}
            lines[i].execution.phrase=Some(Phrase::FieldOwner);
            lines[j].execution.phrase=Some(Phrase::FieldReceipt);
            lines[k].execution.phrase=Some(Phrase::FieldOrigin);
        }
        // Join only the adjacent proof of this *same* incoming
        // loan to the creation of the actual reference operand.
        // A custom Deref need not return data inside its receiver.
        for (pos,pair) in ids.windows(2).enumerate(){
            let (i,j)=(pair[0],pair[1]);
            let (a,b)=(&lines[i],&lines[j]);
            let plain=|q:&verify::Proven| prefix(q).is_none() && q.arm().is_none() &&
                q.contrast.is_none() && q.execution.phrase.is_none() && q.both.is_none() &&
                a.domain().body.def_index()==q.domain().body.def_index();
            let Fact::Borrow{loan,to:Some(Destination::Call{argument:1,..}),formatting:None,
                usage:Some(BorrowUse::Argument{second:None,kind:LoanKind::Shared,passed,..})}=a.fact() else{continue};
            let Fact::Relay{mode:RelayMode::Reborrow{source,kind:LoanKind::Shared,..},
                receiver,passed:out,..}=b.fact() else{continue};
            let Some(adjust)=&b.execution.adjustment else{continue};
            let MarkWitness::Edge(first,_)=b.domain().witness else{continue};
            if !plain(a) || !plain(b) || loan.kind!=LoanKind::Shared || loan.source!=*source ||
                loan.reborrow_through.is_some() || passed!=&adjust.input ||
                a.delivery()!=Some(first) || !b.route().starts_with(a.route()) ||
                a.route().last()!=Some(&first){continue}
            let named=|q:&verify::Proven|q.execution.input.as_ref().filter(|a|!a.receiver).and_then(|a|a.name.clone());
            if adjust.standard && named(b).is_some(){
                lines[i].execution.phrase=Some(Phrase::Coerced{callee:receiver.clone()});
                lines[j].execution.phrase=Some(Phrase::AsParameter);
            }else if let Some(&k)=ids.get(pos+2){
                let c=&lines[k];
                let Some(param)=named(c) else{continue};
                let Some(last)=&c.execution.adjustment else{continue};
                let MarkWitness::Edge(second,_)=c.domain().witness else{continue};
                if plain(c) && matches!(c.fact(),Fact::Relay{mode:RelayMode::Lent{kind:LoanKind::Shared,deref:true},..})
                    && last.input==*out && b.delivery()==Some(second) && c.route().first()==Some(&second){
                    lines[i].execution.phrase=Some(Phrase::SourceLoan);
                    lines[j].execution.phrase=Some(Phrase::Adapted{param});
                    lines[k].execution.phrase=Some(Phrase::FinalCall);
                }
            }
        }
        for triple in ids.windows(3){
            let (i,j,k)=(triple[0],triple[1],triple[2]);
            let (a,b,c)=(&lines[i],&lines[j],&lines[k]);
            let Fact::CallerBoundary{holder,boundary:Boundary::Both,..}=a.fact() else{continue};
            let Fact::DirectLimit{holder:skip,limit:ReferenceLimitKind::Branch,exposed:false}=b.fact() else{continue};
            let Fact::DirectLimit{holder:read,limit:ReferenceLimitKind::Current,exposed:false}=c.fact() else{continue};
            if holder!=skip || holder!=read || [a,b,c].iter().any(|q|q.capture().is_some() ||
                q.execution.poll.is_some() || q.contrast.is_some() || q.departure.is_some() ||
                q.domain().body.def_index()!=a.domain().body.def_index()){continue}
            let MarkWitness::Union(edges)=&a.domain().witness else{continue};
            let [MarkWitness::Edge(test,leg),MarkWitness::Edge(last,_)]=edges.as_slice() else{continue};
            if !matches!(b.domain().witness,MarkWitness::Edge(x,y) if (x,y)==(*test,*leg))
                || !matches!(c.domain().witness,MarkWitness::Point(Cut::At(at)) if at==*last)
                || prefix(a).is_some() || a.arm().is_some() || b.arm()!=Some((*test,*leg)) ||
                !c.arm().is_some_and(|(x,y)|x==*test && y!=*leg){continue}
            let copied=lines.iter().any(|q|
                matches!(q.fact(),Fact::Copy{source,to:Destination::Return,..} if source==holder) &&
                q.domain().body.def_index()==a.domain().body.def_index() && q.arm()==c.arm() &&
                q.cue()==c.cue() && q.domain().witness==c.domain().witness);
            lines[i].execution.phrase=Some(Phrase::LastDirect);
            lines[j].execution.phrase=Some(Phrase::BothPaths);
            if copied {lines[k].execution.phrase=Some(Phrase::ReturnCopy)}
        }
        for (k,pair) in ids.windows(2).enumerate(){
            let (i,j)=(pair[0],pair[1]);
            let (a,b)=(&lines[i],&lines[j]);
            if let (Some(arg),Fact::Borrow{loan,to:None,usage:None,formatting:None},Fact::End{loan:end,..})=
                    (b.execution.pointer_input.as_ref().and_then(verify::PointerInput::fresh),a.fact(),b.fact()){
                if loan==end && a.domain().body.def_index()==b.domain().body.def_index() &&
                    matches!(a.domain().witness,MarkWitness::Point(Cut::At(issue)) if issue.successor_within_block()==arg.address) &&
                    b.domain().witness==MarkWitness::Edge(arg.address,arg.after) &&
                    a.arm()==b.arm() && a.cue()==b.cue() && prefix(a)==prefix(b) &&
                    [a,b].iter().all(|p|p.both.is_none() && p.contrast.is_none() && p.departure.is_none() &&
                        p.capture().is_none() && p.execution.poll.is_none() && p.execution.phrase.is_none()){
                    let (first,short)=Phrase::Pointer.words(a,false);
                    let (last,end)=Phrase::Address.words(b,true);
                    if first.split_whitespace().count()+last.split_whitespace().count()<=25 &&
                        short.split_whitespace().count()+end.split_whitespace().count()<=25 {
                        lines[i].execution.phrase=Some(Phrase::Pointer);
                        lines[j].execution.phrase=Some(Phrase::Address);
                    }
                }
                continue
            }
            if let (Some(arg),Fact::Borrow{loan,..},Fact::End{loan:end,returning:Some(CallEnd::Named(name)),
                operand:None,possible:None,purpose:None,secondary:None,link:None,guard_end:None})=
                    (&a.execution.mutable_input,a.fact(),b.fact()){
                if loan==end && name==&arg.callee && a.domain().body.def_index()==b.domain().body.def_index() &&
                    b.domain().witness==MarkWitness::Edge(arg.activation,arg.after) &&
                    a.arm()==b.arm() && a.cue()==b.cue() && prefix(a)==prefix(b) &&
                    [a,b].iter().all(|p|p.both.is_none() && p.contrast.is_none() && p.departure.is_none() &&
                        p.capture().is_none() && p.execution.poll.is_none() && p.execution.phrase.is_none()){
                    let first=Phrase::Input(arg.clone());
                    let (ex,br)=first.words(a,false);
                    if ex.split_whitespace().count()<=21 && br.split_whitespace().count()<=23{
                        lines[i].execution.phrase=Some(first);
                        lines[j].execution.phrase=Some(Phrase::Finish);
                    }
                }
                continue
            }
            let Fact::Reserve{loan,aggregate,slice_coercion}=a.fact() else{continue};
            let Fact::Activate{loan:other,method,site}=b.fact() else{continue};
            let same=|p:&verify::Proven|p.domain().body.def_index()==a.domain().body.def_index()
                && p.arm()==a.arm() && p.cue()==a.cue() && prefix(p)==prefix(a)
                && p.both.is_none() && p.contrast.is_none() && p.departure.is_none();
            if matches!(site,ActivationSite::Saved|ActivationSite::SavedArgument(_)) || loan!=other || !same(a) || !same(b) ||
                a.execution.argument_read.is_some() || aggregate.is_some()!=matches!(site,ActivationSite::Aggregate) ||
                !matches!(a.domain().witness,MarkWitness::Point(Cut::At(at)) if Some(at)==b.execution.simple_activation)
                // A heading inside a joined sentence belongs only to
                // this run of phases. Require identical proved paths
                // and no intervening use from reservation to activation.
                || a.execution.poll!=b.execution.poll || a.execution.else_branch!=b.execution.else_branch
                || a.execution.continuation!=b.execution.continuation{
                continue
            }
            let tail=ids.get(k+2).copied();
            let mut finish=None;
            let (first,next)=match (method,site,slice_coercion){
                (Some(m),ActivationSite::Call|ActivationSite::Direct,false)=>{
                    let direct=matches!(site,ActivationSite::Direct);
                    if !direct{
                        finish=tail.filter(|&n|{
                            let e=&lines[n];
                            same(e) && e.domain().witness==b.domain().witness &&
                            matches!(e.fact(),Fact::End{loan:l,returning:Some(CallEnd::Named(name)),
                                operand:None,possible:None,purpose:None,secondary:None,link:None,guard_end:None}
                                if l==loan && name==&m.method)
                        });
                    }
                    let call=m.constant.map_or_else(||m.method.clone(),|n|format!("{}({n})",m.method));
                    (Phrase::Subject{call},Phrase::Action{ending:finish.is_some(),direct})
                }
                (None,ActivationSite::Slice,true)=>(Phrase::Slice,Phrase::Coercion),
                (None,ActivationSite::Call,false)=>(Phrase::UnnamedCall,Phrase::DuringCall),
                (None,ActivationSite::Aggregate,false)=>(Phrase::Build,Phrase::DuringBuild),
                (None,ActivationSite::SliceInput(Passed{callee,..}),true)=>(Phrase::SliceFor{callee:callee.clone()},Phrase::Coercion),
                _=>continue
            };
            let mut pieces=vec![(&first,a),(&next,b)];
            if let Some(n)=finish{pieces.push((&Phrase::Finish,&lines[n]))}
            let mut total=[0,0];
            for (k,(step,p)) in pieces.iter().enumerate(){
                let (x,y)=step.words(p,k>0);
                total[0]+=x.split_whitespace().count();
                total[1]+=y.split_whitespace().count();
            }
            if total.iter().any(|&n|n>25){continue}
            lines[i].execution.phrase=Some(first);
            lines[j].execution.phrase=Some(next);
            if let Some(n)=finish{lines[n].execution.phrase=Some(Phrase::Finish)}
        }
    }
}

// A fieldless or drop-free active variant explains a lexical end on
// its own. Keep the type noun for unknown variants and custom Drop.
// A separate early-return clause also identifies the place and exit.
fn drop_detail(p:&verify::Proven,scope:bool,full:String,short:String)->(String,String){
    let lead=if scope {5}else{0};
    use verify::scope_exit::Contents;
    let suffix=match p.execution.scope_contents.as_deref(){
        Some(Contents::Unit(v))=>format!("{v} has no fields to drop."),
        Some(Contents::Plain(v))=>format!("No field of {v} needs dropping."),
        Some(Contents::Custom)=>"Rust runs its Drop implementation.".to_owned(),
        _=>return (full,short),
    };
    let context=prefix(p).map_or(0,|s|s.split_whitespace().count());
    if context+lead+full.split_whitespace().count()+suffix.split_whitespace().count()>25 {
        return (full,short)
    }
    if scope && matches!(p.execution.scope_contents.as_deref(),
        Some(Contents::Unit(_)|Contents::Plain(_))) {
        return (suffix.clone(),suffix)
    }
    (format!("{full} {suffix}"),format!("{short} {suffix}"))
}

fn resource_drop(p:&verify::Proven)->(String,String){
    if let Some(handle) = p.execution.drop_handle {
        let kind = handle.name();
        (format!("Its {kind} is dropped."), format!("{kind} dropped."))
    } else {
        ("Its resource is dropped.".into(), "Resource dropped.".into())
    }
}

fn drop_contents(p:&verify::Proven)->(String,String){
    let (long, short) = resource_drop(p);
    drop_detail(p,true,long,short)
}

fn drop_on_return(p:&verify::Proven,name:&str)->(String,String){
    let body_noun = body_words(p).0;
    let noun=if p.execution.return_resource {
        p.execution.drop_handle.map_or("resource", |h| h.name())
    } else { "value" };
    drop_detail(p,false,format!("{name}’s {noun} is dropped when the {body_noun} returns."),
        format!("{name} dropped on return."))
}

fn return_lines(proof:&verify::Proven)->String{
    proof.execution.early_exits.iter().map(|(l,_,_)|l).collect::<BTreeSet<_>>()
        .into_iter().map(|l|format!("L{l}")).collect::<Vec<_>>().join(" or ")
}

// An empty MIR slot alone cannot distinguish a bare declaration
// from a return during initialization. Only append a verified detail.
fn without_initializing(proof:&verify::Proven,name:&str,detail:&str)->(String,String){
    if names_return(proof){
        let which=return_lines(proof);
        (format!("Execution returns at {which} without initializing {name}.{detail}"),
         format!("Return at {which} without initializing {name}.{detail}"))
    }else{
        (format!("Execution leaves this scope without initializing {name}.{detail}"),
         format!("Scope ends without initializing {name}.{detail}"))
    }
}
