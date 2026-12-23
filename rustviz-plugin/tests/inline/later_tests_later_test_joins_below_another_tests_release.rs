fn bump(r: &mut i32) -> bool { *r += 1; *r > 2 }
fn chain(o: Option<i32>, p: Option<i32>) {
    let mut d = 0;
    let r = &mut d;
    if let Some(x) = o && let Some(y) = p && bump(r) {
        println!("{} {}", x, y);
    } else {
        println!("no");
    }
    println!("{}", d);
}
