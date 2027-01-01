use thor::{
    ai::{
        agents::Agent,
        prompt::{
            build, extract_memories, render_check_ins, render_memories, CHECK_INS_HEADER,
            MEMORY_HEADER,
        },
    },
    models::{agent_memories, check_ins},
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

fn check_in() -> check_ins::Model {
    let at = "2027-01-01T03:04:05Z".parse().unwrap();
    check_ins::Model {
        created_at: at,
        updated_at: at,
        id: 1,
        recorded_on: "2027-01-01".parse().unwrap(),
        sex: "male".to_string(),
        born_on: "1990-06-15".parse().unwrap(),
        height_in: 70,
        weight_lb: 220.0,
        waist_in: Some(42.0),
        sleep_hours: 6.5,
        energy: 3,
        soreness: 2,
        hunger: 4,
        workouts_reported: 3,
        notes: Some("knees\nache".to_string()),
    }
}

#[test]
fn shared_prefix_is_identical_for_both_agents() {
    let check_ins = [check_in()];
    let memories = [memory(1, "trainer", "squat 1RM is 80 kg")];

    let trainer = build(Agent::Trainer, &check_ins, &memories, "hi");
    let nutritionist = build(Agent::Nutritionist, &check_ins, &memories, "hi");

    assert_eq!(trainer.messages[0], nutritionist.messages[0]);
    let trainer = &trainer.messages[1].parts;
    let nutritionist = &nutritionist.messages[1].parts;
    assert_eq!(trainer[0].text, render_check_ins(&check_ins));
    assert_eq!(trainer[1].text, render_memories(&memories));
    assert_eq!(trainer[..2], nutritionist[..2]);
    assert_ne!(trainer[2], nutritionist[2]);
}

#[test]
fn check_ins_are_append_only() {
    let first = check_in();
    let second = check_ins::Model {
        id: 2,
        recorded_on: "2027-01-08".parse().unwrap(),
        weight_lb: 216.4,
        waist_in: None,
        workouts_reported: 4,
        notes: None,
        ..check_in()
    };

    let one = render_check_ins(std::slice::from_ref(&first));
    let two = render_check_ins(&[first, second]);

    assert_eq!(render_check_ins(&[]), CHECK_INS_HEADER);
    assert_eq!(
        one,
        format!("{CHECK_INS_HEADER}\n- 2027-01-01: male, age 36, 5 ft 10 in, 220.0 lb, waist 42.0 in, sleep 6.5 h, energy 3/5, soreness 2/5, hunger 4/5, 3 workouts reported in the prior 7 days. Note: knees ache | BMI 31.6, waist-to-height 0.60, BMR 1934 kcal, TDEE 2659 kcal (activity x1.375), target 2128 kcal: protein 158 g, fat 59 g, carbs 241 g")
    );
    let added = two
        .strip_prefix(&one)
        .expect("the first line must not change");
    assert_eq!(added.matches('\n').count(), 1);
    for expected in [
        "216.4 lb (-3.6 lb vs previous, -3.6 lb since first), sleep",
        "| BMI 31.0, BMR",
        "target 2378 kcal: protein 158 g, fat 66 g, carbs 288 g",
    ] {
        assert!(added.contains(expected), "no {expected} in: {added}");
    }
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
    let request = build(Agent::Trainer, &[], &[], "  how do I start?  ");
    let parts: Vec<_> = request
        .messages
        .iter()
        .flat_map(|message| &message.parts)
        .collect();

    let (last, earlier) = parts.split_last().unwrap();
    assert!(last.text.ends_with("\n\nhow do I start?"));
    assert!(!last.cacheable);
    assert_eq!(earlier.len(), 4);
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
