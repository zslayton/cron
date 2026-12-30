#[cfg(test)]
mod tests {
    use cron::{DayMatching, Dialect, Presence, Schedule, TimeUnitSpec, WeekdayNumbering};
    use jiff::civil::date;
    use jiff::tz::TimeZone;
    use jiff::{SignedDuration, Timestamp, ZonedDateTime};
    use std::ops::Bound::{self, Excluded, Included};
    use std::str::FromStr;

    /// Not `Dialect::quartz()`: Quartz's fields and day numbering, read
    /// leniently, so `?` is optional, as in versions 0.18 and earlier. These
    /// tests are about schedules, not about Quartz's syntax rules.
    fn lenient_quartz() -> Dialect {
        Dialect::builder()
            .seconds(Presence::Required)
            .years(Presence::Optional)
            .weekday_numbering(WeekdayNumbering::SundayIsOne)
            .day_matching(DayMatching::Both)
            .build()
    }

    /// A date and time in UTC.
    fn utc(year: i16, month: i8, day: i8, hour: i8, minute: i8, second: i8) -> ZonedDateTime {
        local(&TimeZone::UTC, year, month, day, hour, minute, second)
    }

    /// A local date and time in `time_zone`. Panics if it is ambiguous or does
    /// not exist there.
    fn local(
        time_zone: &TimeZone,
        year: i16,
        month: i8,
        day: i8,
        hour: i8,
        minute: i8,
        second: i8,
    ) -> ZonedDateTime {
        time_zone
            .to_ambiguous_zoned_datetime(date(year, month, day).at(hour, minute, second, 0))
            .unambiguous()
            .unwrap()
    }

    fn now_utc() -> ZonedDateTime {
        Timestamp::now().to_zoned_datetime(TimeZone::UTC)
    }

    /// Formats a date and time as RFC 3339 with its UTC offset, as in
    /// `2022-11-06T01:00:00-07:00`.
    fn rfc3339(t: &ZonedDateTime) -> String {
        t.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
    }

    #[test]
    fn test_readme() {
        let expression = "30   9,12,15     1,15       May-Aug       *";
        let schedule = Schedule::from_str(expression).unwrap();
        println!("README: Upcoming fire times for '{}':", expression);
        for datetime in schedule.upcoming(TimeZone::UTC).take(10) {
            println!("README: -> {}", datetime);
        }
    }

    #[test]
    fn test_anything_goes() {
        let expression = "* * * * * * *";
        let schedule = lenient_quartz().parse(expression).unwrap();
        println!("All stars: Upcoming fire times for '{}':", expression);
        for datetime in schedule.upcoming(TimeZone::UTC).take(10) {
            println!("All stars: -> {}", datetime);
        }
    }

    #[test]
    fn test_parse_with_year() {
        let expression = "1 2 3 4 5 6 2015";
        assert!(lenient_quartz().parse(expression).is_ok());
    }

    #[test]
    fn test_parse_with_seconds_list() {
        let expression = "1,30,40 2 3 4 5 Mon-Fri";
        assert!(lenient_quartz().parse(expression).is_ok());
    }

    #[test]
    fn test_parse_with_lists() {
        let expression = "1 2,17,51 1-3,6,9-11 4,29 2,3,7 Tues";
        let schedule = lenient_quartz().parse(expression).unwrap();
        let mut date = now_utc();
        println!("Fire times for {}:", expression);
        for _ in 0..20 {
            date = schedule.after(date).next().expect("No further dates!");
            println!("-> {}", date);
        }
    }

    #[test]
    fn test_upcoming_iterator() {
        let expression = "0 2,17,51 1-3,6,9-11 4,29 2,3,7 Wed";
        let schedule = lenient_quartz().parse(expression).unwrap();
        println!("Upcoming fire times for '{}':", expression);
        for datetime in schedule.upcoming(TimeZone::UTC).take(12) {
            println!("-> {}", datetime);
        }
    }

    #[test]
    fn test_parse_without_year() {
        let expression = "1 2 3 4 5 6";
        assert!(lenient_quartz().parse(expression).is_ok());
    }

    #[test]
    fn test_parse_too_many_fields() {
        let expression = "1 2 3 4 5 6 7 8 9 2019";
        assert!(lenient_quartz().parse(expression).is_err());
    }

    #[test]
    fn test_not_enough_fields() {
        let expression = "1 2 3 2019";
        assert!(lenient_quartz().parse(expression).is_err());
    }

    #[test]
    fn test_next_utc() {
        let expression = "1 2 3 4 10 Fri";
        let schedule = lenient_quartz().parse(expression).unwrap();
        let next = schedule
            .upcoming(TimeZone::UTC)
            .next()
            .expect("There was no upcoming fire time.");
        println!("Next fire time: {}", rfc3339(&next));
    }

