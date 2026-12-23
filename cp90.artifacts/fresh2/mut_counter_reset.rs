#[derive(Debug)]
struct Counter {
    label: String,
    value: u32,
}

fn tick(counter: &mut Counter) -> bool {
    counter.value += 1;
    if counter.value == 3 {
        counter.value = 0;
        return true;
    }
    false
}

fn main() {
    let mut counter = Counter { label: String::from("laps"), value: 0 };
    let mut resets = 0;
    let shared = &mut counter;

    for _ in 0..7 {
        if tick(shared) {
            resets += 1;
        }
    }

    shared.label.push_str(" done");
    println!("{:?}, {} resets", counter, resets);
}
