//! State machine edge cases: input handling, quiz outcomes, backward running, stamina and progress.

use juokseva_johtaja_game::audio::SoundManager;
use juokseva_johtaja_game::game::{AudioCue, Game, GameState, OpenQuestion};
use juokseva_johtaja_game::level::{
    Choice, HostEventData, Level, ObstacleData, QuestionCheckpoint,
};
use juokseva_johtaja_game::physics::{GROUND_Y, RUNNER_HEIGHT};

/// Episode 1 without checkpoints, obstacles, pickups or host events, for isolated physics tests.
fn empty_level() -> Level {
    let mut level = Level::default_episode_1();
    level.checkpoints.clear();
    level.obstacles.clear();
    level.pickups.clear();
    level.host_events.clear();
    level
}

fn running(level: Level) -> Game {
    let mut game = Game::new(level);
    game.start();
    game
}

#[test]
fn host_eases_behind_and_ahead_instead_of_teleporting_on_events() {
    let mut level = empty_level();
    level.host_events = vec![
        HostEventData {
            distance: 0.0,
            action: "sabotage".into(),
            dialogue: "Taakse".into(),
        },
        HostEventData {
            distance: 500.0,
            action: "help".into(),
            dialogue: "Eteen".into(),
        },
    ];
    let mut game = running(level);
    game.input.right = true;
    let dt = 1.0 / 60.0;
    let initial_offset = game.host.x_offset;
    game.update(dt);
    assert!(game.host.is_sabotaging);
    assert!(game.host.x_offset < initial_offset);
    assert!(game.host.x_offset > initial_offset - 3.0);
    for _ in 0..239 {
        let previous = game.host.x_offset;
        game.update(dt);
        assert!((game.host.x_offset - previous).abs() < 3.0);
    }
    assert!(game.host.x_offset < -30.0, "host gradually falls behind");

    game.distance = 500.0;
    let previous = game.host.x_offset;
    game.update(dt);
    assert!(game.host.is_helping);
    assert!(game.host.x_offset > previous);
    assert!(game.host.x_offset < previous + 3.0);
    for _ in 0..240 {
        let previous = game.host.x_offset;
        game.update(dt);
        assert!((game.host.x_offset - previous).abs() < 3.0);
    }
    assert!(game.host.x_offset > 60.0, "host gradually moves ahead");
}

#[test]
fn host_gap_varies_slowly_over_long_runs() {
    let mut game = running(empty_level());
    game.input.right = true;
    let mut min_gap = f64::INFINITY;
    let mut max_gap = f64::NEG_INFINITY;
    for frame in 0..(56 * 60) {
        let previous = game.host.x_offset;
        game.update(1.0 / 60.0);
        assert!((game.host.x_offset - previous).abs() < 1.0);
        assert!((50.0..90.0).contains(&game.host.x_offset));
        if frame >= 28 * 60 {
            min_gap = min_gap.min(game.host.x_offset);
            max_gap = max_gap.max(game.host.x_offset);
        }
    }
    assert!(max_gap - min_gap > 30.0, "gap should not remain fixed");
}

#[test]
fn idle_host_paces_in_the_center_without_advancing_the_guest_or_world() {
    let mut game = Game::new(empty_level());
    let initial_offset = game.host.x_offset;
    game.update(1.0);
    assert_eq!(game.host.x_offset, initial_offset, "still on title screen");
    game.start();
    let stamina = game.player.stamina;
    let pace_time = game.host.pace_time;
    let mut directions = [false; 2];
    let mut frames = [false; 2];
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    for frame in 0..(24 * 60) {
        let previous = game.host.x_offset;
        game.update(1.0 / 60.0);
        assert!((game.host.x_offset - previous).abs() <= 140.0 / 60.0 + 1e-10);
        directions[usize::from(game.host.facing_left)] = true;
        frames[game.host.animation_frame] = true;
        if frame > 12 * 60 {
            let x = game.player.x + game.host.x_offset;
            assert!((380.0..580.0).contains(&x), "paces near screen center");
            min_x = min_x.min(x);
            max_x = max_x.max(x);
        }
    }
    assert!(max_x - min_x > 100.0, "walks back and forth");
    assert_eq!(directions, [true, true]);
    assert_eq!(frames, [true, true]);
    assert_eq!(game.distance, 0.0);
    assert_eq!(game.player.score, 0);
    assert_eq!(game.player.stamina, stamina);
    assert_eq!(game.player.animation_frame, 0);
    assert_eq!(game.host.pace_time, pace_time);

    let offset = game.host.x_offset;
    game.input.right = true;
    game.update(1.0 / 60.0);
    assert!(
        (game.host.x_offset - offset).abs() < 4.0,
        "no teleport on resuming"
    );
    for _ in 0..600 {
        game.update(1.0 / 60.0);
    }
    assert!((50.0..90.0).contains(&game.host.x_offset));
    assert!(game.host.pace_time > pace_time);
}

