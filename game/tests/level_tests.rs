use juokseva_johtaja_game::level::{Choice, Level, ObstacleData, QuestionCheckpoint};

#[test]
fn selects_embedded_episode_plans_and_rejects_unknown_ids() {
    assert_eq!(
        Level::for_episode("1-1-undisclosed").unwrap(),
        Level::default_episode_1()
    );
    let second = Level::for_episode("1-2-yhteinen-suunta").unwrap();
    assert_eq!(second.podcast_url, "/jaksot/yhteinen-suunta");
    assert!(second.track_length < Level::default_episode_1().track_length);
    assert!(second
        .obstacles
        .iter()
        .any(|obstacle| obstacle.scale != 1.0));
    assert!(Level::for_episode("missing")
        .unwrap_err()
        .contains("missing"));
}

#[test]
fn obstacle_plans_accept_positions_names_and_optional_scale() {
    let obstacle: ObstacleData =
        serde_json::from_str(r#"{"position":650,"name":"hurdle"}"#).unwrap();
    assert_eq!(obstacle.distance, 650.0);
    assert_eq!(obstacle.kind, "hurdle");
    assert_eq!(obstacle.dimensions(), (40.0, 45.0));

    let scaled: ObstacleData =
        serde_json::from_str(r#"{"position":650,"name":"hurdle","scale":1.5}"#).unwrap();
    assert_eq!(scaled.dimensions(), (60.0, 67.5));

    let legacy: ObstacleData =
        serde_json::from_str(r#"{"distance":650,"kind":"hurdle","width":35,"height":42}"#).unwrap();
    assert_eq!(legacy.dimensions(), (35.0, 42.0));
}

#[test]
fn obstacle_validation_rejects_invalid_geometry_and_names() {
    let level = Level::default_episode_1();
    for value in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        for field in ["scale", "width", "height"] {
            let mut invalid = level.clone();
            let obstacle = &mut invalid.obstacles[0];
            match field {
                "scale" => obstacle.scale = value,
                "width" => obstacle.width = value,
                _ => obstacle.height = value,
            }
            assert!(invalid.validate().unwrap_err().contains("positive finite"));
        }
    }
    let mut invalid = level.clone();
    invalid.obstacles[0].distance = f64::NAN;
    assert!(invalid
        .validate()
        .unwrap_err()
        .contains("out of track bounds"));
    invalid = level;
    invalid.obstacles[0].kind = "typo".into();
    assert!(invalid.validate().unwrap_err().contains("Unknown obstacle"));
}

#[test]
fn test_default_episode_1_loads_and_validates() {
    let level = Level::default_episode_1();
    assert_eq!(level.id, "1-1-undisclosed");
    assert!(level.track_length >= 1000.0);
    assert!(level.checkpoints.len() >= 3);
    assert!(level.obstacles.len() >= 2);
    assert!(level.pickups.len() >= 2);
    assert!(level.validate().is_ok());
}

#[test]
fn test_episode_template_validates() {
    let template_json = include_str!("../assets/levels/episode_template.json");
    let level = Level::from_json(template_json).expect("Template JSON must parse");
    assert!(level.validate().is_ok());
    assert_eq!(level.checkpoints[0].options.len(), 2);
    assert!(level.checkpoints[0].options.iter().any(|o| o.is_correct));
}

#[test]
fn test_level_validation_rejects_missing_correct_option() {
    let mut level = Level::default_episode_1();
    // Invalidate checkpoint options by setting all to false
    for opt in &mut level.checkpoints[0].options {
        opt.is_correct = false;
    }
    assert!(level.validate().is_err());
}

#[test]
fn test_level_validation_rejects_multiple_correct_options() {
    let mut level = Level::default_episode_1();
    for opt in &mut level.checkpoints[0].options {
        opt.is_correct = true;
    }
    assert!(level.validate().is_err());
}

#[test]
fn test_level_validation_rejects_out_of_bound_checkpoint() {
    let mut level = Level::default_episode_1();
    level.checkpoints.push(QuestionCheckpoint {
        id: "q_invalid".to_string(),
        distance: level.track_length + 500.0,
        question: "Out of bounds?".to_string(),
        options: vec![
            Choice {
                id: "A".to_string(),
                text: "Yes".to_string(),
                is_correct: true,
            },
            Choice {
                id: "B".to_string(),
                text: "No".to_string(),
                is_correct: false,
            },
        ],
        podcast_timestamp: None,
        explanation: None,
    });
    assert!(level.validate().is_err());
}
