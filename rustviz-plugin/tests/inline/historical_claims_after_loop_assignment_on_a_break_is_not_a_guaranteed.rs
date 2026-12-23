fn for_loop(n: i32) {
    let mut a = Some(String::from("a"));
    if n > 1 { drop(a); }
    for _ in 0..n {
        a = Some(String::from("b"));
        break;
    }
}
fn match_arm(n: i32) {
    let mut x = Some(String::from("a"));
    match n { 1 => drop(x), _ => {} }
    for _ in 0..n {
        x = Some(String::from("b"));
        break;
    }
}
