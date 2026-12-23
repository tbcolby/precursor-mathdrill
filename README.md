# precursor-mathdrill

A timed arithmetic quiz for [Precursor](https://precursor.dev): ten problems per session, a score that rewards speed and streaks, and saved best results per operation and level.

## Features

- **Today's ten**: ten sums picked for you once a day, from the operation you chose: the ones you missed first, then the shaky ones, then new ones from the easy end. The menu shows the last two weeks and counts days in a row. You can do ten more, but a day counts once. Without a clock they work the same and no days are counted. They earn no best scores, since the sums are chosen to be hard for you.
- **Your table**: a square for each sum up to 12, one table for plus and minus and one for times and divide. 3 + 5, 5 + 3 and 8 - 3 share a square. A right answer under 3 seconds makes it darker, a slow one too except for the last step, and a miss puts a cross there. Every session fills it, not only the day's ten.
- After a miss the sum is drawn as dots in rows, so you can see why.

- Operations: addition, subtraction, multiplication, division, or mixed. Levels: Easy (operands 1-9), Medium (2-19), Hard (2-49).
- Problems are drawn with the hardware TRNG through an unbiased range function (no modulo bias). If the TRNG fails, the quiz stops with a message; it never falls back to a predictable problem.
- The same sum never comes up twice in a session (3 + 5 and 5 + 3 count as the same).
- Every answer is an exact integer: subtraction is never negative, division always has a divisor of at least 2 and an exact quotient (no `n / 1`, never by zero).
- The sum is drawn in big digits, with a box per problem (filled for right, crossed for wrong) and a bar that shows the speed bonus running out.
- Scoring per correct answer: base points by level (10/20/30), a speed bonus that shrinks to zero over 10 seconds, and +5 once the streak reaches 3. Wrong answers score 0 and reset the streak.
- Best results are kept per (operation, level) and each metric is tracked on its own: best score, most correct, longest streak, fastest average (which needs at least 8 right, so guessing fast doesn't count). A weaker session never lowers a stored best. Quitting a session early records nothing.
- The feedback screen advances by itself after about a second, or 3.5 s after a miss so the right answer can sink in (or on Enter).
- The results list every sum you missed. Enter starts another ten of the same.
- The clock is paused while the app is in the background, and the app's timer stops there too.

## Keys

| Screen | Keys |
|---|---|
| Menu | Opens on Today's ten until they are done, then on Start: Enter begins. Up/Down move, Left/Right (or Enter) change operation or level, Enter on Your table or Best scores, Backspace or F4 leave the app |
| Answering | 0-9 and `-` type, Backspace deletes (on an empty answer it stops the session), Enter submits, F4 stops the session |
| Feedback | Enter or Space skips ahead, F4 stops the session |
| Results | Enter or Space plays again, Backspace or F4 back to the menu (keys are ignored for the first 0.6 s, so a held Enter can't skip the results) |
| Your table | Arrows look around, Enter or Space switch tables, Backspace or F4 back to the menu |
| Best scores | Up/Down scroll, Enter, Space, Backspace or F4 back to the menu |

The menu key (centre of the D-pad) is consumed by Xous and never reaches the app.

## Storage

PDDB dictionary `mathdrill`, key `state`: one JSON blob with a `version` field holding the last operation/level selection, the best results, how well each sum is known and the days done (the last 400). Records from 0.2 open as they are. It is written only when something changed, replaced in the basis it already lives in, and reloaded when a basis is locked or unlocked. If stored data can't be read, or was written by a newer version, the app runs but does not save over it.

## Limitations

- Bests are stored in plaintext JSON in the PDDB (the PDDB itself provides encryption at rest; the app adds none).
- Fixed 10-problem sessions; there is no session timer or custom length.
- Layout has not been checked on a device. Renode capture not yet run: `capture.py` is written but not executed; verification so far is the hosted build, clippy, lint, host tests, and playing it in a browser build that stands in for Xous.
- Earlier versions stored bests under `mathdrill.stats` keyed by level only; those records are ignored.

## Building

Builds inside a [xous-core](https://github.com/betrusted-io/xous-core) tree. With [xous-dev-toolkit](https://github.com/tbcolby/xous-dev-toolkit):

```bash
bin/integrate --xous-root ~/xous-core --grade ~/Dev/precursor/precursor-mathdrill
```

Host tests alone: `cd core && cargo test`.

## Layout

```
core/src/problems.rs  operations, levels, TRNG-driven generation
core/src/scoring.rs   points, per-metric bests, stored format
core/src/drill.rs     quiz state machine
core/src/facts.rs     the tables, the day's ten, days in a row, dots
core/src/digits.rs    big digits made of rectangles
src/main.rs, app.rs   GAM registration, key mapping, drawing, saving
capture.py            Renode capture sequence (not yet run)
```

## Author

Tyler Colby, [Colby's Data Movers, LLC](https://colbysdatamovers.com). Licensed under the Apache License, Version 2.0 (see [LICENSE](LICENSE)).
