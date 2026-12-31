use thor::{
    ai::{
        agents::Agent,
        prompt::{build, extract_memories, render_memories, MEMORY_HEADER},
    },
    models::agent_memories,
};

fn memory(id: i64, agent: &str, content: &str) -> agent_memories::Model {
    let at = "2026-01-02T03:04:05Z".parse().unwrap();
    agent_memories::Model {
        created_at: at,
        updated_at: at,
        id,
        agent: agent.to_string(),
        content: content.to_string(),
    }
}

#[test]
fn shared_prefix_is_identical_for_both_agents() {
    let memories = [memory(1, "trainer", "squat 1RM is 80 kg")];

    let trainer = build(Agent::Trainer, &memories, "hi");
    let nutritionist = build(Agent::Nutritionist, &memories, "hi");

    assert_eq!(trainer.messages[0], nutritionist.messages[0]);
    assert_eq!(
        trainer.messages[1].parts[0],
        nutritionist.messages[1].parts[0]
    );
    assert_ne!(
        trainer.messages[1].parts[1],
        nutritionist.messages[1].parts[1]
    );
}

#[test]
fn memory_is_append_only() {
    let first = memory(1, "trainer", "first");
    let second = memory(2, "nutritionist", "second");

    let one = render_memories(std::slice::from_ref(&first));
    let two = render_memories(&[first, second]);

    assert_eq!(render_memories(&[]), MEMORY_HEADER);
    assert_eq!(
        one,
        format!("{MEMORY_HEADER}\n- #1 2026-01-02 trainer: first")
    );
    assert!(two.starts_with(&one));
}

#[test]
fn request_is_last_and_not_cacheable() {
    let request = build(Agent::Trainer, &[], "  how do I start?  ");
    let parts: Vec<_> = request
        .messages
        .iter()
        .flat_map(|message| &message.parts)
        .collect();

    let (last, earlier) = parts.split_last().unwrap();
    assert!(last.text.ends_with("\n\nhow do I start?"));
    assert!(!last.cacheable);
    assert_eq!(earlier.len(), 3);
    assert!(earlier.iter().all(|part| part.cacheable));
}

#[test]
fn extract_memories_splits_notes_from_reply() {
    let (content, notes) = extract_memories(
        "Do 3 sets.\nREMEMBER: squat 1RM is 80 kg\n  REMEMBER:   prefers mornings  \nREMEMBER:\nDone.",
    );

    assert_eq!(content, "Do 3 sets.\nDone.");
    assert_eq!(notes, ["squat 1RM is 80 kg", "prefers mornings"]);
}
