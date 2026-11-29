struct Pair {
    a: String,
    b: String,
}

fn main() {
    let b = Box::new(String::from("ab"));
    let p = Pair { a: *b, b: String::from("x") };
    loop {
        break;
    }


}
