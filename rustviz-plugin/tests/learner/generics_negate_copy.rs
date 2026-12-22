use std::ops::{Mul, Neg, Sub};
#[derive(Debug, Clone, Copy, PartialEq)]
struct Money(i64);
impl Neg for Money {
    type Output = Money;
    fn neg(self) -> Money {
        Money(-self.0)
    }
}
impl Mul<i64> for Money {
    type Output = Money;
    fn mul(self, times: i64) -> Money {
        Money(self.0 * times)
    }
}
impl Sub for &Money {
    type Output = Money;
    fn sub(self, other: &Money) -> Money {
        Money(self.0 - other.0)
    }
}
fn main() {
    let price = Money(250);
    let paid = Money(1000);
    let change = &paid - &(price * 3);
    let debt = if change == Money(0) { change } else { -change };
    println!("{change:?} {debt:?}");
}
