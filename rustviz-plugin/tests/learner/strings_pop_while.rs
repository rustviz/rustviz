fn main() {
    let mut number = String::from("4500");
    let mut zeros = 0;
    while let Some(digit) = number.pop() {
        if digit != '0' {
            number.push(digit);
            break;
        }
        zeros += 1;
    }
    println!("{number} {zeros}");
}
