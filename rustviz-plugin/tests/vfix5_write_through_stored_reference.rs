// vfix5 (ver13b NC4): a store through a reference that another place
// stores (`**r += 1` with `r` from `slot.as_mut()`) changes what the stored
// reference points to, never the place that stores it: `slot` keeps the
// same reference, `a` is written. Through `Option<&mut T>`, `&mut &mut T`,
// `&mut Box<&mut T>`, a struct's `&mut` field and a `Vec<&mut T>`. `main`
// is the rustc witness: each function prints the written value, and
// `option_slot` checks that slot's reference is unchanged.
struct H<'a> { f: &'a mut i32 }

pub fn option_slot() {
    let mut a = 1;
    let mut slot: Option<&mut i32> = Some(&mut a);
    let before = slot.as_deref().map(|p| p as *const i32);
    if let Some(r) = slot.as_mut() {
        **r += 1;
    }
    let after = slot.as_deref().map(|p| p as *const i32);
    println!("same reference in slot: {}", before == after);
    println!("a = {a}");
}

pub fn ref_to_ref() {
    let mut x = 1;
    let mut rx = &mut x;
    let rr = &mut rx;
    **rr = 5;
    println!("x = {x}");
}

pub fn box_of_ref() {
    let mut c = 1;
    let mut bx: Box<&mut i32> = Box::new(&mut c);
    let q = &mut bx;
    ***q += 1;
    drop(bx);
    println!("c = {c}");
}

pub fn struct_field() {
    let mut d = 1;
    let mut h = H { f: &mut d };
    let p = &mut h;
    *p.f += 1;
    println!("h.f = {}", h.f);
    println!("d = {d}");
}

pub fn vec_of_refs() {
    let mut e = 1;
    let mut g = 2;
    let mut refs: Vec<&mut i32> = vec![&mut e, &mut g];
    for w in refs.iter_mut() {
        **w += 10;
    }
    drop(refs);
    println!("e = {e}, g = {g}");
}

pub fn owned_box() {
    let mut own = Box::new(1);
    let k = &mut own;
    **k += 1;
    println!("own = {own}");
}

fn main() {
    option_slot();
    ref_to_ref();
    box_of_ref();
    struct_field();
    vec_of_refs();
    owned_box();
}
