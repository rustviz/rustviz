#![allow(unused)]

type Text = String;

fn keep(x: Text) -> Text { x }

fn paths(r#type: Text) -> Text {
    let saved = (self::
        keep)((
            r#type
        ));
    <Text>::from(
        "a"
    )
}

fn adjusted() -> Text {
    <Text as From<&str>>::from("b")
}
