fn edit(mut a:String,b:bool) {
    match a {
        ref mut x if {
            let ok = x.is_empty();
            ok && b
        } => {
            x.clear();
        }
        _ => (),
    }
}
fn checked_late(mut a:Option<String>,b:bool) {
    match a {
        Some(ref mut x) if {
            let ok = x.is_empty();
            if b {
                !ok
            } else {
                false
            }
        } => x.clear(),
        _ => (),
    }
}
fn unused(a:Option<String>, n:i32){
    match a {
        Some(x) if {
            let ok=n>2;
            ok
        } => drop(x),
        _=>(),
    }
}
fn avoid(mut a: String,b:bool){
    match a {
        ref mut x if {
            let _=x.is_empty();
            if b {
                return;
            }
            true
        } => x.clear(),
        _ => (),
    }
}
