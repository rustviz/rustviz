fn twice(change: &impl Fn(i32) -> i32, start: i32) -> i32 {
    let once = change(start);
    change(once)
}

fn main() {
    let step = 5;
    let add_step = |n| n + step;
    let small = twice(&add_step, 1);
    let large = twice(&add_step, 100);
    if small < large {
        println!("{small} is less than {large}");
    }
    println!("{}", add_step(0));
}
