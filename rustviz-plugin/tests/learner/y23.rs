enum Side {
    Left,
    Right,
}
struct Pair {
    l: String,
    r: String,
}
fn side(p: &mut Pair, s: Side) -> &mut String {
    match s {
        Side::Left => &mut p.l,
        Side::Right => &mut p.r,
    }
}
fn main() {
    let mut p = Pair { l: String::from("l"), r: String::from("r") };
    let x = side(&mut p, Side::Left);
    x.push('!');
    side(&mut p, Side::Right).push('?');
    println!("{} {}", p.l, p.r);
}
