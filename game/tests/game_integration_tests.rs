use juokseva_johtaja_game::game::{AudioCue, Game, GameState};
use juokseva_johtaja_game::level::Level;
use juokseva_johtaja_game::physics::{GROUND_Y, RUNNER_HEIGHT};

fn hit_box(game: &mut Game, index: usize) {
    game.distance = game.level.checkpoints[index].distance;
    game.input.right = false;
    game.input.left = false;
    game.player.y = GROUND_Y - RUNNER_HEIGHT;
    game.player.vy = 0.0;
    game.player.is_grounded = true;
    game.jump();
    for _ in 0..10 {
        game.update(0.02);
    }
}

#[test]
fn test_game_initialization_and_start() {
    let level = Level::default_episode_1();
    let mut game = Game::new(level);
    assert_eq!(game.state, GameState::Start);
    assert_eq!(game.distance, 0.0);
    assert_eq!(game.player.stamina, 100.0);

    game.start();
    assert_eq!(game.state, GameState::Running);
}

#[test]
fn test_runner_only_moves_with_arrow_keys() {
    let level = Level::default_episode_1();
    let mut game = Game::new(level);
    game.start();

    // With no input, distance does not change and runner stands idle
    game.update(0.5);
    assert_eq!(game.distance, 0.0);
    assert_eq!(game.player.animation_frame, 0);

    // With right arrow key pressed, distance increases
    game.input.right = true;
    game.update(0.5);
    assert!(game.distance > 0.0);

    // Releasing right key stops runner immediately
    let dist_after_run = game.distance;
    game.input.right = false;
    game.update(0.5);
    assert_eq!(game.distance, dist_after_run);
}

#[test]
fn test_player_jump_kinematics() {
    let level = Level::default_episode_1();
    let mut game = Game::new(level);
    game.start();

    assert!(game.player.is_grounded);
    game.jump();
    assert_eq!(game.last_audio_cue, AudioCue::Jump);
    assert!(!game.player.is_grounded);
    assert!(game.player.vy < 0.0); // Moving upwards

    // Simulate 0.2s of jump in air
    game.update(0.2);
    assert!(!game.player.is_grounded);

    // Simulate another 1.0s, runner should land back on ground
    for _ in 0..10 {
        game.update(0.1);
    }
    assert!(game.player.is_grounded);
    assert_eq!(game.player.vy, 0.0);
}

#[test]
fn test_pickup_collection() {
    let level = Level::default_episode_1();
    let mut game = Game::new(level);
    game.start();
    game.input.right = true;

    let initial_pickup_count = game.active_pickups.len();
    assert!(initial_pickup_count > 0);

    // Drain some stamina to test replenishment
    game.player.stamina = 50.0;

    // Simulate running past the first pickup
    let first_pickup_dist = game.active_pickups[0].distance;
    while game.distance < first_pickup_dist + 50.0 {
        game.update(0.05);
    }

    // Pickup should have been consumed
    assert!(game.active_pickups.len() < initial_pickup_count);
    assert!(game.player.stamina > 50.0);
    assert!(game.player.score > 0);
}

#[test]
fn question_opens_only_when_jumping_into_the_box_from_below() {
    let mut level = Level::default_episode_1();
    level.obstacles.clear();
    level.pickups.clear();
    let mut game = Game::new(level);
    game.start();
    let position = game.level.checkpoints[0].distance;
    game.distance = position - 100.0;
    game.input.right = true;
    for _ in 0..40 {
        game.update(0.05);
    }
    assert!(
        game.open_questions.is_empty(),
        "walking past does not open a question"
    );
    game.input.right = false;
    game.jump();
    for _ in 0..60 {
        game.update(0.02);
    }
    assert!(
        game.open_questions.is_empty(),
        "jumping away from the box does not open it"
    );
    game.distance = position;
    game.player.y = 200.0;
    game.player.vy = 100.0;
    game.player.is_grounded = false;
    for _ in 0..30 {
        game.update(0.02);
    }
    assert!(
        game.open_questions.is_empty(),
        "falling through the box does not open it"
    );
    hit_box(&mut game, 0);
    assert_eq!(game.open_questions.len(), 1);
    assert_eq!(game.open_questions[0].checkpoint_index, 0);
}

