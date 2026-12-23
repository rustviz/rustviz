use std::{cell::Ref, rc::Rc};
pub fn lengths(pair: &Ref<'_, Rc<(String, String)>>, text: &Ref<'_, String>) -> usize {
    let a = pair.1.len();
    a + text.len()
}
