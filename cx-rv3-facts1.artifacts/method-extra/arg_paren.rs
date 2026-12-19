struct Key(String);
fn main() {
    let mut v = Vec::new();
    let x = String::from("x");
    v.insert(0, (Key(x)));
    let y = String::from("y");
    (&mut v).insert(0, Key(y));
    let z = String::from("z");
    (v).insert(0, Key(z));
    let t = String::from("t");
    v.insert(0, {Key(t)});
    println!("{}",v.len());
}
