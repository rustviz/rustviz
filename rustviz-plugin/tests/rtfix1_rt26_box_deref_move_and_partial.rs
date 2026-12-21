struct Pair {
    first: String,
    second: String,
}

fn main() {
    let boxed_pair = Box::new(Pair {
        first: String::from("one"),
        second: String::from("two"),
    });
    let a = boxed_pair.first;
    println!("a={}, rest={}", a, boxed_pair.second);

    let boxed_str = Box::new(String::from("solo"));
    let unboxed = *boxed_str;
    println!("{}", unboxed);
}