#[test]
fn host_easing_is_consistent_across_frame_rates_and_backward_running() {
    let mut offsets = Vec::new();
    for fps in [30, 120] {
        let mut game = running(empty_level());
        game.distance = 5000.0;
        game.input.left = true;
        for _ in 0..(fps * 10) {
            game.update(1.0 / f64::from(fps));
        }
        assert!(
            game.host.x_offset > 80.0,
            "gap varies while moving backwards"
        );
        offsets.push(game.host.x_offset);
    }
    assert!((offsets[0] - offsets[1]).abs() < 0.1);
}

#[test]
fn scaled_obstacles_use_scaled_width_and_height_for_collisions() {
    for (distance, player_y) in [
        (60.0, GROUND_Y - RUNNER_HEIGHT),
        (0.0, GROUND_Y - RUNNER_HEIGHT - 50.0),
    ] {
        let mut level = empty_level();
        level.obstacles.push(ObstacleData {
            distance: 0.0,
            kind: "hurdle".into(),
            width: 40.0,
            height: 45.0,
            scale: 1.0,
            image: None,
        });
        for scale in [1.0, 2.0] {
            level.obstacles[0].scale = scale;
            let mut game = running(level.clone());
            game.distance = distance;
            game.player.y = player_y;
            game.update(0.0);
            assert_eq!(game.last_audio_cue == AudioCue::ObstacleHit, scale == 2.0);
        }
    }
}

#[test]
fn set_input_jumps_only_while_running() {
    let mut game = Game::new(empty_level());
    game.set_input(false, false, true);
    assert!(game.player.is_grounded, "no jump before the run starts");
    assert!(game.input.up);

    game.start();
    game.set_input(true, false, true);
    assert!(!game.player.is_grounded);
    assert_eq!(game.last_audio_cue, AudioCue::Jump);
    assert!(game.input.right);
    assert!(!game.input.left);
}

#[test]
fn keyboard_answers_target_only_nearby_open_questions() {
    let mut game = running(Level::default_episode_1());
    assert!(game.nearby_question().is_none());
    game.open_questions.push(OpenQuestion {
        checkpoint_index: 0,
        feedback: None,
    });
    assert!(game.nearby_question().is_none(), "question is too far away");
    game.distance = game.level.checkpoints[0].distance;
    assert_eq!(game.nearby_question(), Some(0));
}

#[test]
fn quiz_uses_default_explanations() {
    let mut level = Level::default_episode_1();
    for checkpoint in &mut level.checkpoints {
        checkpoint.explanation = None;
    }
    let correct_id = level.checkpoints[0]
        .options
        .iter()
        .find(|o| o.is_correct)
        .unwrap()
        .id
        .clone();
    let wrong_id = level.checkpoints[0]
        .options
        .iter()
        .find(|o| !o.is_correct)
        .unwrap()
        .id
        .clone();

    let mut game = running(level.clone());
    game.open_questions.push(OpenQuestion {
        checkpoint_index: 0,
        feedback: None,
    });
    assert!(game.answer_quiz(0, &correct_id));
    assert!(game.open_questions[0]
        .feedback
        .as_ref()
        .unwrap()
        .explanation
        .starts_with("Oikein"));

    let mut game = running(level);
    game.open_questions.push(OpenQuestion {
        checkpoint_index: 0,
        feedback: None,
    });
    assert!(!game.answer_quiz(0, &wrong_id));
    assert!(game.open_questions[0]
        .feedback
        .as_ref()
        .unwrap()
        .explanation
        .starts_with("Väärin"));
}

