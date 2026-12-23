struct Slot {
    card: Option<String>,
}

fn insert(slot: &mut Slot, card: String) -> Option<String> {
    if card.is_empty() {
        return None;
    }
    if slot.card.is_none() {
        slot.card = Some(card);
        return None;
    }
    slot.card.replace(card)
}
