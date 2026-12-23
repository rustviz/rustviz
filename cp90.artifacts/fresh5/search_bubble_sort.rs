fn bubble_sort(values: &mut Vec<i32>) {
    let n = values.len();
    for i in 0..n {
        let mut swapped = false;
        for j in 0..n - 1 - i {
            if values[j] > values[j + 1] {
                values.swap(j, j + 1);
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
