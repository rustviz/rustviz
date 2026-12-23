use std::cell::Cell;
struct Reader<'a> { marker: &'a Cell<u8> }
fn main() {
    let marker = Cell::new(0);
    let r = Reader { marker: &marker };
    marker.set(1);
    let _ = r.marker.get();
}
