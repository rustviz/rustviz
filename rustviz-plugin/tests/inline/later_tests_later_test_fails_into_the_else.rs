fn bump(r: &mut i32) -> bool { *r += 1; *r > 2 }
fn chain(o: Option<i32>) {
    let mut a = 0;
    let r = &mut a;
    if let Some(x) = o && bump(r) {
        println!("{}", x);
    } else {
        println!("no");
    }
    println!("{}", a);
}