#[test]
fn answers_are_ignored_outside_a_valid_quiz() {
    let mut game = Game::new(Level::default_episode_1());
    assert!(!game.answer_quiz(0, "A"), "not running");
    game.start();
    assert!(!game.answer_quiz(0, "A"), "box has not been hit");
    game.open_questions.push(OpenQuestion {
        checkpoint_index: 999,
        feedback: None,
    });
    assert!(!game.answer_quiz(999, "A"), "checkpoint does not exist");
    game.open_questions[0].checkpoint_index = 0;
    assert!(!game.answer_quiz(0, "missing"), "option does not exist");
    assert!(game.open_questions[0].feedback.is_none());
}

#[test]
fn wrong_answer_without_stamina_ends_the_game() {
    let mut game = running(Level::default_episode_1());
    game.player.stamina = 10.0;
    game.open_questions.push(OpenQuestion {
        checkpoint_index: 0,
        feedback: None,
    });
    game.answer_quiz(0, "B");
    game.update(0.2);
    assert!(matches!(game.state, GameState::GameOver { .. }));
    assert_eq!(game.last_audio_cue, AudioCue::GameOver);
}

#[test]
fn finished_and_waiting_states_do_not_advance() {
    let mut game = Game::new(empty_level());
    game.input.right = true;
    game.update(1.0);
    assert_eq!(game.distance, 0.0, "start screen waits for input");

    for state in [
        GameState::Victory {
            score: 1,
            time_seconds: 2.0,
        },
        GameState::GameOver { reason: "x".into() },
    ] {
        game.state = state;
        game.update(1.0);
        assert_eq!(game.distance, 0.0);
    }
}

#[test]
fn running_forward_and_backward_animates_and_drains_stamina() {
    let mut game = running(empty_level());
    game.input.right = true;
    game.update(0.25);
    assert_eq!(game.player.animation_frame, 1);
    assert_eq!(game.host.animation_frame, 1);
    let forward_distance = game.distance;

    game.input.right = false;
    game.input.left = true;
    let stamina_before = game.player.stamina;
    game.update(0.25);
    assert!(game.distance < forward_distance);
    assert!(game.player.stamina < stamina_before);
    assert_eq!(game.player.animation_frame, 0);
    assert_eq!(game.host.animation_frame, 0);

    game.update(10.0);
    assert_eq!(game.distance, 0.0, "cannot run behind the start line");
}

#[test]
fn running_out_of_stamina_ends_the_game() {
    let mut game = running(empty_level());
    game.player.stamina = 0.01;
    game.input.right = true;
    game.update(1.0);
    assert!(matches!(game.state, GameState::GameOver { .. }));
    assert_eq!(game.last_audio_cue, AudioCue::GameOver);
}

#[test]
fn progress_is_a_clamped_percentage() {
    let mut game = Game::new(empty_level());
    assert_eq!(game.progress_percent(), 0.0);
    game.distance = game.level.track_length / 2.0;
    assert_eq!(game.progress_percent(), 50.0);
    game.distance = game.level.track_length * 3.0;
    assert_eq!(game.progress_percent(), 100.0);
    game.level.track_length = 0.0;
    assert_eq!(game.progress_percent(), 0.0);
}

#[test]
fn validation_rejects_broken_levels() {
    let mut level = empty_level();
    level.track_length = 0.0;
    assert_eq!(
        level.validate().unwrap_err(),
        "track_length must be positive"
    );

    let mut level = empty_level();
    level.checkpoints.push(QuestionCheckpoint {
        id: "solo".into(),
        distance: 10.0,
        question: "?".into(),
        options: vec![Choice {
            id: "A".into(),
            text: "a".into(),
            is_correct: true,
        }],
        podcast_timestamp: None,
        explanation: None,
    });
    assert!(level.validate().unwrap_err().contains("fewer than"));

    let mut level = empty_level();
    level.obstacles.push(ObstacleData {
        distance: level.track_length + 1.0,
        kind: "hurdle".into(),
        width: 10.0,
        height: 10.0,
        scale: 1.0,
        image: None,
    });
    assert!(level
        .validate()
        .unwrap_err()
        .contains("out of track bounds"));
}

#[test]
fn sound_effects_are_safe_to_call_without_web_audio() {
    let mut sounds = SoundManager::default();
    assert!(!sounds.muted);
    sounds.muted = true;
    sounds.play_jump();
    sounds.play_pickup();
    sounds.play_quiz_correct();
    sounds.play_quiz_wrong();
    sounds.play_obstacle_hit();
    sounds.play_victory();
    sounds.play_game_over();
    assert!(SoundManager::new().muted == false);
}
