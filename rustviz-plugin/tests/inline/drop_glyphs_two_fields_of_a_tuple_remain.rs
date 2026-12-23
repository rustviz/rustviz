fn make() -> String { "fresh".to_owned() }
fn main() {
    let a = make();
    let b = make();
    let c = make();
    let n = [a, b, c].len();
    let x = make();
    let y = make();
    let z = make();
    let s = (y, x, z).1;
    println!("{s} {n}");
}
