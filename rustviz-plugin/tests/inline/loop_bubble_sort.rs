fn bubble_sort(values: &mut Vec<i32>) {
    let length = values.len();
    for round in 0..length {
        let mut swapped = false;
        for i in 1..length - round {
            if values[i - 1] > values[i] {
                values.swap(i - 1, i);
                swapped = true;
            }
        }
        if !swapped {
            break;
        }
    }
}

fn main() {
    let mut values = vec![5, 1, 4, 2, 8];
    println!("Before: {:?}", values);
    bubble_sort(&mut values);
    println!("After: {:?}", values);
}
