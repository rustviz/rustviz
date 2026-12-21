fn main() {
    let choose = |long: bool| -> String {
        let short = String::from("hi");
        if !long {
            return short;
        }
        let full = String::from("hello");
        full
    };
    let s = choose(false);
    println!("{s}");
}
