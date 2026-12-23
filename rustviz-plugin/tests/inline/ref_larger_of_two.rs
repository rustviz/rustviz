fn longer<'a>(first: &'a str, second: &'a str) -> &'a str {
    if first.len() >= second.len() {
        first
    } else {
        second
    }
}

fn main() {
    let river = String::from("Mississippi");
    let result;
    {
        let lake = String::from("Superior");
        let name = longer(&river, &lake);
        println!("Longer name: {}", name);
        result = name.len();
    }
    println!("It has {} letters, the river is {}", result, river);
}
