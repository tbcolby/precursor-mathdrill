//! Rendering, input mapping and persistence for Math Drill. All rules live in
//! `mathdrill-core`.

use gam::GlyphStyle;
use gam::menu::{PixelColor, Point};
use mathdrill_core::digits;
use mathdrill_core::drill::{Drill, Field, Input, Outcome, Screen as Page};
use mathdrill_core::{Best, Mode, Operation, Saved, PROBLEMS_PER_SESSION};
use precursor_appkit::keys::Key;
use precursor_appkit::layout::ListState;
use precursor_appkit::rng::Trng;
use precursor_appkit::screen::{Screen, MARGIN};
use precursor_appkit::store::Store;

const STATE_KEY: &str = "state";

#[derive(PartialEq, Eq)]
pub enum Action {
    Stay,
    Leave,
}

pub struct App {
    screen: Screen,
    store: Store,
    trng: Trng,
    tt: ticktimer_server::Ticktimer,
    drill: Drill,
    list: ListState,
    visible_rows: usize,
}

fn map_key(key: Key) -> Option<Input> {
    Some(match key {
        Key::Up => Input::Up,
        Key::Down => Input::Down,
        Key::Left => Input::Left,
        Key::Right => Input::Right,
        Key::Enter => Input::Enter,
        Key::Backspace => Input::Delete,
        Key::F(4) => Input::Back,
        Key::Char(c) => Input::Char(c),
        Key::F(_) => return None,
    })
}

fn secs(ms: u32) -> String { format!("{}.{}s", ms / 1000, (ms % 1000) / 100) }

/// The sum shown under the menu for each operation.
fn sample(m: Mode) -> &'static str {
    match m {
        Mode::Single(Operation::Add) => "7 + 8",
        Mode::Single(Operation::Subtract) => "15 - 7",
        Mode::Single(Operation::Multiply) => "7 x 8",
        Mode::Single(Operation::Divide) => "56 / 8",
        Mode::Mixed => "+ - x /",
    }
}

fn best_line(b: &Best) -> String {
    let speed = match b.fastest_avg_ms {
        Some(ms) => secs(ms),
        None => "-".to_string(),
    };
    format!("{} points   {}/{} right   streak {}   {} each", b.score, b.correct, PROBLEMS_PER_SESSION, b.streak, speed)
}

impl App {
    pub fn new(screen: Screen, store: Store, trng: Trng) -> Self {
        let mut app = Self {
            screen,
            store,
            trng,
            tt: ticktimer_server::Ticktimer::new().expect("mathdrill: no ticktimer"),
            drill: Drill::new(),
            list: ListState::default(),
            visible_rows: 1,
        };
        app.reload();
        app
    }

    pub fn screen(&self) -> &Screen { &self.screen }

    fn now(&self) -> u64 { self.tt.elapsed_ms() }

    pub fn wants_tick(&self) -> bool { self.drill.wants_tick() }

    /// (Re)load stored data at start-up and whenever the open PDDB bases change.
    pub fn reload(&mut self) {
        match self.store.load::<Saved>(STATE_KEY) {
            Ok(Some(s)) => {
                if self.drill.apply_saved(s).is_err() {
                    self.drill.mark_unreadable("Saved data is from a newer version; not saving");
                }
            }
            Ok(None) => {
                self.drill.apply_saved(Saved::default()).ok();
            }
            Err(e) => {
                log::error!("mathdrill: couldn't load: {:?}", e.kind());
                self.drill.mark_unreadable("Couldn't read saved data; not saving");
            }
        }
        self.draw();
    }

    fn save_if_dirty(&mut self) {
        if !self.drill.is_dirty() {
            return;
        }
        if self.drill.read_only {
            // Never overwrite data we couldn't read.
            self.drill.take_dirty();
            return;
        }
        if let Some(s) = self.drill.take_dirty() {
            if let Err(e) = self.store.save(STATE_KEY, &s) {
                log::error!("mathdrill: save failed: {:?}", e.kind());
                self.drill.set_dirty();
                self.drill.status = "Save failed".to_string();
            }
        }
    }

    pub fn on_key(&mut self, key: Key) -> Action {
        let Some(input) = map_key(key) else { return Action::Stay };
        let now = self.now();
        let was = self.drill.screen;
        if was == Page::Best && matches!(input, Input::Up | Input::Down) {
            let step = if input == Input::Up { -1 } else { 1 };
            let max = self.drill.saved.bests.len().saturating_sub(self.visible_rows);
            self.list.selected = (self.list.selected as isize + step).clamp(0, max as isize) as usize;
            return Action::Stay;
        }
        let out = self.drill.on_input(input, now, &mut self.trng);
        if self.drill.screen != was {
            self.list = ListState::default();
        }
        // Scores are saved when a session ends; selection changes on leaving.
        if out == Outcome::Leave || self.drill.screen == Page::Results {
            self.save_if_dirty();
        }
        if out == Outcome::Leave { Action::Leave } else { Action::Stay }
    }

