fn f(mut v: Vec<String>, c: bool) {
    while let Some(s) = v.pop() && c && s.len() > 0 {
        let x = s;
        if x.len() > 1 { break; }
        if c { v.push(x); }
    }
    v.clear();
}
