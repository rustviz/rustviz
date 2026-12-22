use std::thread;

fn main() {
    let mut numbers = vec![1, 2, 3, 4];
    let bonus = 10;
    let (left, right) = numbers.split_at_mut(2);
    thread::scope(|s| {
        s.spawn(|| left[0] += bonus);
        s.spawn(|| {
            for n in right.iter_mut() {
                *n *= bonus;
            }
        });
    });
    numbers.push(bonus);
    println!("{numbers:?}");
}
