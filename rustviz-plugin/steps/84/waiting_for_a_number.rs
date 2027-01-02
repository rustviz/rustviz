#![allow(unused)]
fn count(n: usize) -> usize { n }

fn a_number_before_a_drop(ready: bool, name: String) {
    let sizes = vec![if ready {
        let title = name.clone();
        title.len()
    } else {
        0
    }, name.len()];
    println!("{sizes:?}");
}

fn two_calls(ready: bool, mut word: String) {
    let counts = vec![
        count(if ready {
            let pen = &mut word;
            pen.push('!');
            pen.len()
        } else {
            word.len()
        }),
        word.len(),
    ];
    println!("{}", counts[0]);
}

fn keep_the_first(ready: bool, mut word: String) {
    let lengths = vec![
        if ready { word.len() } else { 2 },
        {
            word.clear();
            word.len()
        },
        2,
    ];
    println!("{lengths:?}");
}

fn a_reference_before_a_drop(ready: bool, a: String, b: String) {
    let titles = vec![if ready {
        let spare = String::new();
        &a
    } else {
        &b
    }, &b];
    println!("{}", titles[0]);
}

fn number_from_a_list(ready: bool, scores: Vec<usize>) {
    let more = vec![
        if ready { scores[0] } else { 0 },
        scores[0] + scores[0],
    ];
    println!("{more:?}");
}

fn repeated_number(ready: bool, word: String) {
    let sizes = vec![if ready {
        let note = word.clone();
        note.len()
    } else {
        word.len()
    }; 2];
    println!("{sizes:?}");
}

fn a_call_before_a_drop(ready: bool, text: String) {
    println!("{} {}", count(if ready {
        let extra = String::new();
        text.len()
    } else {
        0
    }), text.len());
}

fn a_temporary_before_a_number(word: String) {
    println!("{} {} {} {}", word.clone(), 1 + 2, word.clone(), word.len());
    println!("{}", word);
}

fn checking_the_same_sum(word: String) {
    assert_eq!(word.len() + 1, 1 + 2);
    assert_eq!(1 + 2, 1 + 2);
}

fn two_equal_places(scores: Vec<usize>) {
    println!("{} {} {}", scores[0], scores[0] + 1, scores[0]);
}

fn three_constants(ready: bool, scores: Vec<i32>) {
    let found = scores.contains(&(1 + 2))
        && (ready || scores.contains(&(1 + 2)));
    println!("{} {} {}", 1 + 2, found, 1 + 2);
}

fn two_slices(books: Vec<String>) {
    println!("{} {}", books[0].trim(), books[0].trim());
}

fn a_short_book(books: Vec<String>) {
    let lengths = vec![books[0].len(), books[0].len()];
    println!("{} {}", lengths[0], lengths[0] + 1);
}

fn two_copies(books: Vec<&String>) {
    let titles = vec![books[0], books[0]];
    drop(books);
    println!("{} {}", titles[0], titles[1]);
}

fn past_the_end(a: String, b: String) {
    let first;
    {
        let list = vec![&a, &b];
        first = list[0];
    }
    println!("{first}");
}