    #[test]
    fn test_prev_utc() {
        let expression = "1 2 3 4 10 Fri";
        let schedule = lenient_quartz().parse(expression).unwrap();
        let prev = schedule
            .before(now_utc())
            .next()
            .expect("There was no previous fire time.");
        println!("Previous fire time: {}", rfc3339(&prev));
    }

    #[test]
    fn test_yearly() {
        let expression = "@yearly";
        let schedule = lenient_quartz()
            .parse(expression)
            .expect("Failed to parse @yearly.");
        let starting_date = utc(2017, 6, 15, 14, 29, 36);
        let mut events = schedule.after(starting_date);
        assert_eq!(utc(2018, 1, 1, 0, 0, 0), events.next().unwrap());
        assert_eq!(utc(2019, 1, 1, 0, 0, 0), events.next().unwrap());
        assert_eq!(utc(2020, 1, 1, 0, 0, 0), events.next().unwrap());
    }

    #[test]
    fn test_monthly() {
        let expression = "@monthly";
        let schedule = lenient_quartz()
            .parse(expression)
            .expect("Failed to parse @monthly.");
        let starting_date = utc(2017, 10, 15, 14, 29, 36);
        let mut events = schedule.after(starting_date);
        assert_eq!(utc(2017, 11, 1, 0, 0, 0), events.next().unwrap());
        assert_eq!(utc(2017, 12, 1, 0, 0, 0), events.next().unwrap());
        assert_eq!(utc(2018, 1, 1, 0, 0, 0), events.next().unwrap());
    }

    #[test]
    fn test_weekly() {
        let expression = "@weekly";
        let schedule = lenient_quartz()
            .parse(expression)
            .expect("Failed to parse @weekly.");
        let starting_date = utc(2016, 12, 23, 14, 29, 36);
        let mut events = schedule.after(starting_date);
        assert_eq!(utc(2016, 12, 25, 0, 0, 0), events.next().unwrap());
        assert_eq!(utc(2017, 1, 1, 0, 0, 0), events.next().unwrap());
        assert_eq!(utc(2017, 1, 8, 0, 0, 0), events.next().unwrap());
    }

    #[test]
    fn test_daily() {
        let expression = "@daily";
        let schedule = lenient_quartz()
            .parse(expression)
            .expect("Failed to parse @daily.");
        let starting_date = utc(2016, 12, 29, 14, 29, 36);
        let mut events = schedule.after(starting_date);
        assert_eq!(utc(2016, 12, 30, 0, 0, 0), events.next().unwrap());
        assert_eq!(utc(2016, 12, 31, 0, 0, 0), events.next().unwrap());
        assert_eq!(utc(2017, 1, 1, 0, 0, 0), events.next().unwrap());
    }

    #[test]
    fn test_hourly() {
        let expression = "@hourly";
        let schedule = lenient_quartz()
            .parse(expression)
            .expect("Failed to parse @hourly.");
        let starting_date = utc(2017, 2, 25, 22, 29, 36);
        let mut events = schedule.after(starting_date);
        assert_eq!(utc(2017, 2, 25, 23, 0, 0), events.next().unwrap());
        assert_eq!(utc(2017, 2, 26, 0, 0, 0), events.next().unwrap());
        assert_eq!(utc(2017, 2, 26, 1, 0, 0), events.next().unwrap());
    }

    #[test]
    fn test_step_schedule() {
        let expression = "0/20 0/5 0 1 1 * *";
        let schedule = lenient_quartz()
            .parse(expression)
            .expect("Failed to parse expression.");
        let starting_date = utc(2017, 6, 15, 14, 29, 36);
        let mut events = schedule.after(starting_date);

        assert_eq!(utc(2018, 1, 1, 0, 0, 0), events.next().unwrap());
        assert_eq!(utc(2018, 1, 1, 0, 0, 20), events.next().unwrap());
        assert_eq!(utc(2018, 1, 1, 0, 0, 40), events.next().unwrap());

        assert_eq!(utc(2018, 1, 1, 0, 5, 0), events.next().unwrap());
        assert_eq!(utc(2018, 1, 1, 0, 5, 20), events.next().unwrap());
        assert_eq!(utc(2018, 1, 1, 0, 5, 40), events.next().unwrap());

        assert_eq!(utc(2018, 1, 1, 0, 10, 0), events.next().unwrap());
        assert_eq!(utc(2018, 1, 1, 0, 10, 20), events.next().unwrap());
        assert_eq!(utc(2018, 1, 1, 0, 10, 40), events.next().unwrap());
    }

