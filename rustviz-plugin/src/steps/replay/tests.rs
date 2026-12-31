use super::*;

// fn f(mut x: String) {
//     x;
// }
fn discarded() -> History {
    let token = Site {
        first: 2,
        last: 2,
        start: 26,
        end: 27,
    };
    let source = Place { slot: 0, token };
    History {
        events: vec![
            Event {
                row: 1,
                action: Enter { slot: 0 },
            },
            Event {
                row: 2,
                action: Read {
                    source,
                    receipt: 0,
                    mode: Mode::Move,
                },
            },
            Event {
                row: 2,
                action: Drop {
                    value: 1,
                    cause: Cause::Discard,
                },
            },
        ],
        gaps: vec![
            Gap {
                first: 2,
                last: 2,
                cut: 1,
                slots: vec![Answer {
                    state: State::Full(0),
                    read: true,
                    exclusive: true,
                    take: Some(false),
                    assign: true,
                }],
            },
            Gap {
                first: 3,
                last: 3,
                cut: 3,
                slots: vec![Answer {
                    state: State::Moved(1),
                    read: false,
                    exclusive: false,
                    take: Some(false),
                    assign: true,
                }],
            },
        ],
        exit: vec![State::Moved(1)],
    }
}

#[test]
fn the_whole_history_is_compared_including_negative_answers() {
    let observed = discarded();
    assert!(agree(&discarded(), &observed).is_ok());
    let changes: &[fn(&mut History)] = &[
        |h| h.events[1].row -= 1,
        |h| h.events[1].action = Enter { slot: 0 },
        |h| {
            h.events[2].action = Drop {
                value: 0,
                cause: Cause::Discard,
            }
        },
        |h| {
            h.events[2].action = Drop {
                value: 1,
                cause: Cause::Exit(0),
            }
        },
        |h| h.events.swap(1, 2),
        |h| {
            h.events.pop();
        },
        |h| h.gaps[0].cut += 1,
        |h| h.gaps[1].last += 1,
        |h| h.gaps[0].slots[0].take = Some(true),
        |h| h.gaps[1].slots[0].assign = false,
        |h| h.gaps[1].slots[0].read = true,
        |h| h.gaps[1].slots.clear(),
        |h| h.exit[0] = State::Empty,
    ];
    for (i, change) in changes.iter().enumerate() {
        let mut wrong = discarded();
        change(&mut wrong);
        assert!(
            matches!(agree(&wrong, &observed), Err(Error::Different { .. })),
            "change {i}"
        );
    }
}
