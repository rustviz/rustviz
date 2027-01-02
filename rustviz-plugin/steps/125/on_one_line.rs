fn make() -> String { String::new() }
fn take(x: String) {}

fn skip_the_rest(open: bool) { while open { if open { let a = make(); take(a); } else { continue; } } }

fn forever(open: bool) { loop { if open { let a = make(); take(a); } else { continue; } } }
