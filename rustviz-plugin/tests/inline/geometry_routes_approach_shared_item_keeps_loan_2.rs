pub fn f(mut v: Vec<Option<String>>) {
    while let Some(t) = v.pop() {
        match t {
            Some(x) if {
                if x.is_empty() { continue; }
                x.len() == 1
            } => break,
            _ => (),
        }
    }
}
