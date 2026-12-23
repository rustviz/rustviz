fn main() {
    let mut count = 0;
    let mut increment = || {
        count += 1;
        println!("count is now {}", count);
    };

    increment();
    increment();
    increment();

    println!("final count: {}", count);
    count = 0;
    println!("after the reset: {}", count);
}
