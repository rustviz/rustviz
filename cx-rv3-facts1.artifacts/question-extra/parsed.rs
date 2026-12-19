// combo: try_op + or_pat: propagating None via ? inside an or-pattern arm drops both the bound payload and any un-bound sibling from the matched variant
fn parse_either(pair: (Option<String>, Option<String>)) -> Option<usize> {
    match pair {
        (Some(s), None) | (None, Some(s)) => {
            let n = s.parse::<usize>().ok()?;
            Some(n)
        }
        _ => None,
    }
}

fn main() {
    let _ = parse_either((None, Some(String::from("12"))));
}