    #[test]
    fn test_invalid_step() {
        let expression = "0/0 * * * *";
        assert!(lenient_quartz().parse(expression).is_err());
    }

    #[test]
    fn test_time_unit_spec_years() {
        let expression = "* * * * * * 2015-2044";
        let schedule = lenient_quartz()
            .parse(expression)
            .expect("Failed to parse expression.");

        // Membership
        assert!(schedule.years().includes(2031));
        assert!(!schedule.years().includes(1969));

        // Number of years specified
        assert_eq!(30, schedule.years().count());

        // Iterator
        let mut years_iter = schedule.years().iter();
        assert_eq!(Some(2015), years_iter.next());
        assert_eq!(Some(2016), years_iter.next());
        // ...

        // Range Iterator
        let mut five_year_plan = schedule.years().range((Included(2017), Excluded(2017 + 5)));
        assert_eq!(Some(2017), five_year_plan.next());
        assert_eq!(Some(2018), five_year_plan.next());
        assert_eq!(Some(2019), five_year_plan.next());
        assert_eq!(Some(2020), five_year_plan.next());
        assert_eq!(Some(2021), five_year_plan.next());
        assert_eq!(None, five_year_plan.next());
    }

    #[test]
    fn test_time_unit_spec_months() {
        let expression = "* * * * 5-8 * *";
        let schedule = lenient_quartz()
            .parse(expression)
            .expect("Failed to parse expression.");

        // Membership
        assert!(!schedule.months().includes(4));
        assert!(schedule.months().includes(6));

        // Iterator
        let mut summer = schedule.months().iter();
        assert_eq!(Some(5), summer.next());
        assert_eq!(Some(6), summer.next());
        assert_eq!(Some(7), summer.next());
        assert_eq!(Some(8), summer.next());
        assert_eq!(None, summer.next());

        // Number of months specified
        assert_eq!(4, schedule.months().count());

        // Range Iterator
        let mut first_half_of_summer = schedule.months().range((Included(1), Included(6)));
        assert_eq!(Some(5), first_half_of_summer.next());
        assert_eq!(Some(6), first_half_of_summer.next());
        assert_eq!(None, first_half_of_summer.next());
    }

    #[test]
    fn test_time_unit_spec_days_of_month() {
        let expression = "* * * 1,15 * * *";
        let schedule = lenient_quartz()
            .parse(expression)
            .expect("Failed to parse expression.");
        // Membership
        assert!(schedule.days_of_month().includes(1));
        assert!(!schedule.days_of_month().includes(7));

        // Iterator
        let mut paydays = schedule.days_of_month().iter();
        assert_eq!(Some(1), paydays.next());
        assert_eq!(Some(15), paydays.next());
        assert_eq!(None, paydays.next());

        // Number of years specified
        assert_eq!(2, schedule.days_of_month().count());

        // Range Iterator
        let mut mid_month_paydays = schedule.days_of_month().range((Included(5), Included(25)));
        assert_eq!(Some(15), mid_month_paydays.next());
        assert_eq!(None, mid_month_paydays.next());
    }

    #[test]
    fn test_first_ordinals_not_in_set_1() {
        let schedule = lenient_quartz().parse("0 0/10 * * * * *").unwrap();
        let start_time_1 = utc(2017, 10, 24, 0, 0, 59);
        let next_time_1 = schedule.after(start_time_1).next().unwrap();

        let start_time_2 = utc(2017, 10, 24, 0, 1, 0);
        let next_time_2 = schedule.after(start_time_2).next().unwrap();
        assert_eq!(next_time_1, next_time_2);
    }

    #[test]
    fn test_first_ordinals_not_in_set_2() {
        let schedule_1 = lenient_quartz().parse("00 00 23 * * * *").unwrap();
        let start_time = utc(2018, 11, 15, 22, 30, 0);
        let next_time_1 = schedule_1.after(&start_time).next().unwrap();

        let schedule_2 = lenient_quartz().parse("00 00 * * * * *").unwrap();
        let next_time_2 = schedule_2.after(&start_time).next().unwrap();
        assert_eq!(next_time_1, next_time_2);
    }

    #[test]
    fn test_period_values_any_dom() {
        let schedule = lenient_quartz().parse("0 0 0 ? * *").unwrap();
        let schedule_tz = TimeZone::get("Europe/London").unwrap();
        let dt = local(&schedule_tz, 2020, 9, 17, 0, 0, 0);
        let mut schedule_iter = schedule.after(dt);
        assert_eq!(
            local(&schedule_tz, 2020, 9, 18, 0, 0, 0),
            schedule_iter.next().unwrap()
        );
    }

