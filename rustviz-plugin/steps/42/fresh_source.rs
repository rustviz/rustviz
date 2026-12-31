#![allow(unused)]

fn append(mut target: String, source: String) {
    target.push_str(
        & /* borrowed for this call */
            source.clone(),
    );
    let original = source;
    let longer = target;
}
