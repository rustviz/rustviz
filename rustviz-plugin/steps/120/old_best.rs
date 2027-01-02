fn longest<'a>(x: &'a String, y: &'a String) -> &'a String {
    if x.len() > y.len() { x } else { y }
}
fn main() {
    let first = String::from("Emma");
    let second = String::from("Dune");
    let mut best = &first;
    let before = best;
    best = longest(best, &second);
    println!("{best}");
    println!("{before}");
    let shelf = second;
}
