fn sum_all(mut parts: Vec<String>) -> Result<i32, String> {
    let mut sum = 0;
    while let Some(part) = parts.pop() {
        match part.parse::<i32>() {
            Ok(number) => sum += number,
            Err(_) => return Err(part),
        }
    }
    Ok(sum)
}
fn main() {
    let parts = vec![String::from("4"), String::from("x")];
    println!("{:?}", sum_all(parts));
}
