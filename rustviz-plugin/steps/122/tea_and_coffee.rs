fn longest<'a>(x: &'a str, y: &'a str) -> &'a str {
    if x.len() >= y.len() { x } else { y }
}

fn main() {
    let tea = String::from("tea");
    let coffee = String::from("coffee");
    let mint = String::from("mint");
    let juice = String::from("orange juice");
    let milk = String::from("milk");
    let water = String::from("sparkling water");
    let late = tea.len() > 3;
    let mut word = longest(&tea, &coffee);
    println!("{tea}");
    println!("{coffee}");
    println!("{word}");
    if late {
        println!("{tea} or {coffee}?");
    } else {
        println!("{coffee} or {tea}?");
    }
    println!("Longest so far: {word}");
    word = longest(word, &mint);
    println!("{mint}");
    println!("{word}");
    println!("{tea}");
    println!("{coffee}");
    println!("{mint} or {word}?");
    println!("Longest so far: {word}");
    word = longest(word, &juice);
    if late {
        println!("{milk}");
    } else {
        println!("{juice}");
    }
    println!("{tea}");
    println!("{coffee}");
    println!("{mint}");
    println!("{juice}");
    println!("Longest so far: {word}");
    word = longest(word, &milk);
    println!("{tea} or {milk}?");
    println!("{coffee} or {milk}?");
    println!("{mint} or {milk}?");
    println!("{juice} or {milk}?");
    println!("Longest so far: {word}");
    if late {
        println!("{water}");
    } else {
        println!("{milk} or {water}?");
    }
    word = longest(word, &water);
    println!("{tea}");
    println!("{coffee}");
    println!("{mint}");
    println!("{juice}");
    println!("{milk}");
    println!("{water}");
    println!("{tea} or {coffee}?");
    println!("{mint} or {juice}?");
    println!("{milk} or {water}?");
    println!("Longest name:");
    println!("{word}");
}
