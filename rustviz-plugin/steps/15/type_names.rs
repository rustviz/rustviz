#![allow(unused)]

mod m {
    pub struct X;
}

fn m() {
    struct X;

    fn both() {
        let a = X;
        let b = m::X;
        let pair = (a, Some(b));
        let borrow = &pair;
    }

    fn just_one(x: X) -> X {
        x
    }
}

fn outside(x: &m::X) {
    let y = x;
}

mod n { pub enum E { Yes } } fn n() { enum E { Yes }
    fn together() {
        let first = E::Yes;
        let second = n::E::Yes;
    }
}
