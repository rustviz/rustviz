pub fn f(mut v: Vec<String>, mut s: String) -> String {
    loop {
        let old = s;
        let Some(x) = v.pop() else {
            return old;
        };
        if x == old {
            s = x;
            break;
        }
        s = old;
    }
    s
}
