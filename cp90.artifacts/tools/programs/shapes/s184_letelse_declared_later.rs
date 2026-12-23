fn half(text: &str) -> i32 {
    let result;
    let Ok(number) = text.parse::<i32>() else {
        println!("{text} is not a number");
        return 0;
    };
    result = number / 2;
    println!("half is {result}");
    result
}
