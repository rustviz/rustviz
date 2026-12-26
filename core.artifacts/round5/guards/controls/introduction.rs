fn number(n:i32) {
    match n {
        mut x if x < 0 => { x += 1; }
        _ => {}
    }
}
fn text(o:Option<String>) {
    match o {
        Some(mut w) if w.is_empty() => { w.clear(); }
        _ => {}
    }
}
fn many(o:Option<String>) {
    match o {
        Some(mut w)
            if w.is_empty()
            || w.starts_with('+') => {
                w.clear();
            }
        Some(v) => drop(v),
        _ => {}
    }
}
fn borrowed(o:Option<&mut String>) {
    match o {
        Some(s) if s.is_empty() => { s.clear(); }
        _ => {}
    }
}
fn pattern(o:Option<String>) {
    match o {
        Some(ref s) if s.len() > 1 => { let _ = s.len(); }
        _ => {}
    }
}
fn pair(o:Option<(String,String)>) {
    match o {
        Some((mut x, y)) if x.len() == y.len() => { x.push_str(&y); }
        _ => {}
    }
}
fn alternative(o:Result<String,String>) {
    match o {
        Ok(t) | Err(t) if t.is_empty() => drop(t),
        _ => {}
    }
}
fn unused(o:Option<String>, c:bool) {
    match o {
        Some(w) if c => drop(w),
        _ => {}
    }
}
