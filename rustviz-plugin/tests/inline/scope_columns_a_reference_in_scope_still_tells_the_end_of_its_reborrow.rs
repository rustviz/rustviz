fn main() {
    let mut t = String::from("t");
    let w = &mut t;
    let x = &mut *w;
    x.push('!');
    println!("{}", 1);
    w.push('?');
}