    #[test]
    fn test_period_values_any_dow() {
        let schedule = lenient_quartz().parse("0 0 0 * * ?").unwrap();
        let schedule_tz = TimeZone::get("Europe/London").unwrap();
        let dt = local(&schedule_tz, 2020, 9, 17, 0, 0, 0);
        let mut schedule_iter = schedule.after(dt);
        assert_eq!(
            local(&schedule_tz, 2020, 9, 18, 0, 0, 0),
            schedule_iter.next().unwrap()
        );
    }

    #[test]
    fn test_period_values_all_seconds() {
        let schedule = lenient_quartz().parse("*/17 * * * * ?").unwrap();
        let schedule_tz = TimeZone::get("Europe/London").unwrap();
        let dt = local(&schedule_tz, 2020, 1, 1, 0, 0, 0);
        let mut schedule_iter = schedule.after(dt);
        let expected_values = [
            local(&schedule_tz, 2020, 1, 1, 0, 0, 17),
            local(&schedule_tz, 2020, 1, 1, 0, 0, 34),
            local(&schedule_tz, 2020, 1, 1, 0, 0, 51),
            local(&schedule_tz, 2020, 1, 1, 0, 1, 0),
            local(&schedule_tz, 2020, 1, 1, 0, 1, 17),
            local(&schedule_tz, 2020, 1, 1, 0, 1, 34),
        ];
        for expected_value in expected_values.iter() {
            assert_eq!(*expected_value, schedule_iter.next().unwrap());
        }
    }

    #[test]
    fn test_period_values_range() {
        let schedule = lenient_quartz().parse("0 0 0 1 1-4/2 ?").unwrap();
        let schedule_tz = TimeZone::get("Europe/London").unwrap();
        let dt = local(&schedule_tz, 2020, 1, 1, 0, 0, 0);
        let mut schedule_iter = schedule.after(dt);
        let expected_values = [
            local(&schedule_tz, 2020, 3, 1, 0, 0, 0),
            local(&schedule_tz, 2021, 1, 1, 0, 0, 0),
            local(&schedule_tz, 2021, 3, 1, 0, 0, 0),
            local(&schedule_tz, 2022, 1, 1, 0, 0, 0),
        ];
        for expected_value in expected_values.iter() {
            assert_eq!(*expected_value, schedule_iter.next().unwrap());
        }
    }

    #[test]
    fn test_period_values_range_hours() {
        let schedule = lenient_quartz().parse("0 0 10-12/2 * * ?").unwrap();
        let schedule_tz = TimeZone::get("Europe/London").unwrap();
        let dt = local(&schedule_tz, 2020, 1, 1, 0, 0, 0);
        let mut schedule_iter = schedule.after(dt);
        let expected_values = [
            local(&schedule_tz, 2020, 1, 1, 10, 0, 0),
            local(&schedule_tz, 2020, 1, 1, 12, 0, 0),
            local(&schedule_tz, 2020, 1, 2, 10, 0, 0),
            local(&schedule_tz, 2020, 1, 2, 12, 0, 0),
        ];
        for expected_value in expected_values.iter() {
            assert_eq!(*expected_value, schedule_iter.next().unwrap());
        }
    }

    #[test]
    fn test_period_values_range_days() {
        let schedule = lenient_quartz().parse("0 0 0 1-31/10 * ?").unwrap();
        let schedule_tz = TimeZone::get("Europe/London").unwrap();
        let dt = local(&schedule_tz, 2020, 1, 1, 0, 0, 0);
        let mut schedule_iter = schedule.after(dt);
        let expected_values = [
            local(&schedule_tz, 2020, 1, 11, 0, 0, 0),
            local(&schedule_tz, 2020, 1, 21, 0, 0, 0),
            local(&schedule_tz, 2020, 1, 31, 0, 0, 0),
            local(&schedule_tz, 2020, 2, 1, 0, 0, 0),
            local(&schedule_tz, 2020, 2, 11, 0, 0, 0),
            local(&schedule_tz, 2020, 2, 21, 0, 0, 0),
            local(&schedule_tz, 2020, 3, 1, 0, 0, 0),
        ];
        for expected_value in expected_values.iter() {
            assert_eq!(*expected_value, schedule_iter.next().unwrap());
        }
    }

