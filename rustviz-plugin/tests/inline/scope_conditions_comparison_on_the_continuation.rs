// combo: let_chain + try_op: using ? inside the second leg of an if-let chain drops the binding moved in the first leg on early return
fn parse_both(a: Option<String>, b: Option<&str>) -> Option<usize> {
    if let Some(s) = a && b?.len() > 0 {
        Some(1)
    } else {
        None
    }
}

fn main() {
    let _ = parse_both(Some(String::from("hi")), None);
}
