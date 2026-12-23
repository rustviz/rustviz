struct Letter {
    to: String,
    text: String,
    stamps: u32,
}

fn main() {
    let to = String::from("Grandma");
    let text = String::from("See you on Sunday");
    let stamps = 2;

    let letter = Letter { to, text, stamps };
    println!("{} stamps were used", stamps);
    println!("Letter for {} with {} stamps", letter.to, letter.stamps);

    let text = letter.text;
    println!("It says: {}", text);
    println!("Addressed to {}", letter.to);
}
