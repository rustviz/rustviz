fn main() {
    let words = vec![String::from("sun"), String::from("moon")];
    let longest = {
        let first = &words[0];
        let second = &words[1];
        if first.len() > second.len() { first } else { second }
    };
    let size = {
        let copy = longest.clone();
        copy.len()
    };
    println!("{longest}: {size}");
    let words = {
        let mut words = words;
        words.push(String::from("star"));
        words
    };
    println!("{}", words.len());
}
