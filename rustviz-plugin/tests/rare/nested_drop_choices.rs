pub fn nested() {
    let mut slot = Some(Some((String::new(), String::new())));
    while let Some(Some((x, _))) = slot.take() {
        drop(x);
    }
}

enum E { A((String,String)), B(String) }
fn named(f: Option<E>) {
    if let Some(E::A((a,_))) = f { drop(a); }
}
fn shared(f: Option<Option<(String,String)>>) {
    if let Some(Some((a,_))) = f { drop(a); }
}
fn generic<T>(f: Option<Option<(T,T)>>) {
    match f {
        Some(Some((a,_))) => drop(a),
        Some(None) => {}
        None => {}
    }
}
fn fallible(f: Result<Option<(String,String)>,String>) {
    if let Ok(Some((s, _))) = f { drop(s); }
}
fn inner_only(f: Option<Result<(String, String),String>>) {
    if let Some(Ok((s, _))) = f {drop(s);}
}
fn main() {}

fn overwrite(mut slot: Option<Option<(String,String)>>) {
    while let Some(Some((word, _))) = slot {
        drop(word);
        slot = None;
    }
}
fn guarded(mut slot: Option<Option<(String,String)>>, go: bool) {
    match slot {
        Some(Some((name, _))) if go => {
            drop(name);
            slot = None;
        }
        _ => {}
    }
    drop(slot);
}
fn carrying(f: Option<Option<(String,String)>>) {
    let Some(Some((first, _))) = f else {return};
    drop(first);
}
fn rebuilt(mut slot: Option<Option<(String,String)>>) {
    if let Some(Some((x, _))) = slot {drop(x);}
    slot = Some(None);
    drop(slot);
}

struct Bag { item: Option<(String, String)>, other: String }
fn field(f: Bag) {
    if let Some((name,_)) = f.item {drop(name);}
}
#[repr(u8)]
enum Code<T> { A(T) = 30, B(T) = 66, Blank = 71 }
fn coded(f: Option<Code<(String, String)>>) {
    if let Some(Code::B((word, _))) = f {drop(word);}
}
fn alias(mut slot: Option<Option<(String,String)>>, change: bool) {
    if change { *(&mut slot) = None; }
    if let Some(Some((word, _))) = slot { drop(word); }
}
fn assigned(mut s: Option<Option<(String, String)>>) {
    let Some(Some((one, _))) = s else {return;};
    drop(one);
    s = None;
    drop(s);
}