    pub fn on_tick(&mut self) {
        let now = self.now();
        let before = self.drill.screen;
        self.drill.tick(now, &mut self.trng);
        if self.drill.screen == Page::Results {
            self.save_if_dirty();
        }
        if self.drill.screen != before || self.drill.screen == Page::Playing {
            self.draw();
        }
    }

    pub fn on_foreground(&mut self) {
        self.drill.resume(self.now());
        self.screen.refresh_size();
        self.draw();
    }

    pub fn on_background(&mut self) {
        self.drill.pause(self.now());
        self.save_if_dirty();
    }

    pub fn draw(&mut self) {
        let s = &self.screen;
        s.clear();
        let title = match self.drill.screen {
            Page::Menu => "Math Drill".to_string(),
            Page::Best => "Best scores".to_string(),
            _ => format!("{}, {}", self.drill.session.0.label(), self.drill.session.1.label()),
        };
        let top = s.header(&title);
        match self.drill.screen {
            Page::Menu => self.draw_menu(top),
            Page::Playing => self.draw_playing(top),
            Page::Feedback => self.draw_feedback(top),
            Page::Results => self.draw_results(top),
            Page::Best => self.draw_best(top),
        }
        self.screen.flush();
    }

    fn draw_menu(&mut self, top: isize) {
        let d = &self.drill;
        let bottom = self.screen.footer("↑↓ move  ←→ change  ⏎ select  Backspace quit");
        let items = vec![
            format!("Start ({PROBLEMS_PER_SESSION} problems)"),
            format!("Operation: < {} >", d.mode.label()),
            format!("Level: < {} >", d.difficulty.label()),
            "Best scores".to_string(),
        ];
        self.list.selected = match d.field {
            Field::Start => 0,
            Field::Mode => 1,
            Field::Difficulty => 2,
            Field::Best => 3,
        };
        let s = &self.screen;
        let list_h = (s.line_height(GlyphStyle::Regular) + 4) * items.len() as isize;
        self.visible_rows = s.list(top, bottom.min(top + list_h), &items, &self.list);
        let mut y = top + list_h + 28;
        y += self.big(y, 84, sample(d.mode)) + 28;
        let small = s.line_height(GlyphStyle::Small);
        if y + 3 * small > bottom {
            return;
        }
        y = match d.best_now() {
            Some(b) => {
                let y = y + s.text(y, GlyphStyle::Bold, "Your best here");
                s.para(y, bottom, GlyphStyle::Small, &best_line(b))
            }
            None => s.para(y, bottom, GlyphStyle::Regular, "No score here yet. Quick answers and streaks earn extra points."),
        };
        if !d.status.is_empty() {
            s.para(y + 4, bottom, GlyphStyle::Small, &d.status);
        }
    }

    /// Big digits centred across the screen, at most `max_h` high. Returns the height.
    fn big(&self, y: isize, max_h: isize, text: &str) -> isize {
        let s = &self.screen;
        let w = s.size().x as i32;
        let scale = digits::fit(text, w - 32, max_h as i32);
        let x0 = (w - digits::cells(text) * scale) / 2;
        let at = |x: i32, dy: i32| Point::new((x0 + x) as isize, y + dy as isize);
        s.fill_rects(digits::rects(text, scale).into_iter().map(|r| (at(r.0, r.1), at(r.2, r.3))), PixelColor::Dark);
        (digits::H * scale) as isize
    }

    /// One box a problem: filled for right, crossed for wrong, empty to come.
    fn progress(&self, y: isize) -> isize {
        let s = &self.screen;
        let n = PROBLEMS_PER_SESSION as isize;
        let (side, pitch) = (20, 28);
        let x0 = (s.size().x - (n * pitch - (pitch - side))) / 2;
        for i in 0..n {
            let (tl, br) = (Point::new(x0 + i * pitch, y), Point::new(x0 + i * pitch + side, y + side));
            match self.drill.answered.get(i as usize) {
                Some(a) if a.correct => s.fill(tl, br, PixelColor::Dark),
                Some(_) => {
                    s.frame(tl, br, 1);
                    s.line(tl, br);
                    s.line(Point::new(br.x, tl.y), Point::new(tl.x, br.y));
                }
                None => s.frame(tl, br, 1),
            }
        }
        side + 10
    }

    /// Progress and score, the same while answering and after. Returns where the sum goes.
    fn draw_top(&self, top: isize) -> isize {
        let d = &self.drill;
        let y = top + 8;
        let y = y + self.progress(y);
        let line = if d.streak > 1 { format!("Score {}   {} in a row", d.score, d.streak) } else { format!("Score {}", d.score) };
        y + self.screen.text(y, GlyphStyle::Regular, &line) + 26
    }

