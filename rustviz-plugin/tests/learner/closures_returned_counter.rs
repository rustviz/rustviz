fn counter(step: i32) -> impl FnMut() -> i32 {
    let mut total = 0;
    move || {
        total += step;
        total
    }
}

fn main() {
    let mut next = counter(5);
    while next() < 12 {
        println!("more");
    }
    println!("{}", next());
}
