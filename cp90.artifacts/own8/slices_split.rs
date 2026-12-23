fn sum(numbers: &[i32]) -> i32 {
    match numbers {
        [] => 0,
        [one] => *one,
        [first, rest @ ..] => first + sum(rest),
    }
}

fn double_ends(numbers: &mut [i32]) {
    if let [first, .., last] = numbers {
        *first *= 2;
        *last *= 2;
    }
}

fn largest_two(numbers: &[i32]) -> (i32, i32) {
    let mut a = i32::MIN;
    let mut b = i32::MIN;
    for &n in numbers {
        if n > a {
            b = a;
            a = n;
        } else if n > b {
            b = n;
        }
    }
    (a, b)
}

fn main() {
    let mut numbers = vec![3, 1, 4, 1, 5];
    double_ends(&mut numbers);
    let (left, right) = numbers.split_at(2);
    println!("{} {}", sum(left), sum(right));
    let half = &mut numbers[1..3];
    half.reverse();
    half[0] = 9;
    println!("{:?} {:?}", largest_two(&numbers), numbers);
}
