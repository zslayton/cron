# Changelog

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
