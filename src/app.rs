//! Rendering, input mapping and persistence for Math Drill. All rules live in
//! `mathdrill-core`.

use gam::GlyphStyle;
use gam::menu::{PixelColor, Point};
use mathdrill_core::digits;
use mathdrill_core::drill::{Drill, Field, Input, Outcome, Screen as Page};
use mathdrill_core::facts::{self, Facts, Table, SIZE, TOP};
use mathdrill_core::{Best, Mode, Operation, Saved, PROBLEMS_PER_SESSION};
use precursor_appkit::date::Date;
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
    wall: llio::LocalTime,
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
        Some(ms) => format!("   {} each", secs(ms)),
        None => String::new(),
    };
    format!("{} points   {}/{} right   streak {}{}", b.score, b.correct, PROBLEMS_PER_SESSION, b.streak, speed)
}

impl App {
    pub fn new(screen: Screen, store: Store, trng: Trng) -> Self {
        let mut app = Self {
            screen,
            store,
            trng,
            tt: ticktimer_server::Ticktimer::new().expect("mathdrill: no ticktimer"),
            wall: llio::LocalTime::new(),
            drill: Drill::new(),
            list: ListState::default(),
            visible_rows: 1,
        };
        app.reload();
        app
    }

    pub fn screen(&self) -> &Screen { &self.screen }