    #[test]
    fn test_period_values_range_months() {
        let schedule = lenient_quartz().parse("0 0 0 1 January-June/1 *").unwrap();
        let schedule_tz = TimeZone::get("Europe/London").unwrap();
        let dt = local(&schedule_tz, 2020, 1, 1, 0, 0, 0);
        let mut schedule_iter = schedule.after(dt);
        let expected_values = [
            local(&schedule_tz, 2020, 2, 1, 0, 0, 0),
            local(&schedule_tz, 2020, 3, 1, 0, 0, 0),
            local(&schedule_tz, 2020, 4, 1, 0, 0, 0),
            local(&schedule_tz, 2020, 5, 1, 0, 0, 0),
            local(&schedule_tz, 2020, 6, 1, 0, 0, 0),
            local(&schedule_tz, 2021, 1, 1, 0, 0, 0),
        ];
        for expected_value in expected_values.iter() {
            assert_eq!(*expected_value, schedule_iter.next().unwrap());
        }
    }

    #[test]
    fn test_period_values_range_years() {
        let schedule = lenient_quartz().parse("0 0 0 1 1 ? 2020-2040/10").unwrap();
        let schedule_tz = TimeZone::get("Europe/London").unwrap();
        let dt = local(&schedule_tz, 2020, 1, 1, 0, 0, 0);
        let mut schedule_iter = schedule.after(dt);
        let expected_values = [
            local(&schedule_tz, 2030, 1, 1, 0, 0, 0),
            local(&schedule_tz, 2040, 1, 1, 0, 0, 0),
        ];
        for expected_value in expected_values.iter() {
            assert_eq!(*expected_value, schedule_iter.next().unwrap());
        }
    }

    #[test]
    fn test_period_values_point() {
        let schedule = lenient_quartz().parse("0 */21 * * * ?").unwrap();
        let schedule_tz = TimeZone::get("Europe/London").unwrap();
        let dt = local(&schedule_tz, 2020, 1, 1, 0, 0, 0);
        let mut schedule_iter = schedule.after(dt);
        let expected_values = [
            local(&schedule_tz, 2020, 1, 1, 0, 21, 0),
            local(&schedule_tz, 2020, 1, 1, 0, 42, 0),
            local(&schedule_tz, 2020, 1, 1, 1, 0, 0),
            local(&schedule_tz, 2020, 1, 1, 1, 21, 0),
            local(&schedule_tz, 2020, 1, 1, 1, 42, 0),
            local(&schedule_tz, 2020, 1, 1, 2, 0, 0),
            local(&schedule_tz, 2020, 1, 1, 2, 21, 0),
            local(&schedule_tz, 2020, 1, 1, 2, 42, 0),
        ];
        for expected_value in expected_values.iter() {
            assert_eq!(*expected_value, schedule_iter.next().unwrap());
        }
    }

    #[test]
    fn test_period_values_named_range() {
        let schedule = lenient_quartz().parse("0 0 0 1 January-April/2 ?").unwrap();
        let schedule_tz = TimeZone::get("Europe/London").unwrap();
        let dt = local(&schedule_tz, 2020, 1, 1, 0, 0, 0);
        let mut schedule_iter = schedule.after(dt);
        let expected_values = [
            local(&schedule_tz, 2020, 3, 1, 0, 0, 0),
            local(&schedule_tz, 2021, 1, 1, 0, 0, 0),
            local(&schedule_tz, 2021, 3, 1, 0, 0, 0),
            local(&schedule_tz, 2022, 1, 1, 0, 0, 0),
        ];
        for expected_value in expected_values.iter() {
            assert_eq!(*expected_value, schedule_iter.next().unwrap());
        }
    }

    #[test]
    fn test_is_all() {
        let schedule = lenient_quartz().parse("0-59 * 0-23 ?/2 1,2-4 ? *").unwrap();
        assert!(schedule.years().is_all());
        assert!(!schedule.days_of_month().is_all());
        assert!(schedule.days_of_week().is_all());
        assert!(!schedule.months().is_all());
        assert!(schedule.hours().is_all());
        assert!(schedule.minutes().is_all());
        assert!(schedule.seconds().is_all());
    }

    #[test]
    fn test_includes() {
        let schedule = lenient_quartz().parse("0 0 0 2-31/10 * ?").unwrap();
        let schedule_tz = TimeZone::get("Europe/London").unwrap();
        let included = local(&schedule_tz, 2020, 1, 12, 0, 0, 0);
        let not_included = local(&schedule_tz, 2020, 1, 11, 0, 0, 0);
        assert!(schedule.includes(&included));
        assert!(!schedule.includes(&not_included));
    }

