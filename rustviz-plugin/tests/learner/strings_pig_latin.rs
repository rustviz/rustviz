fn pig_latin(word: &str) -> String {
    let Some(first) = word.chars().next() else {
        return String::new();
    };
    if "aeiou".contains(first) {
        format!("{word}hay")
    } else {
        let rest = &word[first.len_utf8()..];
        format!("{rest}{first}ay")
    }
}

fn main() {
    let phrase = String::from("first apple");
    let mut out = Vec::new();
    for word in phrase.split(' ') {
        out.push(pig_latin(word));
    }
    println!("{}", out.join(" "));
}
