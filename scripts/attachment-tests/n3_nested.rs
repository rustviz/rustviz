struct Inner { x: String, y: String }
struct Outer { i: Inner, z: String }
fn main() {
    let o = Outer { i: Inner { x: String::new(), y: String::new() }, z: String::new() };
    let x = o.i.x;
    println!("{}", o.z);
    let y = o.i.y;
    println!("{x}{y}");
}
