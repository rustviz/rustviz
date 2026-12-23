pub fn f(a: bool, mut n: u8, m: u8) -> u8 {
    let mut r = &n;
    if a { let _k = *r; n = 1; } else { n = 2; }
    r = &m;
    *r
}

// Accepted. borrows.borrowck removes bw0 at bb1[2] and bb2[0].
// bb3[4] issues bw1 for m. bb3[9] reads through the new r.
