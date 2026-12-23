//! What you know by heart: one mark for each sum of the two tables up to 12, and the day's ten sums
//! picked from the ones that need it most.

use crate::problems::{Mode, Operation, Problem};
use precursor_appkit_core::entropy::{below, shuffle, Entropy, EntropyError};
use serde::{Deserialize, Serialize};

/// The tables go from 1 to this.
pub const SIZE: usize = 12;
/// Pairs with a <= b.
const PAIRS: usize = SIZE * (SIZE + 1) / 2;
/// Known by heart.
pub const TOP: u8 = 5;
/// An answer this quick needs no counting.
pub const QUICK_MS: u64 = 3_000;
/// Days kept for the row on the menu and the longest run.
const MAX_DAYS: usize = 400;

/// 3 + 5, 5 + 3, 8 - 3 and 8 - 5 are one thing to know, and so for times.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Table {
    Plus,
    Times,
}

fn index(a: usize, b: usize) -> usize {
    let (a, b) = (a.min(b) - 1, a.max(b) - 1);
    b * (b + 1) / 2 + a
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    /// 0 never seen, 1 missed last time, up to [`TOP`]. In [`index`] order.
    plus: Vec<u8>,
    times: Vec<u8>,
    /// Days with the day's ten done, oldest first.
    pub days: Vec<i64>,
}

impl Default for Facts {
    fn default() -> Self { Facts { plus: vec![0; PAIRS], times: vec![0; PAIRS], days: Vec::new() } }
}

/// Which table a problem belongs to, and where. `None` if it is bigger than the tables.
pub fn place(p: &Problem) -> Option<(Table, usize, usize)> {
    let (t, a, b) = match p.operation {
        Operation::Add => (Table::Plus, p.a, p.b),
        Operation::Subtract => (Table::Plus, p.b, p.answer),
        Operation::Multiply => (Table::Times, p.a, p.b),
        Operation::Divide => (Table::Times, p.b, p.answer),
    };
    let ok = |v: i32| (1..=SIZE as i32).contains(&v);
    (ok(a) && ok(b)).then_some((t, a as usize, b as usize))
}

impl Facts {
    fn marks(&self, t: Table) -> &Vec<u8> {
        match t {
            Table::Plus => &self.plus,
            Table::Times => &self.times,
        }
    }

    /// How well `a` and `b` (1 to 12) are known, 0 to [`TOP`].
    pub fn mark(&self, t: Table, a: usize, b: usize) -> u8 {
        if !(1..=SIZE).contains(&a) || !(1..=SIZE).contains(&b) {
            return 0;
        }
        self.marks(t)[index(a, b)]
    }

    /// Learn from an answer. Returns true when the sum has just become known by heart.
    pub fn learn(&mut self, p: &Problem, correct: bool, ms: u64) -> bool {
        let Some((t, a, b)) = place(p) else { return false };
        let m = match t {
            Table::Plus => &mut self.plus[index(a, b)],
            Table::Times => &mut self.times[index(a, b)],
        };
        let was = *m;
        *m = match (correct, ms < QUICK_MS) {
            (false, _) => 1,
            (true, true) => (was + 1).clamp(3, TOP),
            // Slow but right gets there too, except for the last step.
            (true, false) => (was + 1).clamp(2, TOP - 1),
        };
        was < TOP && *m == TOP
    }

    /// Sums known by heart, out of [`Facts::all`].
    pub fn by_heart(&self, t: Table) -> usize { self.marks(t).iter().filter(|m| **m == TOP).count() }

    pub fn all() -> usize { PAIRS }

    /// Days in a row up to `today`. Today not done yet doesn't break it.
    pub fn run(&self, today: i64) -> u32 {
        let mut day = if self.done(today) { today } else { today - 1 };
        let mut n = 0;
        while self.done(day) {
            n += 1;
            day -= 1;
        }
        n
    }

    pub fn done(&self, day: i64) -> bool { self.days.binary_search(&day).is_ok() }

    pub fn finish_day(&mut self, day: i64) {
        if let Err(at) = self.days.binary_search(&day) {
            self.days.insert(at, day);
            let extra = self.days.len().saturating_sub(MAX_DAYS);
            self.days.drain(..extra);
        }
    }

