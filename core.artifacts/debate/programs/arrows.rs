fn sink(_: u8, _: u8) {}
pub fn f(a: bool, b: bool, x: u8, y: u8) {
    if a { if b { sink(x, y); } }
}

// Accepted. NLL bb2[2] copies x (L3 col 24) into _8, bb2[4] copies y
// (col 27) into _9. bb2[5] calls sink(move _8, move _9) in that order.
