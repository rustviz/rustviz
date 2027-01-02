#![allow(unused)]

struct Label(String, u32);
struct Envelope(Label, (String, String));

impl Label {
    fn stamp(&mut self) {
        self.1 += 1;
        self.0.push('!');
    }

    fn number(&self) -> u32 {
        self.1
    }
}

fn open(letter: Envelope) -> String {
    let address = letter.1 .0;
    println!("{} {}", letter.0 .0, letter.1 .1);
    address
}

fn write(mut letter: Envelope) {
    let street = &letter.1 .0;
    letter.0.stamp();
    println!("{street}");
}

fn relay(mut letter: Envelope) {
    let address = letter.1;
    letter.1 = address;
    let name = letter.0 .0;
    println!("{}", letter.0 .1);
}

fn change(letter: &mut Envelope, next: Label) {
    let old = &mut letter.1 .1;
    (*letter).0 = next;
    old.push('!');
}

fn together(pair: (String, String)) -> Label {
    Label(pair.0, 10)
}
