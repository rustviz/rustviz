trait Unit {
    type Raw;
    const NAME: &'static str;
    fn raw(self) -> Self::Raw;
}
struct Grams(f64);
struct Label(String);
impl Unit for Grams {
    type Raw = f64;
    const NAME: &'static str = "g";
    fn raw(self) -> f64 {
        self.0
    }
}
impl Unit for Label {
    type Raw = String;
    const NAME: &'static str = "label";
    fn raw(self) -> String {
        self.0
    }
}
fn unpack<U: Unit>(unit: U) -> (U::Raw, &'static str) {
    (unit.raw(), U::NAME)
}
fn main() {
    let tea = Label(String::from("tea"));
    let (text, kind) = unpack(tea);
    let (weight, unit) = unpack(Grams(2.5));
    println!("{text} {kind} {weight} {unit}");
}
