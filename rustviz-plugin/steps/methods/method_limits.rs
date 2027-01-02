struct Card(String);
struct View(&'static str);

impl Card {
    fn peek(&self) -> Option<&String> {
        Some(&self.0)
    }

    fn label(&self) -> View {
        View("note")
    }

    fn tied<'a>(&'a self, arg: &'a String) {}

    fn fixed(&self, arg: &'static str) {}

    fn send(self) {}

    fn size(&self) -> usize {
        self.0.len()
    }
}

trait Eat {
    fn eat(self);
}

impl Eat for &Card {
    fn eat(self) {}
}

fn first(card: Card) -> usize {
    card.size()
}

fn inside_option(card: Card) {
    let view = card.peek();
}

fn inside_struct(card: Card) {
    let label = card.label();
}

fn one_lifetime(card: Card, name: String) {
    card.tied(&name);
}

fn literal(card: Card) {
    card.fixed("note");
}

fn takes_card(card: Card) {
    card.send();
}

fn takes_pointer(card: Card) {
    card.eat();
}

fn conversion(s: String) -> bool {
    s.is_ascii()
}

fn returns_pointer(s: String) {
    let part = s.as_str();
}

fn last(mut s: String) {
    s.clear();
}
