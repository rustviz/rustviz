// nfix1 (F4): a method's receiver is named as the call takes it, an element
// (`pair[0]`) or the Box's contents (`*boxed`), not the whole column.
pub fn windows_len(data: Vec<String>) -> usize {
    let mut sum = 0;
    for pair in data.windows(2) {
        sum += pair[0].len() + pair[1].len();
    }
    sum
}

pub fn owned_element(v: Vec<String>) -> usize {
    let n = v[0].len();
    n + v.len()
}

pub fn element_push(mut v: Vec<String>) -> Vec<String> {
    v[1].push('!');
    v
}

pub fn boxed_len(boxed: Box<String>) -> usize {
    boxed.len()
}
