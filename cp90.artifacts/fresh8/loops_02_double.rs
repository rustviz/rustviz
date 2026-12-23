fn double_by_index(numbers: &mut Vec<i32>) {
    for i in 0..numbers.len() {
        numbers[i] *= 2;
    }
}

fn double_by_reference(numbers: &mut Vec<i32>) {
    for number in numbers.iter_mut() {
        *number *= 2;
    }
}

fn main() {
    let mut numbers = vec![1, 2, 3];
    double_by_index(&mut numbers);
    println!("{:?}", numbers);
    double_by_reference(&mut numbers);
    println!("{:?}", numbers);
}
