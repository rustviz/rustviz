fn main() {
    let mut s = String::from("x");
    let mut i = 0;
    while i < 3 {
        let t = s;
        if i == 1 {
            println!("{}", t);
            return;
        }
        s = t + "y";
        i += 1;
    }
    println!("{}", s);
}
