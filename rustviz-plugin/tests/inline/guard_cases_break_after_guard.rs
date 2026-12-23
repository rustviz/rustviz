pub fn f(mut v: Vec<Option<String>>) {
    loop {
        let Some(t) = v.pop() else { break };
        match t {
            Some(x) if x.len() > 2 => break,
            _ => {}
        }
    }
}
