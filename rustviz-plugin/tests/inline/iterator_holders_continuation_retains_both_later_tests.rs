fn f(mut v: Vec<i32>, flag: bool, opt: Option<String>) {
    for x in &mut v { *x += 1; }
    if flag {
        if let Some(s) = opt { drop(s); }
    }
}
