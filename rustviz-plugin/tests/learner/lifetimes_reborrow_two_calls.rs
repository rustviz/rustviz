fn add_twice(list: &mut Vec<i32>, value: i32) {
    add(list, value);
    add(list, value);
}

fn add(list: &mut Vec<i32>, value: i32) {
    if list.contains(&value) {
        list.push(value * 2);
    } else {
        list.push(value);
    }
}

fn main() {
    let mut numbers = vec![1, 2];
    add_twice(&mut numbers, 3);
    let last = &numbers[numbers.len() - 1];
    println!("last is {last}");
    numbers.clear();
}