    struct CronIterationTestCase {
        name: &'static str,
        timezone: &'static str,
        cron: &'static str,
        expected: &'static [&'static str],
    }

    fn parse_expected_in_tz(timezone: &str, expected: &str) -> ZonedDateTime {
        expected
            .parse::<Timestamp>()
            .unwrap()
            .in_tz(timezone)
            .unwrap()
    }

    fn dst_iteration_cases() -> Vec<CronIterationTestCase> {
        vec![
            CronIterationTestCase {
                name: "hourly_fall_back_los_angeles",
                timezone: "America/Los_Angeles",
                cron: "0 0 * * * * *",
                expected: &[
                    "2022-11-06T01:00:00-07:00",
                    "2022-11-06T01:00:00-08:00",
                    "2022-11-06T02:00:00-08:00",
                    "2022-11-06T03:00:00-08:00",
                    "2022-11-06T04:00:00-08:00",
                ],
            },
            CronIterationTestCase {
                name: "hourly_spring_forward_los_angeles",
                timezone: "America/Los_Angeles",
                cron: "0 0 * * * * *",
                expected: &[
                    "2022-03-13T01:00:00-08:00",
                    "2022-03-13T03:00:00-07:00",
                    "2022-03-13T04:00:00-07:00",
                    "2022-03-13T05:00:00-07:00",
                ],
            },
            CronIterationTestCase {
                name: "subhourly_fall_back_los_angeles",
                timezone: "America/Los_Angeles",
                cron: "0 0/30 * * * * *",
                expected: &[
                    "2022-11-06T01:00:00-07:00",
                    "2022-11-06T01:30:00-07:00",
                    "2022-11-06T01:00:00-08:00",
                    "2022-11-06T01:30:00-08:00",
                    "2022-11-06T02:00:00-08:00",
                    "2022-11-06T02:30:00-08:00",
                ],
            },
            CronIterationTestCase {
                name: "subhourly_spring_forward_los_angeles",
                timezone: "America/Los_Angeles",
                cron: "0 0/30 * * * * *",
                expected: &[
                    "2022-03-13T01:30:00-08:00",
                    "2022-03-13T03:00:00-07:00",
                    "2022-03-13T03:30:00-07:00",
                    "2022-03-13T04:00:00-07:00",
                ],
            },
            CronIterationTestCase {
                name: "daily_across_fall_back_los_angeles",
                timezone: "America/Los_Angeles",
                cron: "0 0 2 * * * *",
                expected: &["2022-11-06T02:00:00-08:00", "2022-11-07T02:00:00-08:00"],
            },
            CronIterationTestCase {
                name: "daily_across_spring_forward_los_angeles",
                timezone: "America/Los_Angeles",
                cron: "0 0 2 * * * *",
                expected: &["2022-03-14T02:00:00-07:00", "2022-03-15T02:00:00-07:00"],
            },
            CronIterationTestCase {
                name: "monthly_across_spring_forward_los_angeles",
                timezone: "America/Los_Angeles",
                cron: "0 0 2 13 * * *",
                expected: &["2022-04-13T02:00:00-07:00", "2022-05-13T02:00:00-07:00"],
            },
            CronIterationTestCase {
                name: "every_15_minutes_repeats_full_hour_during_fall_back",
                timezone: "Europe/Berlin",
                cron: "0 0/15 * * * * *",
                expected: &[
                    "2022-10-30T02:00:00+02:00",
                    "2022-10-30T02:15:00+02:00",
                    "2022-10-30T02:30:00+02:00",
                    "2022-10-30T02:45:00+02:00",
                    "2022-10-30T02:00:00+01:00",
                    "2022-10-30T02:15:00+01:00",
                    "2022-10-30T02:30:00+01:00",
                    "2022-10-30T02:45:00+01:00",
                    "2022-10-30T03:00:00+01:00",
                ],
            },
        ]
    }

    #[test]
    fn test_dst_iteration_cases_forward() {
        for case in dst_iteration_cases() {
            let schedule = lenient_quartz().parse(case.cron).unwrap();
            let start = parse_expected_in_tz(case.timezone, case.expected[0]);

            let mut actual = vec![rfc3339(&start)];
            actual.extend(
                schedule
                    .after(start)
                    .take(case.expected.len().saturating_sub(1))
                    .map(|dt| rfc3339(&dt)),
            );

            let expected = case
                .expected
                .iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>();
            assert_eq!(actual, expected, "forward case {}", case.name);
        }
    }

    #[test]
    fn test_dst_iteration_cases_backward() {
        for case in dst_iteration_cases() {
            let schedule = lenient_quartz().parse(case.cron).unwrap();
            let last = parse_expected_in_tz(case.timezone, case.expected[case.expected.len() - 1]);

            let mut actual = vec![rfc3339(&last)];
            actual.extend(
                schedule
                    .before(&last)
                    .take(case.expected.len().saturating_sub(1))
                    .map(|dt| rfc3339(&dt)),
            );

            let expected_reversed = case
                .expected
                .iter()
                .rev()
                .map(|x| x.to_string())
                .collect::<Vec<_>>();
            assert_eq!(actual, expected_reversed, "backward case {}", case.name);
        }
    }

    #[test]
    fn test_zero_step_is_an_error_not_a_panic() {
        // Regression test for #105: a step of zero used to panic in `step_by`.
        for expression in [
            "1/0 * * * * *",
            "0/0 * * * * *",
            "* 1/0 * * * *",
            "* * */0 * * *",
            "* * * 1-10/0 * *",
            "* * * * 1/0 *",
            "* * * * * 1/0",
            "0 0 0 1 1 * 2020/0",
        ] {
            let result = std::panic::catch_unwind(|| lenient_quartz().parse(expression));
            assert!(
                matches!(result, Ok(Err(_))),
                "{expression:?} should be rejected without panicking"
            );
        }
    }

    #[test]
    fn test_after_is_strictly_increasing_across_repeated_hour() {
        // Regression test for #156: in Africa/Ceuta the clock went back from
        // 03:00 +02:00 to 02:00 +01:00 on 2019-10-27. The two passes through
        // the repeated hour must not be interleaved.
        let start =
            utc(2019, 10, 26, 1, 0, 0).with_time_zone(TimeZone::get("Africa/Ceuta").unwrap());
        let end = utc(2019, 10, 28, 1, 0, 0);
        let schedule = lenient_quartz().parse("0 */15 * * * *").unwrap();
        let times: Vec<_> = schedule.after(start).take_while(|t| *t <= end).collect();

        // 48 elapsed hours, four times per hour, with no gaps or duplicates.
        assert_eq!(times.len(), 48 * 4);
        for w in times.windows(2) {
            assert_eq!(
                w[1].timestamp().duration_since(w[0].timestamp()),
                SignedDuration::from_mins(15)
            );
        }
        if let Some(i) = times.windows(2).position(|w| w[1] <= w[0]) {
            panic!("{} is followed by {}", times[i], times[i + 1]);
        }

        // Both passes through 02:xx are present: first +02:00, then +01:00.
        let repeated: Vec<_> = times
            .iter()
            .filter(|t| t.date() == date(2019, 10, 27))
            .filter(|t| t.hour() == 2)
            .map(rfc3339)
            .collect();
        assert_eq!(
            repeated,
            [
                "2019-10-27T02:00:00+02:00",
                "2019-10-27T02:15:00+02:00",
                "2019-10-27T02:30:00+02:00",
                "2019-10-27T02:45:00+02:00",
                "2019-10-27T02:00:00+01:00",
                "2019-10-27T02:15:00+01:00",
                "2019-10-27T02:30:00+01:00",
                "2019-10-27T02:45:00+01:00",
            ]
        );
    }

    #[test]
    fn test_fire_times_range_bounds() {
        let schedule = lenient_quartz().parse("0 0 * * * *").unwrap();
        let t = |hour| utc(2021, 6, 15, hour, 0, 0);
        let hours = |times: Vec<ZonedDateTime>| times.iter().map(|t| t.hour()).collect::<Vec<_>>();

        // `start..end` includes a start that is a fire time and excludes the end.
        assert_eq!(
            hours(schedule.fire_times(t(10)..t(13)).collect()),
            [10, 11, 12]
        );
        assert_eq!(
            hours(schedule.fire_times(t(10)..=t(13)).collect()),
            [10, 11, 12, 13]
        );
        // Iterating from the back yields the same fire times, latest first.
        assert_eq!(
            hours(schedule.fire_times(t(10)..t(13)).rev().collect()),
            [12, 11, 10]
        );
        // `..=end` includes the end: the most recent fire time up to and
        // including it.
        assert_eq!(schedule.fire_times(..=t(13)).next_back(), Some(t(13)));
        assert_eq!(schedule.fire_times(..t(13)).next_back(), Some(t(12)));
        // A pair of bounds can exclude the start.
        let range = (Bound::Excluded(t(10)), Bound::Included(t(12)));
        assert_eq!(hours(schedule.fire_times(range).collect()), [11, 12]);
        // An empty or inverted range has no fire times.
        assert_eq!(schedule.fire_times(t(10)..t(10)).next(), None);
        assert_eq!(schedule.fire_times(t(12)..t(10)).next_back(), None);
    }

    #[test]
    fn test_fire_times_unbounded() {
        let schedule = lenient_quartz().parse("0 0 0 1 1 * 2000-2002").unwrap();
        let years = |times: Vec<ZonedDateTime>| times.iter().map(|t| t.year()).collect::<Vec<_>>();
        // A range without bounds yields every fire time, in UTC.
        let all: Vec<_> = schedule.fire_times(..).collect();
        assert_eq!(years(all.clone()), [2000, 2001, 2002]);
        assert!(all.iter().all(|t| t.time_zone() == &TimeZone::UTC));
        assert_eq!(
            years(schedule.fire_times(..).rev().collect()),
            [2002, 2001, 2000]
        );
        // A range without an end still has a last fire time.
        let start = utc(2000, 6, 1, 0, 0, 0);
        assert_eq!(
            schedule.fire_times(start..).next_back(),
            Some(utc(2002, 1, 1, 0, 0, 0))
        );
        // Searches end with 3000.
        let schedule = lenient_quartz().parse("0 0 0 1 1 * *").unwrap();
        assert_eq!(
            schedule.fire_times(..).next_back(),
            Some(utc(3000, 1, 1, 0, 0, 0))
        );
        assert_eq!(
            schedule.fire_times(..).next(),
            Some(utc(1970, 1, 1, 0, 0, 0))
        );
    }

    #[test]
    fn test_fire_times_time_zone() {
        let schedule = lenient_quartz().parse("0 0 12 * * *").unwrap();
        let paris = TimeZone::get("Europe/Paris").unwrap();
        let start = local(&paris, 2021, 6, 15, 0, 0, 0);
        let end = utc(2021, 6, 17, 0, 0, 0);
        // The start of the range decides the time zone: noon in Paris.
        let times: Vec<_> = schedule
            .fire_times(&start..&end)
            .map(|t| rfc3339(&t))
            .collect();
        assert_eq!(
            times,
            ["2021-06-15T12:00:00+02:00", "2021-06-16T12:00:00+02:00"]
        );
        // Without a start, the end decides: noon in UTC.
        let times: Vec<_> = schedule
            .fire_times(..end)
            .rev()
            .take(1)
            .map(|t| rfc3339(&t))
            .collect();
        assert_eq!(times, ["2021-06-16T12:00:00+00:00"]);
    }

    #[test]
    fn test_fire_times_within_repeated_hour() {
        // In Europe/Paris, 02:00 to 03:00 occurred twice on 2021-10-31:
        // first at +02:00, then at +01:00. Bounds compare instants, so a
        // range can start in the first pass and end in the second.
        let paris = TimeZone::get("Europe/Paris").unwrap();
        let schedule = lenient_quartz().parse("0 0/20 * * * *").unwrap();
        let at = |s: &str| {
            s.parse::<Timestamp>()
                .unwrap()
                .to_zoned_datetime(paris.clone())
        };
        let start = at("2021-10-31T02:40:00+02:00");
        let end = at("2021-10-31T02:20:00+01:00");
        let expected = [
            "2021-10-31T02:40:00+02:00",
            "2021-10-31T02:00:00+01:00",
            "2021-10-31T02:20:00+01:00",
        ];
        let forward: Vec<_> = schedule
            .fire_times(&start..=&end)
            .map(|t| rfc3339(&t))
            .collect();
        assert_eq!(forward, expected);
        let mut backward: Vec<_> = schedule
            .fire_times(start..=end)
            .rev()
            .map(|t| rfc3339(&t))
            .collect();
        backward.reverse();
        assert_eq!(backward, expected);
    }

    #[test]
    fn test_year_limits() {
        // Expressions can name years from 1970 to 3000.
        assert!(lenient_quartz().parse("0 0 0 1 1 * 3000").is_ok());
        assert!(lenient_quartz().parse("0 0 0 1 1 * 3001").is_err());
        assert!(lenient_quartz().parse("0 0 0 1 1 * 1969").is_err());
        let named = lenient_quartz().parse("0 0 0 1 1 * 2980/5").unwrap();
        assert_eq!(named.years().iter().next_back(), Some(3000));
        assert!(!named.years().is_all());

        // A year field of `*`, none, or every year named, covers every year
        // from 1970 to 3000.
        let any_year = lenient_quartz().parse("0 0 0 1 1 *").unwrap();
        for expression in ["0 0 0 1 1 * *", "0 0 0 1 1 *", "0 0 0 1 1 * 1970-3000"] {
            let schedule = lenient_quartz().parse(expression).unwrap();
            let years = schedule.years();
            assert!(years.is_all(), "{expression}");
            assert_eq!(years.count(), 3000 - 1970 + 1);
            assert!(years.includes(3000) && !years.includes(3001));
            assert_eq!(years.iter().next(), Some(1970));
            assert_eq!(years.iter().next_back(), Some(3000));
            assert!(years.range(2999..).eq([2999, 3000]));
            assert!(schedule.timeunitspec_eq(&any_year), "{expression}");
        }
    }
}
