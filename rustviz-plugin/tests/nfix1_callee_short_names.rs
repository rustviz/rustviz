// nfix1: a closure passed to a call names the callee as written (D17),
// never its full path with generic parameters.
use std::collections::HashMap;
use std::thread;

fn apply<T, F: FnOnce() -> T>(f: F) -> T {
    f()
}

pub fn closures(mut map: HashMap<String, String>, k: String, s: String, t: String, u: String, w: String) -> usize {
    let v = map.entry(k).or_insert_with(move || s);
    let n = v.len();
    let h = thread::spawn(move || t.len());
    let b: Box<dyn FnOnce() -> String> = Box::new(move || u);
    let o: Option<String> = None;
    let x = o.unwrap_or_else(move || w);
    let y = apply::<usize, _>(move || x.len());
    n + h.join().unwrap() + b().len() + y
}