    fn draw_playing(&self, top: isize) {
        let d = &self.drill;
        let s = &self.screen;
        s.footer("0-9 type  ⏎ answer  Backspace delete  F4 stop");
        let mut y = self.draw_top(top);
        if let Some(p) = &d.problem {
            y += self.big(y, 70, p.display().trim_end_matches(" = ?")) + 30;
        }
        y += self.big(y, 70, &format!("{}_", d.answer)) + 34;
        // Speed bonus, draining over ten seconds.
        let (now, most) = d.speed_bonus(self.now());
        let (x0, x1) = (16, s.size().x - 17);
        s.frame(Point::new(x0, y), Point::new(x1, y + 14), 1);
        let w = (x1 - x0 - 4) * now as isize / most.max(1) as isize;
        if w > 0 {
            s.fill(Point::new(x0 + 2, y + 2), Point::new(x0 + 2 + w, y + 12), PixelColor::Dark);
        }
        let label = if now > 0 { format!("Speed bonus +{now}") } else { "No speed bonus left. Take your time.".to_string() };
        s.text_centered(Point::new(0, y + 20), Point::new(s.size().x, y + 44), GlyphStyle::Small, &label);
    }

    fn draw_feedback(&self, top: isize) {
        let s = &self.screen;
        s.footer("⏎ next (or wait)  F4 stop");
        let Some(a) = self.drill.answered.last() else { return };
        let mut y = self.draw_top(top);
        y += self.big(y, 70, &a.problem.display_with_answer()) + 30;
        let (head, more) = if a.correct {
            (format!("Correct!  +{}", a.points), String::new())
        } else {
            ("Not quite.".to_string(), format!("You said {}.", a.given))
        };
        let w = s.size().x;
        let h = s.line_height(GlyphStyle::Large);
        s.text_centered(Point::new(0, y), Point::new(w, y + h), GlyphStyle::Large, &head);
        s.text_centered(Point::new(0, y + h), Point::new(w, y + 2 * h), GlyphStyle::Regular, &more);
    }

    fn draw_results(&self, top: isize) {
        let d = &self.drill;
        let s = &self.screen;
        let bottom = s.footer("⏎ again  Backspace menu");
        let right = d.correct_count();
        let mut y = top + 8;
        y += self.progress(y) + 8;
        y += self.big(y, 84, &d.score.to_string()) + 10;
        let w = s.size().x;
        let h = s.line_height(GlyphStyle::Regular);
        s.text_centered(Point::new(0, y), Point::new(w, y + h), GlyphStyle::Regular, "points");
        y += h + 12;
        let verdict = match right {
            10 => "Perfect!",
            8 | 9 => "Very good.",
            5..=7 => "Getting there.",
            _ => "Right beats fast.",
        };
        y += s.text(y, GlyphStyle::Bold, &format!("{right} of {PROBLEMS_PER_SESSION} right. {verdict}"));
        y += s.text(y, GlyphStyle::Regular, &format!("Longest streak {}, {} each", d.best_streak, secs(d.avg_ms())));
        let i = d.improved;
        let notes: Vec<&str> = [(i.score, "score"), (i.correct, "most right"), (i.streak, "streak"), (i.speed, "speed")]
            .into_iter()
            .filter_map(|(yes, name)| yes.then_some(name))
            .collect();
        let news = if d.first_here {
            "That is the score to beat.".to_string()
        } else if !notes.is_empty() {
            format!("New best: {}", notes.join(", "))
        } else {
            let best = d.saved.best(d.session.0, d.session.1).map_or(0, |b| b.score);
            format!("Your best is {best}.")
        };
        y = s.para(y, bottom, GlyphStyle::Regular, &news);
        if !d.status.is_empty() {
            y = s.para(y, bottom, GlyphStyle::Small, &d.status);
        }
        let missed: Vec<String> = d.answered.iter().filter(|a| !a.correct).map(|a| a.problem.display_with_answer()).collect();
        if !missed.is_empty() {
            y += 6;
            y += s.text(y, GlyphStyle::Bold, "To practise");
            // Two columns, so a sum is never split across lines.
            for pair in missed.chunks(2) {
                if y + h > bottom {
                    break;
                }
                for (i, sum) in pair.iter().enumerate() {
                    let x = MARGIN + i as isize * w / 2;
                    s.text_in(Point::new(x, y), Point::new(x + w / 2 - MARGIN, y + h), GlyphStyle::Regular, sum);
                }
                y += h;
            }
        }
    }

    fn draw_best(&mut self, top: isize) {
        let bottom = self.screen.footer("↑↓ scroll  Backspace back");
        let entries = self.drill.saved.sorted();
        if entries.is_empty() {
            self.screen.para(top, bottom, GlyphStyle::Regular, "No scores yet. Finish ten problems and they appear here.");
            return;
        }
        let mut y = top;
        let need = self.screen.line_height(GlyphStyle::Bold) + self.screen.line_height(GlyphStyle::Small);
        self.visible_rows = ((bottom - top) / (need + 6)).max(1) as usize;
        for e in entries.iter().skip(self.list.selected) {
            if y + need > bottom {
                break;
            }
            y += self.screen.text(y, GlyphStyle::Bold, &format!("{}, {}", e.mode.label(), e.difficulty.label()));
            y += self.screen.text(y, GlyphStyle::Small, &best_line(&e.best)) + 6;
        }
    }
}
