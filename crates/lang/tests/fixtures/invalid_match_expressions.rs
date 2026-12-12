[
    ("match none { none => 1 }", "requires all event kinds"),
    ("match 0 { _ => 1 }", "requires an event kind"),
    ("match none { noteCut => 1, _ => 1s }", "arms must return"),
    (
        "match none { none => 1, none => 0, _ => 1 }",
        "duplicate match pattern",
    ),
    (
        "match none { _ => 1, none => 0 }",
        "unreachable match pattern",
    ),
    ("events.none.elapsed", "unknown event kind"),
]