    /// Ten sums for today: the shakiest first, then new ones from the easy end, then old friends.
    pub fn choose<E: Entropy + ?Sized>(&self, e: &mut E, mode: Mode, n: usize) -> Result<Vec<Problem>, EntropyError> {
        let ops: &[Operation] = match &mode {
            Mode::Single(op) => std::slice::from_ref(op),
            Mode::Mixed => &Operation::ALL,
        };
        // (how much it is needed, low first; a random number to mix equals; the sum)
        let mut all = Vec::new();
        for &op in ops {
            let t = if matches!(op, Operation::Add | Operation::Subtract) { Table::Plus } else { Table::Times };
            for b in 1..=SIZE {
                for a in 1..=b {
                    // Nobody needs to practise times one.
                    if t == Table::Times && a == 1 {
                        continue;
                    }
                    let need = match self.mark(t, a, b) {
                        0 => 20 + (a + b) as u32 * 2 + below(e, 12)?,
                        TOP => 90 + below(e, 16)?,
                        m => m as u32 * 12 + below(e, 16)?,
                    };
                    all.push((need, below(e, 1 << 16)?, op, a as i32, b as i32));
                }
            }
        }
        all.sort_unstable_by_key(|x| (x.0, x.1));
        let mut out: Vec<Problem> = Vec::new();
        let mut taken: Vec<(Table, i32, i32)> = Vec::new();
        for (_, r, op, a, b) in all {
            let t = if matches!(op, Operation::Add | Operation::Subtract) { Table::Plus } else { Table::Times };
            // 3 + 5 and 8 - 5 on one day would give each other away.
            if taken.contains(&(t, a, b)) {
                continue;
            }
            taken.push((t, a, b));
            let (a, b) = if r % 2 == 0 { (a, b) } else { (b, a) };
            out.push(match op {
                Operation::Add => Problem { a, b, operation: op, answer: a + b },
                Operation::Subtract => Problem { a: a + b, b, operation: op, answer: a },
                Operation::Multiply => Problem { a, b, operation: op, answer: a * b },
                Operation::Divide => Problem { a: a * b, b, operation: op, answer: a },
            });
            if out.len() == n {
                break;
            }
        }
        shuffle(e, &mut out)?;
        Ok(out)
    }

    /// Mend what storage gave back.
    pub fn sanitize(&mut self) {
        for v in [&mut self.plus, &mut self.times] {
            v.resize(PAIRS, 0);
            v.iter_mut().for_each(|m| *m = (*m).min(TOP));
        }
        self.days.retain(|d| (0..100_000).contains(d));
        self.days.sort_unstable();
        self.days.dedup();
        let extra = self.days.len().saturating_sub(MAX_DAYS);
        self.days.drain(..extra);
    }
}

