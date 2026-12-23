struct Wrap { code: u8, text: String }
impl Drop for Wrap { fn drop(&mut self) {} }
fn inspect(w: Wrap) -> usize {
    match w {
        ref whole @ Wrap { code: 1..=5, ref text } => whole.code as usize + text.len(),
        other => other.text.len(),
    }
}
