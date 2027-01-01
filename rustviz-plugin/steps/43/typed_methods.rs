#![allow(unused)]

struct Card { id: u8 }

impl Card {
    fn id(self: &Self) -> &u8 { &self.id }
    fn change(self: &mut Card) {}
    fn set(&mut self) {}
}

trait Number { fn number(&self) -> u8; }

impl Number for Card {
    fn number(&self) -> u8 { 1 }
}