/// The sum as dots in rows: how many to a row, how many in all, and from which one on they are hollow.
/// `None` when it would be too many to take in.
pub fn dots(p: &Problem) -> Option<(usize, usize, usize)> {
    let (_, _, _) = place(p)?;
    let (a, b) = (p.a as usize, p.b as usize);
    Some(match p.operation {
        Operation::Add => (10, a + b, a),
        Operation::Subtract => (10, a, p.answer as usize),
        Operation::Multiply => (b, a * b, a * b),
        Operation::Divide => (b, a, a),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use precursor_appkit_core::entropy::testing::{Broken, XorShift};

    fn sum(op: Operation, a: i32, b: i32) -> Problem {
        let answer = match op {
            Operation::Add => a + b,
            Operation::Subtract => a - b,
            Operation::Multiply => a * b,
            Operation::Divide => a / b,
        };
        Problem { a, b, operation: op, answer }
    }

    #[test]
    fn every_pair_has_its_own_place() {
        let mut seen = std::collections::HashSet::new();
        for b in 1..=SIZE {
            for a in 1..=b {
                assert!(index(a, b) < PAIRS && index(a, b) == index(b, a) && seen.insert(index(a, b)));
            }
        }
        assert_eq!(seen.len(), Facts::all());
    }

    #[test]
    fn a_family_of_sums_shares_a_mark() {
        let mut f = Facts::default();
        f.learn(&sum(Operation::Add, 3, 5), true, 1000);
        f.learn(&sum(Operation::Subtract, 8, 5), true, 1000);
        assert!(f.learn(&sum(Operation::Subtract, 8, 3), true, 1000), "third quick one: by heart");
        assert_eq!((f.mark(Table::Plus, 5, 3), f.mark(Table::Times, 5, 3), f.by_heart(Table::Plus)), (TOP, 0, 1));
        f.learn(&sum(Operation::Divide, 56, 8), false, 1000);
        assert_eq!(f.mark(Table::Times, 7, 8), 1);
        assert!(!f.learn(&sum(Operation::Multiply, 13, 2), true, 10), "outside the tables");
        assert!(!f.learn(&sum(Operation::Subtract, 5, 5), true, 10), "nothing to know");
    }

    #[test]
    fn slow_answers_stop_short_of_the_top_and_a_miss_starts_over() {
        let mut f = Facts::default();
        let p = sum(Operation::Multiply, 6, 7);
        for _ in 0..9 {
            assert!(!f.learn(&p, true, 9000));
        }
        assert_eq!(f.mark(Table::Times, 6, 7), TOP - 1);
        assert!(f.learn(&p, true, 900) && !f.learn(&p, true, 900));
        f.learn(&p, false, 900);
        assert_eq!(f.mark(Table::Times, 6, 7), 1);
    }

    #[test]
    fn todays_ten_are_right_different_and_include_what_was_missed() {
        let mut e = XorShift(8);
        for mode in Mode::ALL {
            let mut f = Facts::default();
            let missed = f.choose(&mut e, mode, 10).unwrap()[0];
            for (i, p) in f.choose(&mut e, mode, 10).unwrap().iter().enumerate() {
                f.learn(p, true, i as u64 * 1000);
            }
            f.learn(&missed, false, 0);
            for _ in 0..50 {
                let ten = f.choose(&mut e, mode, 10).unwrap();
                assert_eq!(ten.len(), 10);
                assert!(ten.iter().any(|p| place(p) == place(&missed) || place(p).map(|(t, a, b)| (t, b, a)) == place(&missed)));
                for (i, p) in ten.iter().enumerate() {
                    assert_eq!(sum(p.operation, p.a, p.b).answer, p.answer);
                    assert!(matches!(mode, Mode::Mixed) || mode == Mode::Single(p.operation));
                    let key = |p: &Problem| place(p).map(|(t, a, b)| (t as u8, a.min(b), a.max(b))).unwrap();
                    assert!(ten[i + 1..].iter().all(|q| key(q) != key(p)));
                }
            }
        }
        assert!(Facts::default().choose(&mut Broken, Mode::Mixed, 10).is_err());
    }

    #[test]
    fn practising_every_day_fills_the_table() {
        let mut e = XorShift(2);
        let mut f = Facts::default();
        for _ in 0..60 {
            for p in f.choose(&mut e, Mode::Single(Operation::Multiply), 10).unwrap() {
                f.learn(&p, true, 1000);
            }
        }
        // Everything but the row of ones.
        assert_eq!(f.by_heart(Table::Times), PAIRS - SIZE);
    }

    #[test]
    fn days_in_a_row() {
        let mut f = Facts::default();
        for d in [100, 102, 103, 104, 103] {
            f.finish_day(d);
        }
        assert_eq!(f.days, [100, 102, 103, 104]);
        assert_eq!((f.run(104), f.run(105), f.run(106), f.run(101)), (3, 3, 0, 1));
        for d in 200..700 {
            f.finish_day(d);
        }
        assert_eq!(f.days.len(), MAX_DAYS);
    }

    #[test]
    fn damaged_marks_are_mended() {
        let mut f: Facts = serde_json::from_str(r#"{"plus":[9,200],"days":[5,-7,3,5]}"#).unwrap();
        f.sanitize();
        assert_eq!((f.mark(Table::Plus, 1, 1), f.mark(Table::Times, 12, 12), f.days.clone()), (TOP, 0, vec![3, 5]));
        assert_eq!(f.mark(Table::Plus, 0, 99), 0);
    }

    #[test]
    fn dots_show_the_sum() {
        assert_eq!(dots(&sum(Operation::Add, 7, 8)), Some((10, 15, 7)));
        assert_eq!(dots(&sum(Operation::Subtract, 15, 7)), Some((10, 15, 8)));
        assert_eq!(dots(&sum(Operation::Multiply, 7, 8)), Some((8, 56, 56)));
        assert_eq!(dots(&sum(Operation::Divide, 56, 8)), Some((8, 56, 56)));
        assert_eq!(dots(&sum(Operation::Multiply, 40, 40)), None);
    }
}
