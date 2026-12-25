// Reading all of h puts one reference into the closure environment.
// Its two writes make that borrow exclusive. They have the same loan ID.
// "edit reborrows what h.left points to mutably."
// "edit reborrows what h.right points to mutably."
// h itself is fixed. Trying to read h before the call is rejected.
struct Both<'a> { left: &'a mut i32, right: &'a mut i32 }

fn main() {
    let (mut x, mut y) = (0, 0);
    let h = Both { left: &mut x, right: &mut y };
    let mut edit = || {
        std::hint::black_box(&h);
        *h.left += 1;
        *h.right += 2;
    };
    edit();
}
