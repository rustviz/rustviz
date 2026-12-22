fn main() {
    let mut snack = Some(String::from("apple"));
    let hungry = 3;
    let mut eaten = Vec::new();
    for hour in 0..5 {
        if hour == hungry {
            if let Some(food) = snack.take() {
                eaten.push(food);
            }
        }
    }
    if snack.is_none() {
        snack = Some(String::from("bread"));
    }
    println!("{eaten:?} {snack:?}");
}
