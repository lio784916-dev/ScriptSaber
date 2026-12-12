[
    (
        "adjust {} adjust {}",
        "adjust {}",
        "duplicate `adjust` block",
    ),
    (
        "adjust { length = 1 length = 2 }",
        "length = 2",
        "duplicate adjustment key",
    ),
    (
        "adjust { param.width = 1mm param.width = 2mm }",
        "param.width = 2mm",
        "duplicate adjustment key",
    ),
    ("adjust { depth = 1 }", "depth", "unknown adjustment key"),
    ("adjust { thickness = 0.49 }", "0.49", "range"),
    ("adjust { length = 2.01 }", "2.01", "range"),
    ("adjust { trailLength = 0 }", "0 }", "range"),
    ("adjust { trailOpacity = -0.1 }", "-0.1", "range"),
    ("adjust { trailOpacity = 2.1 }", "2.1", "range"),
    ("adjust { thickness = 1mm }", "1mm", "unitless"),
    ("adjust { length = 1 / 0 }", "/ 0", "division by zero"),
    ("adjust { showTrail = 1 }", "1 }", "true"),
    ("adjust { trailColor = #AABB }", "#AABB", "#RRGGBB"),
    (
        "adjust { trailColor = context.playerColor }",
        "context",
        "#RRGGBB",
    ),
    (
        "adjust { param.unknown = 1 }",
        "unknown",
        "unknown parameter",
    ),
    ("adjust { param.width = 1 }", "1 }", "requires a length"),
    ("adjust { param.width = 41mm }", "41mm", "range"),
    (
        "adjust { param.width = width }",
        "width }",
        "unknown number",
    ),
    (
        "adjust { length = (1)thickness = 1 }",
        "thickness",
        "expected whitespace",
    ),
]
