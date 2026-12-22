fn main() {
    let mut boxes = vec![None, Some(String::from("gold")), None];
    let mut found = String::from("nothing");
    while let Some(item) = boxes.pop() {
        match item {
            Some(prize) => {
                found = prize;
                break;
            }
            None => println!("empty box"),
        }
    }
    println!("found {found}, {} left", boxes.len());
}