    fn look_at_the_date(&mut self) {
        let day = self.wall.get_local_time_ms().map(|ms| Date::from_epoch_ms(ms).to_days());
        self.drill.set_today(day);
    }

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
        self.look_at_the_date();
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
        self.look_at_the_date();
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
            Page::Table if self.drill.table == Table::Plus => "Your table: plus and minus".to_string(),
            Page::Table => "Your table: times and divide".to_string(),
            _ if self.drill.daily => format!("Today's ten: {}", self.drill.session.0.label().to_lowercase()),
            _ => format!("{}, {}", self.drill.session.0.label(), self.drill.session.1.label()),
        };
        let top = s.header(&title);
        match self.drill.screen {
            Page::Menu => self.draw_menu(top),
            Page::Playing => self.draw_playing(top),
            Page::Feedback => self.draw_feedback(top),
            Page::Results => self.draw_results(top),
            Page::Best => self.draw_best(top),
            Page::Table => self.draw_table(top),
        }
        self.screen.flush();
    }

    fn draw_menu(&mut self, top: isize) {
        let d = &self.drill;
        let bottom = self.screen.footer("↑↓ move  ←→ change  ⏎ select  Backspace quit");
        let run = d.today.map_or(0, |t| d.saved.facts.run(t));
        let items = vec![
            match (d.today, run) {
                (Some(_), _) if !d.today_open() => format!("Today's ten: done, {run} in a row"),
                (_, 0) => "Today's ten, picked for you".to_string(),
                _ => format!("Today's ten ({run} days in a row so far)"),
            },
            format!("Start ({PROBLEMS_PER_SESSION} problems)"),
            format!("Operation: < {} >", d.mode.label()),
            format!("Level: < {} >", d.difficulty.label()),
            "Your table".to_string(),
            "Best scores".to_string(),
        ];
        self.list.selected = match d.field {
            Field::Today => 0,
            Field::Start => 1,
            Field::Mode => 2,
            Field::Difficulty => 3,
            Field::Table => 4,
            Field::Best => 5,
        };
        let s = &self.screen;
        let list_h = (s.line_height(GlyphStyle::Regular) + 4) * items.len() as isize;
        self.visible_rows = s.list(top, bottom.min(top + list_h), &items, &self.list);
        let mut y = top + list_h + 16;
        if let Some(today) = d.today {
            // The last two weeks, today at the right end.
            let (side, pitch) = (14, 22);
            let x0 = (s.size().x - 14 * pitch + pitch - side) / 2;
            for i in 0..14 {
                let tl = Point::new(x0 + i * pitch, y);
                let br = Point::new(tl.x + side, y + side);
                if d.saved.facts.done(today - 13 + i as i64) {
                    s.fill(tl, br, PixelColor::Dark);
                } else {
                    s.frame(tl, br, 1);
                }
                if i == 13 {
                    s.fill(Point::new(tl.x, y + side + 3), Point::new(br.x, y + side + 4), PixelColor::Dark);
                }
            }
            y += side + 22;
        }
        y += self.big(y, 70, sample(d.mode)) + 20;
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
        if !a.correct {
            self.draw_dots(y + 2 * h + 14, &a.problem);
        }
    }

    /// The sum as rows of dots, so it can be seen and not only read.
    fn draw_dots(&self, y: isize, p: &mathdrill_core::Problem) {
        let Some((cols, n, hollow)) = facts::dots(p) else { return };
        let s = &self.screen;
        let rows = n.div_ceil(cols) as isize;
        let room = s.size().y - y - 44;
        let pitch = (room / rows.max(1)).min(20);
        if pitch < 9 {
            return;
        }
        let x0 = (s.size().x - cols.min(n) as isize * pitch) / 2 + pitch / 2;
        let at = |i: usize| ((x0 + (i % cols) as isize * pitch) as i32, (y + pitch / 2 + (i / cols) as isize * pitch) as i32);
        let r = (pitch * 3 / 10).max(3) as i32;
        s.circles((0..hollow).map(|i| (at(i), r)), 1, true);
        s.circles((hollow..n).map(|i| (at(i), r)), 1, false);
    }

    /// A square for each sum: the better it is known, the darker.
    fn draw_table(&self, top: isize) {
        let s = &self.screen;
        let d = &self.drill;
        let f = &d.saved.facts;
        let times = d.table == Table::Times;
        let bottom = s.footer(if times { "Arrows look around  ⏎ plus table  Backspace back" } else { "Arrows look around  ⏎ times table  Backspace back" });
        let cell = 25;
        let (x0, y0) = ((s.size().x - (SIZE as isize + 1) * cell) / 2 + cell, top + 8 + cell);
        let small = s.line_height(GlyphStyle::Small);
        for i in 0..SIZE as isize {
            let label = (i + 1).to_string();
            let dy = (cell - small) / 2;
            s.text_centered(Point::new(x0 + i * cell, y0 - cell + dy), Point::new(x0 + (i + 1) * cell, y0), GlyphStyle::Small, &label);
            s.text_centered(Point::new(x0 - cell, y0 + i * cell + dy), Point::new(x0, y0 + (i + 1) * cell), GlyphStyle::Small, &label);
        }
        let mut dark = Vec::new();
        for r in 0..SIZE {
            for c in 0..SIZE {
                let mark = f.mark(d.table, r + 1, c + 1);
                // Half the side of the square for each mark.
                let half = [1, 0, 4, 7, 9, 11][mark.min(TOP) as usize];
                let (cx, cy) = (x0 + c as isize * cell + cell / 2, y0 + r as isize * cell + cell / 2);
                if mark == 1 {
                    // Missed last time: a cross.
                    s.lines([((cx as i32 - 5, cy as i32 - 5), (cx as i32 + 5, cy as i32 + 5)), ((cx as i32 - 5, cy as i32 + 5), (cx as i32 + 5, cy as i32 - 5))], ((0, 0), (s.size().x as i32 - 1, s.size().y as i32 - 1)), 1);
                } else {
                    dark.push((Point::new(cx - half, cy - half), Point::new(cx + half, cy + half)));
                }
            }
        }
        s.fill_rects(dark, PixelColor::Dark);
        let (r, c) = d.at;
        let (cx, cy) = (x0 + (c as isize - 1) * cell, y0 + (r as isize - 1) * cell);
        s.frame(Point::new(cx - 1, cy - 1), Point::new(cx + cell, cy + cell), 2);
        let mut y = y0 + SIZE as isize * cell + 10;
        let (sign, answer) = if times { ("x", r * c) } else { ("+", r + c) };
        let how = ["not met yet", "missed last time", "shaky", "getting there", "nearly", "by heart"][f.mark(d.table, r, c).min(TOP) as usize];
        y += s.text(y, GlyphStyle::Bold, &format!("{r} {sign} {c} = {answer}: {how}"));
        s.para(y, bottom, GlyphStyle::Regular, &format!("{} of {} by heart. Quick, right answers darken a square.", f.by_heart(d.table), Facts::all()));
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
        let news = if d.daily {
            match d.today.map(|t| d.saved.facts.run(t)) {
                Some(1) => "Done for today. Come back tomorrow for the next ten.".to_string(),
                Some(n) => format!("Done for today: {n} days in a row."),
                None => "Set the clock and your days in a row are counted.".to_string(),
            }
        } else if d.first_here {
            "That is the score to beat.".to_string()
        } else if !notes.is_empty() {
            format!("New best: {}", notes.join(", "))
        } else {
            let best = d.saved.best(d.session.0, d.session.1).map_or(0, |b| b.score);
            format!("Your best is {best}.")
        };
        y = s.para(y, bottom, GlyphStyle::Regular, &news);
        if !d.learned.is_empty() {
            let sums: Vec<String> = d.learned.iter().take(3).map(|p| p.display_with_answer()).collect();
            let more = if d.learned.len() > 3 { " and more" } else { "" };
            y = s.para(y, bottom, GlyphStyle::Bold, &format!("Now by heart: {}{more}", sums.join(", ")));
        }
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
