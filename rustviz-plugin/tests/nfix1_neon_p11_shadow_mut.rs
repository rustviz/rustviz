// nfix1 (Neon red team F2, p11 as written): one column draws the arm's
// `let label` and the other arm's `let mut label`; its header names each
// declaration's mutability. rustc: without `mut` on line 11, E0596.
pub fn shadow_match(msg: Option<String>, fallback: String) -> usize {
    let label = String::from("outer");
    let chosen = match msg {
        Some(msg) => {
            let label = msg;
            label
        }
        None => {
            let mut label = fallback;
            label.push_str(&label.len().to_string());
            label
        }
    };
    chosen.len() + label.len()
}
