struct Shelf {
    slots: Vec<String>,
}
fn write(s: &mut Shelf, i: usize, one: String, two: String) {
    s.slots[i] = one;
    {
        let mut s = Shelf { slots: vec![String::new()] };
        s.slots[0] = two;
    }
    s.slots[1] = String::new();
}
fn captured(s: &mut Shelf, value: String) {
    let change = || s.slots[0] = value;
    change();
}
fn shadow(mut v: Vec<String>, x: String, y: String) {
    v[0] = x;
    let mut v = vec![String::new()];
    v[0] = y;
}
