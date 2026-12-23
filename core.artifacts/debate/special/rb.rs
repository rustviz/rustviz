fn fill(v: &mut Vec<i32>) { v.push(0); }
fn keep<T>(t: T) -> T { t }
pub fn f(v: &mut Vec<i32>) {
    #[cfg(call)] { fill(v); v.push(1); }
    #[cfg(explicit)] { let w = &mut *v; w.push(1); v.push(2); }
    #[cfg(overlap)] { let w = &mut *v; v.push(2); w.push(1); }
    #[cfg(plain_let)] { let w = v; w.push(1); v.push(2); }
    #[cfg(typed_let)] { let w: &mut Vec<i32> = v; w.push(1); v.push(2); }
    #[cfg(generic)] { keep(v).push(1); v.push(2); }
}

// rustc: call, explicit, typed_let accepted; overlap E0499; plain_let and generic E0382 at the later use of v.
