pub fn f(mut b: Box<(String, String)>) { let x = &mut b.0; let y = &mut b.1; x.push('a'); y.push('b'); }
