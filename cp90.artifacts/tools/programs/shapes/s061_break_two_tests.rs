fn main() {
    let numbers = [4, 8, 15, 16, 23, 42];
    let mut picked = Vec::new();
    for number in numbers {
        if number > 20 {
            break;
        }
        if picked.len() == 3 {
            break;
        }
        picked.push(number);
    }
    println!("{picked:?}");
}
