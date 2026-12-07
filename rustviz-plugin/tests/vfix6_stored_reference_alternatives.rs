// vfix6: a store through a reference stored in another place, where that
// stored reference is one of several (`**w += 10` for each `w` of
// `refs.iter_mut()`, refs a `Vec<&mut i32>` of `&mut e` and `&mut g`):
// the stored reference points into e or g, not w, which points into refs.
// vfix5 said "e's value is modified through w when w points into it (w
// points into e's or g's value)". Also an assignment, an `Option<&mut T>`
// filled with either of two loans, and an array of references, whose
// store vfix5 also put on arr ("arr's value is modified through w").
// `main` is the rustc witness: arr holds the same references after the
// loop, and only the referents change.
pub fn vec_update() {
    let mut e = 1;
    let mut g = 2;
    let mut refs: Vec<&mut i32> = vec![&mut e, &mut g];
    for w in refs.iter_mut() {
        **w += 10;
    }
    drop(refs);
    println!("e = {e}, g = {g}");
}

pub fn vec_assign() {
    let mut h = 1;
    let mut j = 2;
    let mut list: Vec<&mut i32> = vec![&mut h, &mut j];
    for v in list.iter_mut() {
        **v = 7;
    }
    drop(list);
    println!("h = {h}, j = {j}");
}

pub fn option_either(c: bool) {
    let mut a = 1;
    let mut b = 2;
    let mut slot: Option<&mut i32> = if c { Some(&mut a) } else { Some(&mut b) };
    if let Some(r) = slot.as_mut() {
        **r += 1;
    }
    drop(slot);
    println!("a = {a}, b = {b}");
}

pub fn array_refs() {
    let mut x = 1;
    let mut y = 2;
    let mut arr = [&mut x, &mut y];
    let before: Vec<*const i32> = arr.iter().map(|p| &**p as *const i32).collect();
    for z in arr.iter_mut() {
        **z += 1;
    }
    let after: Vec<*const i32> = arr.iter().map(|p| &**p as *const i32).collect();
    println!("same references in arr: {}", before == after);
    println!("x = {x}, y = {y}");
}

pub fn array_plain() {
    let mut p = 1;
    let mut o = 2;
    let mut pair = [&mut p, &mut o];
    for i in pair.iter_mut() {
        **i += 1;
    }
    println!("p = {p}, o = {o}");
}

fn main() {
    vec_update();
    vec_assign();
    option_either(true);
    option_either(false);
    array_refs();
    array_plain();
}
