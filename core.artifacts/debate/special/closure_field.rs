pub fn f(mut p: (String, String)) { let c = || p.0.len(); p.1.push('a'); c(); }
