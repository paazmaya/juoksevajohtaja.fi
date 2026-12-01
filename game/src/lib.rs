//! WebAssembly browser entry point, DOM event listeners, and main animation loop for Juokseva Johtaja.

pub mod audio;
pub mod canvas;
pub mod game;
pub mod level;
pub mod physics;
pub mod render;

#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;
#[cfg(target_arch = "wasm32")]
use std::rc::Rc;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;

#[cfg(target_arch = "wasm32")]
use crate::audio::SoundManager;
#[cfg(target_arch = "wasm32")]
use crate::game::{AudioCue, Game, GameState, DEFAULT_PLAYER_START_X};
#[cfg(target_arch = "wasm32")]
use crate::level::Level;
#[cfg(target_arch = "wasm32")]
use crate::render::Renderer;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(module = "/src/motion.js")]
extern "C" {
    #[wasm_bindgen(catch, js_name = bindMotionControls)]
    fn bind_motion_controls(on_input: &js_sys::Function) -> Result<(), JsValue>;
}

/// Milliseconds in one second for performance timestamp conversions.
pub const MILLISECONDS_PER_SECOND: f64 = 1000.0;

/// Minimum delta time per animation frame in seconds (avoids zero or negative dt).
pub const MIN_FRAME_DELTA_SECONDS: f64 = 0.001;

/// Maximum delta time clamped per animation frame in seconds (prevents physics explosion after tab switch).
pub const MAX_FRAME_DELTA_SECONDS: f64 = 0.1;

