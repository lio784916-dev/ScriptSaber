[
    ("events.noteCut.elapsed < 1s", "cannot read event elapsed"),
    ("events.combo", "boolean"),
    ("saber.speed > 1m / 1s", "cannot read"),
    ("future.count > 0", "unknown frame"),
    ("prior.count > 0", "cannot read part events"),
    ("true && 0", "cannot combine"),
    ("events.combo % 0 == 0", "positive constant divisor"),
    (
        "events.combo % events.combo == 0",
        "positive constant divisor",
    ),
    ("1s % 1 == 0", "cannot combine"),
    ("0 < events.combo < 100", "cannot be chained"),
    ("true == events.combo > 0", "cannot be chained"),
    ("if false { 1s } else { 1m } == 0", "if branches"),
    ("if true { true } else { 1 > 2s }", "cannot combine"),
]
