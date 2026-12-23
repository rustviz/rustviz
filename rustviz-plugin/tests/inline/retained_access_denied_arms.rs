fn make() -> String { "fresh".to_owned() }
fn pick(n: u8) {
    let left = Some(make());
    let right = Some(make());
    match (left, right, make()) {
        (Some(a), _, _) if n == 1 => drop(a),
        (_, Some(b), _) => drop(b),
        (_, _, c) => drop(c),
    }
}
fn main() {
    pick(1);
}
