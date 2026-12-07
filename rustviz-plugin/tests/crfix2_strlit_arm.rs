// CR16 (crfix2, D13/D19): a string literal pattern is compared with
// `PartialEq::eq`, a call MIR makes (`CallSource::MatchCmp`) that the
// student never wrote: no clause names `eq`.
fn main() {
    let s = String::from("say \"hi\"");
    let n = match s.as_str() {
        "a\"b" => { let t = s; t.len() }
        _ => 0,
    };
    println!("{} {}", n, "q\"uote");
}
