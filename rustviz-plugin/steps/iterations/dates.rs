//! A sentence with a date promises a mark. Read both from the
//! picture alone. The page and its check once took the same wrong
//! row for the sentence, and neither could notice.
use super::*;
use crate::page;
use roxmltree::Document;

fn rows(text: &str) -> Vec<usize> {
    let Some((_, date)) = text.split_once(" ends on L") else {
        return vec![];
    };
    date.split(" or L")
        .map(|n| {
            let digits = n.find(|c: char| !c.is_ascii_digit()).unwrap_or(n.len());
            n[..digits].parse().unwrap()
        })
        .collect()
}

#[test]
fn a_date_names_the_row_of_its_mark() {
    assert_eq!(rows("This borrow of x ends on L9."), [9]);
    assert_eq!(rows("This borrow of x ends on L9 or L12."), [9, 12]);
    assert_eq!(rows("This borrow of x ends on L48 or earlier."), [48]);
    let examples = [
        "121/last_choice",
        "121/local_book",
        "121/move_before_a_loop",
        "121/results_in_a_loop",
        "122/new_assignments",
        "122/when_the_book_changed",
        "123/reading_the_test",
        "125/borrows_and_ends",
        "26/different_lines",
    ];
    let counts = side_by_side(&examples, |_, name| {
        let page = page::draw(name);
        let text = page["timeline_panel"].as_str().unwrap();
        let doc = Document::parse(text).unwrap();
        let marks: Vec<_> = doc
            .descendants()
            .filter_map(|m| {
                let key = (m.attribute("data-rv-body")?, m.attribute("data-rv-label")?);
                let row: usize = m.attribute("data-rv-line")?.parse().unwrap();
                let ways = m
                    .attribute("data-rv-ways")
                    .map_or(1, |w| u64::from_str_radix(w, 16).unwrap());
                Some((m, key, row, ways))
            })
            .collect();
        let mut dates = 0;
        for (m, key, line, ways) in &marks {
            let text = m.attribute("data-tooltip-text").unwrap_or("");
            for sentence in text.split(". ") {
                for row in rows(sentence) {
                    dates += 1;
                    assert!(
                        marks.iter().any(|(d, k, r, w)| {
                            let text = d.attribute("data-tooltip-text").unwrap_or("");
                            k == key
                                && *r == row
                                && w & ways != 0
                                && d.attribute("data-rv-kind") == Some("dot")
                                && (text.contains("ends here")
                                    || text.contains("goes out of scope"))
                        }),
                        "{name} L{line} {key:?}: no end on L{row} for {sentence:?}"
                    );
                }
            }
        }
        dates
    });
    assert!(
        counts.last().unwrap() > &0 && counts[counts.len() - 2] > 20,
        "{counts:?}"
    );
}
