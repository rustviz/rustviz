fn main() {
    let f = String::from("x");
    let c = std::env::args().count() > 1;
    let tf = if c {
        String::new()
    } else if !c {
        println!("{}", f);
        f
    } else {
        String::new()
    };
    println!("{}", tf);
}
