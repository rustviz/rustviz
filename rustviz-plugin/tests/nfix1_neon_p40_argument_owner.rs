// nfix1 (Neon red team F5, p40 as written): in `v[0].push_str(&copy)`,
// `copy` is passed to `push_str`; `v[0]` runs before `&copy` is made.
use std::collections::HashMap;

pub fn two_phase_collections(mut v: Vec<String>, extra: &str) -> (Vec<String>, usize) {
    if v.len() >= 2 {
        let copy = v[1].clone();
        v[0].push_str(&copy);
    }
    let mut map = HashMap::new();
    let k = String::from("key");
    map.insert(k.clone(), k);
    let mut buf = String::from("len=");
    buf.push_str(&format!("{}:{extra}", buf.len()));
    let n = map.len() + buf.len();
    (v, n)
}
