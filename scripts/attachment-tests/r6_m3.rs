struct P { x: String, y: String, z: String }
fn main() {
    let p = P { x: String::new(), y: String::new(), z: String::new() };
    let x = p.x;
    let n = p.y.len();
    let y = p.y;
    println!("{x}{n}{y}{}", p.z);
}
