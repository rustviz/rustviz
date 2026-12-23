fn main() {
    let a = String::from("a");
    let b = String::from("b");
    let mut left = Some(&a);
    let mut right = Some(&b);
    match (&mut left, &mut right) {
        (Some(first), Some(second)) => {
            std::mem::swap(second, first);
            let _ = (*first, *second);
        }
        _ => return,
    }
    println!("{left:?} {right:?}");
}
