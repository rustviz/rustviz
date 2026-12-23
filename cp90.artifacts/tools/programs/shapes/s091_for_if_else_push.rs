fn main() {
    let numbers = vec![1, 2, 3, 4];
    let mut even = Vec::new();
    let mut odd = Vec::new();
    for number in numbers {
        if number % 2 == 0 {
            even.push(number);
        } else {
            odd.push(number);
        }
    }
    println!("{even:?} {odd:?}");
}