#[test]
fn open_questions_do_not_pause_running_jumping_or_feedback() {
    let mut game = Game::new(Level::default_episode_1());
    game.start();
    hit_box(&mut game, 0);
    let position = game.distance;
    game.input.right = true;
    for _ in 0..60 {
        game.update(0.05);
    }
    assert!(game.distance > position + 250.0);
    assert_eq!(game.open_questions.len(), 1);
    assert_eq!(game.level.checkpoints[0].distance, position);
    game.jump();
    assert!(game.player.vy < 0.0);
    assert!(!game.player.is_grounded);
    let stamina_before = game.player.stamina;
    assert!(!game.answer_quiz(0, "B"));
    assert_eq!(game.last_audio_cue, AudioCue::QuizWrong);
    assert!(game.player.stamina < stamina_before);
    let before = game.distance;
    for _ in 0..42 {
        game.update(0.05);
    }
    assert!((game.distance - before - game.player.speed * 2.1).abs() < 0.001);
    assert!(
        game.open_questions[0].feedback.is_none(),
        "wrong answers allow retry"
    );
    assert!(game.answer_quiz(0, "A"));
    let score = game.player.score;
    assert!(
        !game.answer_quiz(0, "A"),
        "feedback prevents repeat rewards"
    );
    assert_eq!(game.player.score, score);
    for _ in 0..42 {
        game.update(0.05);
    }
    assert!(game.open_questions.is_empty());
    assert!(game.active_checkpoints.iter().all(|(index, _)| *index != 0));
    assert_eq!(game.state, GameState::Running);
}

#[test]
fn multiple_questions_stay_at_their_boxes_and_can_be_revisited_independently() {
    let mut game = Game::new(Level::default_episode_1());
    game.start();
    hit_box(&mut game, 0);
    hit_box(&mut game, 0);
    assert_eq!(
        game.open_questions.len(),
        1,
        "hitting an open box does not duplicate its question"
    );
    hit_box(&mut game, 1);
    assert_eq!(game.open_questions.len(), 2);
    assert_eq!(game.nearby_question(), Some(1));
    game.input.left = true;
    for _ in 0..600 {
        game.update(0.1);
        if game.distance <= game.level.checkpoints[0].distance {
            break;
        }
    }
    game.input.left = false;
    assert_eq!(game.nearby_question(), Some(0));
    assert!(game.answer_quiz(0, "A"));
    game.update(2.1);
    assert_eq!(game.open_questions.len(), 1);
    assert_eq!(game.open_questions[0].checkpoint_index, 1);
}

#[test]
fn both_episodes_can_be_completed_by_hitting_and_answering_all_boxes() {
    for id in ["1-1-undisclosed", "1-2-yhteinen-suunta"] {
        let mut game = Game::new(Level::for_episode(id).unwrap());
        game.start();
        let mut answered = 0;
        for _ in 0..10000 {
            if game.state != GameState::Running {
                break;
            }
            game.input.right = true;
            if game.active_checkpoints.iter().any(|(_, checkpoint)| {
                let gap = checkpoint.distance - game.distance;
                (0.0..25.0).contains(&gap)
            }) {
                game.jump();
            }
            game.update(0.02);
            if let Some(index) = game.nearby_question() {
                let answer = game.level.checkpoints[index]
                    .options
                    .iter()
                    .find(|choice| choice.is_correct)
                    .unwrap()
                    .id
                    .clone();
                assert!(game.answer_quiz(index, &answer));
                answered += 1;
            }
        }
        assert_eq!(answered, game.level.checkpoints.len(), "{id}");
        assert!(
            matches!(game.state, GameState::Victory { .. }),
            "{id}: {:?}",
            game.state
        );
    }
}
