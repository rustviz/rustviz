fn main() {
    let s = String::from("a");
    let r = &s;
    if false {
        println!("{}", r);
    }
    let t = s;
    println!("{}", t);
}
