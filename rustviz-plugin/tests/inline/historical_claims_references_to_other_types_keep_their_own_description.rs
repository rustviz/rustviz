fn f(n: i32) {
    let msg = match n {
        0 => "zero",
        _ => "other",
    };
    drop(msg);
}
