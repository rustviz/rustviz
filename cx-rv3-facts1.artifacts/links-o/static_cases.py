"""The conditional text must survive both readers. A runtime prediction must fail both."""
from observe_case import Body, counts, pointer_targets, replace


def runtime_rejected(trial, old, new, cite=0):
    marks = trial.d.marks
    t = trial.claim[1][cite][0]
    original = marks[t]
    for style in range(2):
        words = list(original.words)
        assert old in words[style], (trial.d.name, trial.index, old, words)
        words[style] = words[style].replace(old, new)
        try:
            marks[t] = replace(original, words=words)
            b = trial.read()
            assert not b.reasons[trial.index], (trial.d.name, trial.index, "isolated", style)
            trial.d.departures = {}
            full = Body(trial.d, trial.raw, list(pointer_targets(trial.d)))
            full.prove()
            assert not full.reasons[trial.index], (trial.d.name, trial.index, "production", style)
            counts["runtime prediction in style " + str(style)] += 2
        finally:
            marks[t] = original
