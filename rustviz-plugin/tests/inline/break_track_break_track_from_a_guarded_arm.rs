pub fn f(v: Vec<Option<String>>, mut a: String) -> String {
    'outer: for t in v {
        match t {
            Some(x) if {
                if x.is_empty() {
                    continue 'outer;
                }
                x == a
            } => break,
            Some(y) => a = y,
            None => return a,
        }
    }
    a
}
