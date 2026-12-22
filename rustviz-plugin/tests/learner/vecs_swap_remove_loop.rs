fn main() {
    let mut numbers = vec![3, 8, 5, 10];
    let mut i = 0;
    while i < numbers.len() {
        if numbers[i] % 2 == 0 {
            let even = numbers.swap_remove(i);
            println!("removed {even}");
        } else {
            i += 1;
        }
    }
    numbers.sort();
    println!("{:?}", numbers);
}
