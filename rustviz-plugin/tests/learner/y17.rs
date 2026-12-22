fn main() {
    let mut a = 1;
    let mut b = 2;
    let use_a = a > b;
    let mut slot: Option<&mut i32> = None;
    if use_a {
        slot = Some(&mut a);
    } else {
        slot = Some(&mut b);
    }
    println!("picked");
    if let Some(x) = slot {
        *x += 1;
    }
    println!("{a} {b}");
}
