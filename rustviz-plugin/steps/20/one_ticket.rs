#![allow(unused)]

struct Ticket(i32);

impl PartialEq for &Ticket {
    fn eq(&self, other: &Self) -> bool {
        assert!(std::ptr::eq(self, other));
        self.0 == other.0
    }
}

impl PartialEq<&mut Ticket> for &Ticket {
    fn eq(&self, other: &&mut Ticket) -> bool {
        self.0 == other.0
    }
}

impl PartialOrd for &Ticket {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        assert!(!std::ptr::eq(self, other));
        self.0.partial_cmp(&other.0)
    }
}

fn main() {
    let ticket = Ticket(42);
    let first = &ticket;
    let equal = first == first;
    let earlier = first < first;
}
