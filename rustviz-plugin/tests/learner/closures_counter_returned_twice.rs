fn make_counter(step: u32) -> impl FnMut() -> u32 {
    let mut count = 0;
    move || {
        count += step;
        count
    }
}

fn main() {
    let mut tick = make_counter(2);
    tick();
    let now = tick();
    println!("{now}");
    let mut other = make_counter(5);
    while other() < 12 {
        println!("again");
    }
    println!("{}", tick());
}
