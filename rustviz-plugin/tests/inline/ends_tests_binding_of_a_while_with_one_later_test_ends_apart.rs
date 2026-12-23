fn f(mut v: Vec<String>, c: bool) {
    while let Some(s) = v.pop() && c {
        let x = s;
        v.push(x);
    }
    v.clear();
}
