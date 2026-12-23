fn make_counter(start: i32) -> impl FnMut() -> i32 {
    let mut current = start;
    move || {
        current += 1;
        current
    }
}

fn main() {
    let mut first = make_counter(0);
    let mut second = make_counter(100);

    println!("first: {}", first());
    println!("first: {}", first());
    println!("second: {}", second());

    let sum = first() + second();
    println!("sum: {}", sum);
}
