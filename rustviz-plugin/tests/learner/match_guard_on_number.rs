fn describe(score: Option<u32>) -> String {
    match score {
        Some(n) if n >= 90 => String::from("great"),
        Some(n) if n >= 50 => {
            let left = 90 - n;
            format!("{left} below great")
        }
        Some(_) => String::from("try again"),
        None => String::from("absent"),
    }
}
fn main() {
    let mut scores = vec![Some(95), Some(60), None];
    scores.push(Some(10));
    for s in scores {
        println!("{}", describe(s));
    }
}
