fn main() {
    let mut best = None;
    for score in [4, 9, 2] {
        match best {
            None => best = Some(score),
            Some(old) if score > old => best = Some(score),
            Some(_) => println!("keep"),
        }
    }
    println!("{best:?}");
}
