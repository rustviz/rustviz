fn main() {
    let a = String::from("a");
    let t = String::from("t");
    let mut x = &a;
    {
        let w = &t;
        x = w;
    }
    println!("{}", x);
    println!("{}", t);
}
