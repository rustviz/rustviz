fn bubble_sort(numbers: &mut [i32]) {
    let mut swapped = true;
    while swapped {
        swapped = false;
        for i in 1..numbers.len() {
            if numbers[i - 1] > numbers[i] {
                numbers.swap(i - 1, i);
                swapped = true;
            }
        }
    }
}

fn is_sorted(numbers: &[i32]) -> bool {
    let mut previous = i32::MIN;
    for number in numbers {
        if *number < previous {
            return false;
        }
        previous = *number;
    }
    true
}

fn main() {
    let mut numbers = vec![5, 1, 4, 2];
    println!("sorted before: {}", is_sorted(&numbers));
    bubble_sort(&mut numbers);
    println!("sorted after: {}", is_sorted(&numbers));
    println!("{:?}", numbers);
}
