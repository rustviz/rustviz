trait Speak {
    fn say(&self) -> String;
}

struct Cat;
struct Cow;

impl Speak for Cat {
    fn say(&self) -> String {
        String::from("meow")
    }
}

impl Speak for Cow {
    fn say(&self) -> String {
        String::from("moo")
    }
}

fn main() {
    let (cat, cow) = (Cat, Cow);
    let loud = true;
    let speaker: &dyn Speak = if loud { &cow } else { &cat };
    println!("{}", speaker.say());
}
