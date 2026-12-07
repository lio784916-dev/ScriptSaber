use scriptsaber_app::authoring::{CommandAccess, Session, command_access};

#[test]
fn distinguishes_view_queries_from_updates_after_the_hand_selector() {
    let mut session = Session::from_example("etched-saber").unwrap();
    for (name, prefix, updates) in [
        ("tempo", "", &["faster", "slower", "bpm 90"][..]),
        ("events", "", &["clear", "replace []"][..]),
        ("pose", "left ", &["reset", "set false 0 0 0 0 0 0"][..]),
        ("pose", "right ", &["reset", "set true 0 0 0 0 0 0"][..]),
        ("speed", "left ", &["reset", "6"][..]),
        ("speed", "right ", &["reset", "6"][..]),
    ] {
        for arg in ["", "\tget ", " get\t"] {
            let args = format!("{prefix}{arg}");
            assert_eq!(command_access(name, &args), Some(CommandAccess::Read));
            let before = session.snapshot().unwrap();
            assert!(session.execute(name, &args, |_| Ok(())).unwrap());
            assert_eq!(session.snapshot().unwrap(), before);
        }
        for arg in updates {
            let args = format!("{prefix}{arg}");
            assert_eq!(command_access(name, &args), Some(CommandAccess::Update));
            assert!(session.execute(name, &args, |_| Ok(())).unwrap());
        }
    }
    assert_eq!(
        command_access("tempo", "get extra"),
        Some(CommandAccess::Update)
    );
    assert_eq!(
        command_access("speed", "left get extra"),
        Some(CommandAccess::Update)
    );
}

#[test]
fn keeps_observation_and_update_intent_distinct_for_other_commands() {
    for name in [
        "show",
        "status",
        "steps",
        "dump",
        "scene",
        "sample-preview",
        "ai-context",
    ] {
        assert_eq!(
            command_access(name, ""),
            Some(CommandAccess::Read),
            "{name}"
        );
    }
    for name in [
        "cursor",
        "step",
        "paste-commands",
        "paste-source",
        "example",
    ] {
        assert_eq!(
            command_access(name, ""),
            Some(CommandAccess::Update),
            "{name}"
        );
    }
    for name in ["save", "restore", "unknown-command"] {
        assert_eq!(command_access(name, ""), None, "{name}");
    }
}
