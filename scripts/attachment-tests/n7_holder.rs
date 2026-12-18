fn main() {
    let mut s = String::from("a");
    let m = &mut s;
    let mm = &m;
    println!("{}", mm);
}
