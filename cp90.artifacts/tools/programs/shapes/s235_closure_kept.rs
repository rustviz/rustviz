fn running(numbers: Vec<i32>) -> i32 {
    let mut total = 0;
    let mut add = |number: i32| {
        if number > 0 {
            total += number;
        }
        total
    };
    for number in numbers {
        let now = add(number);
        println!("{now}");
    }
    total
}
