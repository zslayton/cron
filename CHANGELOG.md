# Changelog

## Unreleased

### Added

- `Schedule::days_in(year, month)` gives the days of a month a schedule fires
  on, as a `DaySet`. It takes in both day fields, the rule for combining
  them, and days such as `L` or `5#3`, which `days_of_month()` and
  `days_of_week()` leave out ([#194]).

### Changed

- Errors about a field's values say what was written and what the field
  accepts, as in "'60' is out of range: minutes run from 0 to 59" or "the
  step in '*/61' must be from 1 to 59". Some errors were wrong: `60` in the
  minute field gave "Minutes must be less than 59", and a step that was too
  large was described as if it were a value ([#190], [#191]).
- An expression starting with `@` that isn't a shortcut, such as
  `@fortnightly`, gets an error that lists the shortcuts ([#192]).

[#190]: https://github.com/zslayton/cron/pull/190
[#191]: https://github.com/zslayton/cron/pull/191
[#192]: https://github.com/zslayton/cron/pull/192
[#194]: https://github.com/zslayton/cron/pull/194

## 0.21.0

This release adds Quartz's days that depend on the month, such as `L` for
the last day of the month and `5#3` for the third Friday, and reads ranges
such as `1-fri` as cronie does. Both only accept expressions that were
errors before, so no expression that parsed in 0.20 changes meaning.

### Added

- The day fields accept Quartz's days that depend on the month ([#188]):
  `L` (the last day of the month), `L-3` (three days before it), `15W` (the
  weekday nearest the 15th), `LW` (the last weekday), `5L` (the last Friday)
  and `5#3` (the third Friday). `Dialect::default()` and `Dialect::quartz()`
  accept them, and `Dialect::crontab()` rejects them, as cronie does.
  `Dialect::quartz()` numbers the days of the week from Sunday as 1, accepts
  each of these only on its own in its field, and reads `L` on its own in the
  day-of-week field as Saturday, as Quartz does. This closes [#114].

### Fixed

- A range can have a number at one end and a name at the other, as in
  `1-fri` or `jan-6`, as cronie reads it ([#187]). Such ranges were rejected.
  `Dialect::quartz()` still rejects them, as Quartz does.

[#114]: https://github.com/zslayton/cron/issues/114
[#187]: https://github.com/zslayton/cron/pull/187
[#188]: https://github.com/zslayton/cron/pull/188

## 0.20.0

This release follows cronie when clocks change, and reads whitespace in an
expression as cron does: it separates fields and never appears inside one.
Both change behavior. Expressions that relied on the old whitespace handling
now fail to parse, rather than changing meaning, and the section below gives
the builder settings that keep 0.19's handling of clock changes.

### Clock changes follow cronie by default

Around daylight-saving changes, schedules read with `Dialect::default()` and
`Dialect::crontab()` now behave as cronie does ([#183]). A schedule for a fixed time of
day, one whose seconds, minute and hour fields don't start with `*` (such as
`30 2 * * *`, `0 9-17 * * *` or `@daily`), changes:

| | 0.19 | Now (cronie) |
|---|---|---|
| `30 2 * * *` on a day clocks go forward from 02:00 to 03:00 | doesn't fire | fires at 03:00 |
| `30 1 * * *` on a day clocks go back from 02:00 to 01:00 | fires twice, an hour apart | fires once, the first time |
| `0,30 2 * * *` on a day clocks go forward from 02:00 to 03:00 | doesn't fire | fires once, at 03:00 |

Schedules whose minute or hour field starts with `*`, such as `*/15 * * * *`
or `@hourly`, are unchanged: they fire at every instant their fields allow,
so not in a skipped period, and in each pass through a repeated one.

`Dialect::quartz()` now follows Quartz: a skipped fire time doesn't happen,
and a repeated one happens only the last time, for every schedule.

To keep the behavior of 0.19, build a dialect with
`.skipped_times(SkippedTimes::Skip)` and
`.repeated_times(RepeatedTimes::EachPass)`.

### Added

- `SkippedTimes`, `RepeatedTimes` and `ClockChangeScope`, builder options for
  what happens to fire times when clocks change: whether a skipped fire time
  is dropped or fires when the clocks go forward, which passes of a repeated
  time fire, and whether the rules apply to every schedule or only to fixed
  times of day ([#183]).

### Changed

- A field can't contain whitespace, in any dialect: `MON - FRI` and
  `1, 15` are errors, as they are in cronie and Quartz. Write `MON-FRI` and
  `1,15`. Such an expression was read as if the spaces weren't there, and is
  now always an error, never a different schedule. `Dialect::crontab()` and
  `Dialect::quartz()` accepted it too, though they follow implementations
  that don't ([#181], [#184]).
- `Schedule::includes` agrees with the fire times around clock changes: a
  pass that the rules leave out is not a fire time, and the end of a skipped
  period is one when a skipped fire time moves there ([#183]).
- `Schedule::timeunitspec_eq` is documented: it compares the times two
  schedules fire at, which includes their rules for clock changes ([#183]).

### Fixed

- Fields that run together, as in `0 12 * *1`, are an error. It was read as
  `0 12 * * 1` ([#182]).

[#181]: https://github.com/zslayton/cron/issues/181
[#182]: https://github.com/zslayton/cron/pull/182
[#183]: https://github.com/zslayton/cron/pull/183
[#184]: https://github.com/zslayton/cron/pull/184

## 0.19.0

This release reads crontab syntax by default and adds `Dialect`, which reads
expressions with other conventions, including Quartz's. It is a breaking
release: expressions written for 0.18 need `Dialect::quartz()` or a dialect
built to match, as described below.

### The default syntax is now crontab's

`Schedule::from_str`, `TryFrom` and `Deserialize` now read expressions as a
crontab does, instead of as Quartz does ([#174]). Crontab syntax is far more widely
used, and it is what Linux, macOS, the BSDs, Kubernetes and GitHub Actions
accept.

| | 0.18 default (Quartz) | 0.19 default (crontab) |
|---|---|---|
| Fields | seconds, minutes, hours, day of month, month, day of week, optional year | minutes, hours, day of month, month, day of week |
| Days of the week | 1 to 7, Sunday is 1 | 0 to 7, Sunday is 0 or 7 |
| `1-5` in the day-of-week field | Sunday to Thursday | Monday to Friday |
| Day names such as `Mon-Fri` | unchanged | unchanged |
| `@annually`, `@midnight` | rejected | same as `@yearly`, `@daily` |
| `0 0 13 * 5` (both day fields restricted) | Friday the 13th only | every 13th and every Friday ([#141]) |

An expression with six or seven fields is now rejected with an error that
names `Dialect::quartz()`, so no 0.18 expression is silently read with a
different meaning. There are two ways to keep reading 0.18 expressions:

- `Dialect::quartz()` reads Quartz's syntax exactly. Quartz requires `?` in
  exactly one of the day-of-month and day-of-week fields, accepts only
  three-letter names, and has no shortcuts such as `@daily`, so some 0.18
  expressions need small changes, such as `0 0 12 * * *` becoming
  `0 0 12 * * ?`:

  ```rust
  let schedule = Dialect::quartz().parse("0 30 9 ? * 2-6")?;
  ```

- A dialect with Quartz's fields and numbering reads every 0.18 expression
  unchanged, with the same meaning:

  ```rust
  let like_0_18 = Dialect::builder()
      .seconds(Presence::Required)
      .years(Presence::Optional)
      .weekday_numbering(WeekdayNumbering::SundayIsOne)
      .day_matching(DayMatching::Both)
      .build();
  let schedule = like_0_18.parse("0 0 12 * * *")?;
  ```

### Added

- `Dialect`, which states the conventions an expression is read with, built
  with `Dialect::builder()`: whether expressions have a seconds field and a
  year field (`Presence::Forbidden`, `Optional` or `Required`) and how the
  days of the week are numbered (`WeekdayNumbering`) ([#173]). Dialects built
  this way accept every syntax whose meaning is unambiguous, as the default
  does.
- `Dialect::crontab()` and `Dialect::quartz()`, which follow cronie's crontab
  parser and Quartz's `CronExpression` exactly, rejecting syntax those
  implementations don't accept: for a crontab, `?`, names longer than three
  letters, and a step after a single value such as `5/10`; for Quartz, a
  missing or extra `?` in the day fields, names longer than three letters,
  and shortcuts ([#176]).
- `DayMatching`, a builder option for how the day-of-month and day-of-week
  fields combine. With `DayMatching::Either`, the default for crontab syntax,
  a day matching either field fires when both fields restrict the days, as
  in every crontab: `0 0 13 * 5` fires on every 13th and every Friday. As in
  cronie, a field that starts with `*` or `?` doesn't restrict the days,
  even with a step, so `0 0 */2 * 1` fires only on Mondays that fall on odd
  days. `DayMatching::Both` requires both fields to match, as Spring,
  Cronos and fcron do by default; it is the rule of 0.18 and of
  `Dialect::quartz()` ([#141]).
- In crontab numbering, a day-of-week range that ends with 0 ends with
  Sunday, so `5-0` and `fri-sun` run from Friday to Sunday, as in cronie
  ([#176]).
- `@annually` and `@midnight`, synonyms for `@yearly` and `@daily` ([#174]).
- With the `serde` feature, the `cron::serde` module:
  `#[serde(with = "cron::serde::quartz")]` reads a field with
  `Dialect::quartz()`, and `Dialect` implements `DeserializeSeed` for any
  other dialect ([#175]).

### Changed

- `Schedule::days_of_week()` returns a `WeekdaySet` of `jiff::civil::Weekday`
  values instead of day numbers, so it means the same thing in every
  dialect. It offers `includes`, `iter` (Sunday to Saturday, from either
  end), `count` and `is_all` ([#175]).
- Error messages for invalid field values are plain sentences, and an
  expression with the wrong number of fields gets an error naming the counts
  allowed ([#173]).
- `@reboot` gets an error explaining that it names no times ([#174]).
- Two schedules read from the same expression are no longer equal if their
  dialects make it name different times ([#179]).

[#141]: https://github.com/zslayton/cron/issues/141
[#173]: https://github.com/zslayton/cron/pull/173
[#174]: https://github.com/zslayton/cron/pull/174
[#175]: https://github.com/zslayton/cron/pull/175
[#176]: https://github.com/zslayton/cron/pull/176
[#179]: https://github.com/zslayton/cron/pull/179

## 0.18.0

This release moves the crate from chrono to [jiff](https://docs.rs/jiff),
redesigns iteration, and extends the supported years to 3000. It is a
breaking release; see [Migrating from 0.17](#migrating-from-017).

### Breaking changes

- **Built on jiff instead of chrono** ([#167]). Schedules take and return
  `jiff::ZonedDateTime` values, and `upcoming` takes a `jiff::tz::TimeZone`.
  chrono is no longer a dependency. The README shows how to convert chrono
  values at the boundary.
- **New iteration API** ([#168]):
  - `fire_times(range)` returns the fire times within any range of
    `ZonedDateTime`s, as a `FireTimes` iterator that can be iterated from
    either end. Ranges follow the usual conventions: `start..` includes
    `start`, `..end` excludes `end`, and `..=end` includes it.
  - `before(t)` is new: the fire times strictly before `t`, latest first.
  - `after(t)` and `upcoming(time_zone)` go forward only. Their iterator no
    longer implements `DoubleEndedIterator`, whose contract it broke
    ([#106]): `next_back` walked backward from the start instead of from
    the end of the same sequence. Code that called `.rev()` on them no
    longer compiles; use `before(t)` instead.
  - `after` and `before` accept a `ZonedDateTime` or a reference to one.
  - Iterators own their schedule, so they have no lifetime. `after_owned`,
    `upcoming_owned` and `OwnedScheduleIterator` are removed, and
    `ScheduleIterator` has no type parameters.
- **`includes` takes a reference:** `includes(&ZonedDateTime)`.
- **Years from 1970 to 3000** ([#170], [#171]). Schedules used to end with
  2100. Expressions can now name any year up to 3000, a year field of `*`
  (or none) covers every year up to 3000, and year steps without an end,
  such as `2024/4`, run up to 3000. For `*`, `years()` now reports 1970 to
  3000.
- **Rust 1.87 or newer is required** ([#162]).

### Fixed

- In time zones where clocks go back by more than one hour, a search
  starting in the first pass of the repeated period could skip fire times
  in the second pass. For example, in Antarctica/Troll, which goes back two
  hours, an hourly schedule starting at 02:30 +02:00 returned 02:00 +00:00
  instead of 01:00 +00:00 ([#166]).

### Performance

- Searches are 50–70% faster, and `includes` is about 80% faster ([#169]).
- Cloning a `Schedule` no longer allocates. A `Schedule` is 72 bytes, down
  from 192 bytes plus heap allocations ([#169], [#171]).
- Parsing is about 30% faster for most expressions ([#169]). Expressions
  with an open-ended year step, such as `2018/2`, parse at about the same
  speed as before, since the step now runs to 3000 instead of 2100.

### Other changes

- Dependencies: winnow 1.0 ([#165]) and phf 0.14 ([#164]). `once_cell` is no
  longer a dependency.
- Golden-file and brute-force reference tests cover the search, including
  daylight-saving transitions ([#161]), and benchmarks cover parsing and
  searching ([#169]).

### Migrating from 0.17

| 0.17 | 0.18 |
|---|---|
| `schedule.upcoming(Utc)` | `schedule.upcoming(TimeZone::UTC)` |
| `schedule.upcoming(Local)` | `schedule.upcoming(TimeZone::system())` |
| `schedule.after(&t)` | `schedule.after(&t)`, with `t` a `ZonedDateTime` |
| `schedule.after(&t).rev()` | `schedule.before(&t)` |
| `schedule.upcoming(tz).next_back()` | `schedule.before(now).next()` |
| `schedule.after_owned(t)` | `schedule.after(t)` |
| `schedule.includes(t)` | `schedule.includes(&t)` |
| `ScheduleIterator<'a, Z>`, `OwnedScheduleIterator<Z>` | `ScheduleIterator`, or `FireTimes` for ranges |

To include a starting time that is itself a fire time, use a range:
`schedule.fire_times(&t..)` going forward, or `schedule.fire_times(..=&t).rev()`
going backward.

[#106]: https://github.com/zslayton/cron/issues/106
[#161]: https://github.com/zslayton/cron/pull/161
[#162]: https://github.com/zslayton/cron/pull/162
[#164]: https://github.com/zslayton/cron/pull/164
[#165]: https://github.com/zslayton/cron/pull/165
[#166]: https://github.com/zslayton/cron/pull/166
[#167]: https://github.com/zslayton/cron/pull/167
[#168]: https://github.com/zslayton/cron/pull/168
[#169]: https://github.com/zslayton/cron/pull/169
[#170]: https://github.com/zslayton/cron/pull/170
[#171]: https://github.com/zslayton/cron/pull/171
