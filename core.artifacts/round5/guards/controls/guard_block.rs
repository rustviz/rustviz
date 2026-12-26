fn decisions(o:Option<String>) {
    match o {
        Some(mut w) if {
            let _n=w.len();
            let s=&w;
            s.len()==0
        } => w.clear(),
        Some(v) => drop(v),
        _ => {}
    }
}
fn copied(n:i32) {
    match n {
        mut x if {
            let a=x;
            let b=x;
            a+b==0
        } => { x+=1; }
        _ => {}
    }
}
fn alias(o:&Option<String>) {
    match o {
        Some(w) if {
            let n=w.len();
            n>0
        } => { let _w=w; }
        _ => {}
    }
}
fn borrow(mut o:Option<String>) {
    match o {
        Some(ref mut w) if {
            let n=w.len();
            n>0
        } => w.clear(),
        _ => {}
    }
}
fn early(o:Option<String>) {
    match o {
        Some(w) if {
            if w.is_empty() { return; }
            true
        } => drop(w),
        _ => {}
    }
}
fn both(o:Option<(String,String)>) {
    match o {
        Some((w,mut z)) if {
            let n=w.len();
            n<z.len()
        } => z.push_str(&w),
        _ => {}
    }
}
fn on_path(o:Result<String,String>) {
    match o {
        Ok(w) | Err(w) if {
            let n=w.len();
            n>0
        } => drop(w),
        _ => {}
    }
}
fn rechecked(o:Option<String>) {
    match o {
        Some(w) if w.is_empty() => drop(w),
        Some(w) if w.starts_with('a') => drop(w),
        _ => {}
    }
}
