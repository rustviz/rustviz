use std::ops::Add;
#[derive(Debug, Clone)]
struct Poly {
    terms: Vec<i32>,
}
impl Add<&Poly> for Poly {
    type Output = Poly;
    fn add(mut self, other: &Poly) -> Poly {
        for (i, t) in other.terms.iter().enumerate() {
            match self.terms.get_mut(i) {
                Some(mine) => *mine += t,
                None => self.terms.push(*t),
            }
        }
        self
    }
}
fn main() {
    let a = Poly { terms: vec![1, 2] };
    let b = Poly { terms: vec![3, 0, 4] };
    let sum = a.clone() + &b;
    let twice = sum + &b;
    println!("{a:?} {b:?} {twice:?}");
}