/// WebAssembly entry point initializing canvas context, game loops, and keyboard/touch event handlers.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn start_game() -> Result<(), JsValue> {
    let window = web_sys::window().expect("global window does not exist");
    let document = window.document().expect("document does not exist");

    let canvas = document
        .get_element_by_id("game-canvas")
        .expect("element #game-canvas not found")
        .dyn_into::<web_sys::HtmlCanvasElement>()?;

    let ctx = canvas
        .get_context("2d")?
        .expect("2d context not found")
        .dyn_into::<web_sys::CanvasRenderingContext2d>()?;

    let width = canvas.width() as f64;
    let height = canvas.height() as f64;

    let params = web_sys::UrlSearchParams::new_with_str(&window.location().search()?)?;
    let level_id = params
        .get("level")
        .unwrap_or_else(|| "1-1-undisclosed".into());
    let level = Level::for_episode(&level_id).map_err(|error| {
        if let Some(loader) = document.get_element_by_id("game-loader") {
            loader.set_text_content(Some(&format!("Pelin lataus epäonnistui: {error}")));
        }
        JsValue::from_str(&error)
    })?;
    document.set_title(&format!("{} | Juokseva Johtaja", level.title));
    let renderer = Renderer::new(width, height, Some(&level));
    let game = Rc::new(RefCell::new(Game::new(level)));
    let sound = Rc::new(RefCell::new(SoundManager::new()));

    let motion_game = game.clone();
    let motion_input = Closure::<dyn FnMut(i32, bool)>::new(move |direction, jump| {
        let mut game = motion_game.borrow_mut();
        if direction != 0 || jump {
            game.start();
        }
        game.set_input(direction > 0, direction < 0, jump);
    });
    bind_motion_controls(motion_input.as_ref().unchecked_ref())?;
    motion_input.forget();

    // Synchronize DOM UI overlay elements if present (for Playwright testing and accessibility)
    fn update_dom_status(doc: &web_sys::Document, g: &Game, width: f64) {
        if let Some(el) = doc.get_element_by_id("game-state-label") {
            let label = match &g.state {
                GameState::Start => "START",
                GameState::Running => "RUNNING",
                GameState::Victory { .. } => "VICTORY",
                GameState::GameOver { .. } => "GAMEOVER",
            };
            el.set_text_content(Some(label));
        }
        if let Some(el) = doc.get_element_by_id("score-value") {
            el.set_text_content(Some(&g.player.score.to_string()));
        }
        if let Some(el) = doc.get_element_by_id("distance-value") {
            el.set_text_content(Some(&format!("{:.0}", g.distance)));
        }
        if let Some(layer) = doc.get_element_by_id("quiz-interactive-layer") {
            if g.state == GameState::Running && !g.open_questions.is_empty() {
                let _ = layer.class_list().remove_1("hidden");
            } else {
                let _ = layer.class_list().add_1("hidden");
            }
        }
        for (index, checkpoint) in g.level.checkpoints.iter().enumerate() {
            let question = g
                .open_questions
                .iter()
                .find(|q| q.checkpoint_index == index);
            if let Some(layer) = doc.get_element_by_id(&format!("quiz-{index}")) {
                if question.is_some() {
                    let _ = layer.class_list().remove_1("hidden");
                    let offset =
                        checkpoint.distance - g.distance + g.player.x - DEFAULT_PLAYER_START_X;
                    let _ = layer.set_attribute(
                        "style",
                        &format!("transform: translateX({}%);", offset / width * 100.0),
                    );
                } else {
                    let _ = layer.class_list().add_1("hidden");
                }
            }
            if let Some(feedback_el) = doc.get_element_by_id(&format!("quiz-feedback-{index}")) {
                let text = question.and_then(|q| q.feedback.as_ref()).map(|feedback| {
                    let prefix = if feedback.is_correct {
                        "Oikein!"
                    } else {
                        "Väärin!"
                    };
                    format!("{prefix} {}", feedback.explanation)
                });
                feedback_el.set_text_content(text.as_deref());
            }
            for choice in ["a", "b"] {
                if let Some(button) = doc.get_element_by_id(&format!("btn-choice-{index}-{choice}"))
                {
                    if question.is_some_and(|q| q.feedback.is_some()) {
                        let _ = button.set_attribute("disabled", "");
                    } else {
                        let _ = button.remove_attribute("disabled");
                    }
                }
            }
        }
    }

    // Keyboard controls: keydown
    {
        let game_clone = game.clone();
        let doc_clone = document.clone();
        let keydown_closure = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(
            move |event: web_sys::KeyboardEvent| {
                let key = event.key();
                let mut g = game_clone.borrow_mut();
                match key.as_str() {
                    "ArrowRight" | "d" | "D" => {
                        if g.state == GameState::Start {
                            g.start();
                        }
                        g.input.right = true;
                        event.prevent_default();
                    }
                    "ArrowLeft" | "a" | "A" => {
                        g.input.left = true;
                        event.prevent_default();
                    }
                    " " | "ArrowUp" | "w" | "W" => {
                        if g.state == GameState::Start {
                            g.start();
                        } else if g.state == GameState::Running {
                            g.jump();
                        }
                        g.input.up = true;
                        event.prevent_default();
                    }
                    "1" => {
                        if let Some(index) = g.nearby_question() {
                            g.answer_quiz(index, "A");
                        }
                    }
                    "2" => {
                        if let Some(index) = g.nearby_question() {
                            g.answer_quiz(index, "B");
                        }
                    }
                    "r" | "R" => {
                        if matches!(
                            g.state,
                            GameState::GameOver { .. } | GameState::Victory { .. }
                        ) {
                            let level = g.level.clone();
                            *g = Game::new(level);
                            g.start();
                        }
                    }
                    "Escape" => {
                        if let Some(modal) = doc_clone.get_element_by_id("about-overlay") {
                            let _ = modal.class_list().add_1("hidden");
                        }
                    }
                    _ => {}
                }
                update_dom_status(&doc_clone, &g, width);
            },
        );
        window.add_event_listener_with_callback(
            "keydown",
            keydown_closure.as_ref().unchecked_ref(),
        )?;
        keydown_closure.forget();
    }

    // Keyboard controls: keyup
    {
        let game_clone = game.clone();
        let keyup_closure = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(
            move |event: web_sys::KeyboardEvent| {
                let key = event.key();
                let mut g = game_clone.borrow_mut();
                match key.as_str() {
                    "ArrowRight" | "d" | "D" => {
                        g.input.right = false;
                    }
                    "ArrowLeft" | "a" | "A" => {
                        g.input.left = false;
                    }
                    " " | "ArrowUp" | "w" | "W" => {
                        g.input.up = false;
                    }
                    _ => {}
                }
            },
        );
        window.add_event_listener_with_callback("keyup", keyup_closure.as_ref().unchecked_ref())?;
        keyup_closure.forget();
    }

    // Window blur: reset input to prevent stuck keys
    {
        let game_clone = game.clone();
        let blur_closure = Closure::<dyn FnMut()>::new(move || {
            let mut g = game_clone.borrow_mut();
            g.input.right = false;
            g.input.left = false;
            g.input.up = false;
        });
        window.add_event_listener_with_callback("blur", blur_closure.as_ref().unchecked_ref())?;
        blur_closure.forget();
    }

    // Canvas click
    {
        let game_clone = game.clone();
        let doc_clone = document.clone();
        let click_closure =
            Closure::<dyn FnMut(web_sys::MouseEvent)>::new(move |_event: web_sys::MouseEvent| {
                let mut g = game_clone.borrow_mut();

                if g.state == GameState::Start {
                    g.start();
                } else if g.state == GameState::Running {
                    g.jump();
                } else if matches!(
                    g.state,
                    GameState::GameOver { .. } | GameState::Victory { .. }
                ) {
                    let level = g.level.clone();
                    *g = Game::new(level);
                    g.start();
                }
                update_dom_status(&doc_clone, &g, width);
            });
        canvas.add_event_listener_with_callback("click", click_closure.as_ref().unchecked_ref())?;
        click_closure.forget();
    }

    // Bind DOM quiz buttons
    {
        let game_clone = game.clone();
        let doc_clone = document.clone();
        let quiz_layer = document
            .get_element_by_id("quiz-interactive-layer")
            .expect("quiz layer exists");
        for (index, checkpoint) in game.borrow().level.checkpoints.iter().enumerate() {
            let layer = document.create_element("div")?;
            layer.set_id(&format!("quiz-{index}"));
            layer.set_class_name("quiz-checkpoint hidden");
            layer.set_attribute("role", "group")?;
            layer.set_attribute("aria-labelledby", &format!("quiz-question-{index}"))?;
            let question = document.create_element("div")?;
            question.set_id(&format!("quiz-question-{index}"));
            question.set_class_name("sr-only");
            question.set_text_content(Some(&checkpoint.question));
            layer.append_child(&question)?;
            for (choice, option) in ["a", "b"].iter().zip(&checkpoint.options) {
                let button = document.create_element("button")?;
                button.set_id(&format!("btn-choice-{index}-{choice}"));
                button.set_class_name(&format!("in-game-choice-btn choice-{choice}"));
                button.set_text_content(Some(&option.text));
                let g = game_clone.clone();
                let d = doc_clone.clone();
                let option_id = option.id.clone();
                let cb = Closure::<dyn FnMut()>::new(move || {
                    let mut gm = g.borrow_mut();
                    gm.answer_quiz(index, &option_id);
                    update_dom_status(&d, &gm, width);
                });
                button.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
                cb.forget();
                layer.append_child(&button)?;
            }
            let feedback = document.create_element("div")?;
            feedback.set_id(&format!("quiz-feedback-{index}"));
            feedback.set_class_name("sr-only");
            feedback.set_attribute("aria-live", "polite")?;
            layer.append_child(&feedback)?;
            quiz_layer.append_child(&layer)?;
        }

        // About / Instructions modal toggle
        if let Some(btn_inst) = document.get_element_by_id("btn-instructions") {
            let d = doc_clone.clone();
            let cb = Closure::<dyn FnMut()>::new(move || {
                if let Some(modal) = d.get_element_by_id("about-overlay") {
                    let _ = modal.class_list().remove_1("hidden");
                }
            });
            btn_inst.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        if let Some(btn_close) = document.get_element_by_id("btn-close-about") {
            let d = doc_clone.clone();
            let cb = Closure::<dyn FnMut()>::new(move || {
                if let Some(modal) = d.get_element_by_id("about-overlay") {
                    let _ = modal.class_list().add_1("hidden");
                }
            });
            btn_close.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        if let Some(btn_cont) = document.get_element_by_id("btn-about-continue") {
            let d = doc_clone.clone();
            let cb = Closure::<dyn FnMut()>::new(move || {
                if let Some(modal) = d.get_element_by_id("about-overlay") {
                    let _ = modal.class_list().add_1("hidden");
                }
            });
            btn_cont.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        if let Some(about_modal) = document.get_element_by_id("about-overlay") {
            let modal_ref = about_modal.clone();
            let cb = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(
                move |event: web_sys::MouseEvent| {
                    if let Some(target) = event.target() {
                        if let Ok(target_el) = target.dyn_into::<web_sys::Element>() {
                            if target_el.id() == "about-overlay" {
                                let _ = modal_ref.class_list().add_1("hidden");
                            }
                        }
                    }
                },
            );
            about_modal.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }
    }

    // Main animation loop
    let f: Rc<RefCell<Option<Closure<dyn FnMut()>>>> = Rc::new(RefCell::new(None));
    let g = f.clone();
    let game_loop = game.clone();
    let sound_loop = sound.clone();
    let doc_loop = document.clone();
    let win_loop = window.clone();

    let mut last_time = window.performance().map(|p| p.now()).unwrap_or(0.0);

    *g.borrow_mut() = Some(Closure::<dyn FnMut()>::new(move || {
        let now = win_loop.performance().map(|p| p.now()).unwrap_or(0.0);
        let dt = ((now - last_time) / MILLISECONDS_PER_SECOND)
            .clamp(MIN_FRAME_DELTA_SECONDS, MAX_FRAME_DELTA_SECONDS);
        last_time = now;

        {
            let mut gm = game_loop.borrow_mut();
            gm.update(dt);

            // Handle audio cue triggers
            let snd = sound_loop.borrow();
            match gm.last_audio_cue {
                AudioCue::Jump => snd.play_jump(),
                AudioCue::Pickup => snd.play_pickup(),
                AudioCue::QuizCorrect => snd.play_quiz_correct(),
                AudioCue::QuizWrong => snd.play_quiz_wrong(),
                AudioCue::ObstacleHit => snd.play_obstacle_hit(),
                AudioCue::Victory => snd.play_victory(),
                AudioCue::GameOver => snd.play_game_over(),
                AudioCue::None => {}
            }

            renderer.render(&ctx, &gm);
            update_dom_status(&doc_loop, &gm, width);
        }

        // Request next frame
        if let Some(ref callback) = *f.borrow() {
            let _ = win_loop.request_animation_frame(callback.as_ref().unchecked_ref());
        }
    }));

    if let Some(ref callback) = *g.borrow() {
        let _ = window.request_animation_frame(callback.as_ref().unchecked_ref());
    }

    Ok(())
}
