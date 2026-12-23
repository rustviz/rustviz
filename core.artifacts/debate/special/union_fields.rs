#[repr(C)] pub union U { a: u32, b: u32 } pub fn f(mut u: U) { unsafe { let x = &mut u.a; let y = &mut u.b; *x = 1; *y = 2; } }
