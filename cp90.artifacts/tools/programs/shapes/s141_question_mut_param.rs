fn swap_ends(letters: &mut Vec<char>) -> Option<char> {
    let first = letters.first().copied()?;
    let last = letters.pop()?;
    letters.push(first);
    letters[0] = last;
    println!("{letters:?}");
    Some(last)
}
