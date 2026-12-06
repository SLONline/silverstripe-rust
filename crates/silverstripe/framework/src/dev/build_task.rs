//! SilverStripe\Dev\BuildTask – a PolyCommand run as `sake tasks:<name>` or `dev/tasks/<name>`

use chrono::{Datelike, NaiveDateTime, Timelike};

use crate::cli::console::Input;
use crate::dev::command::dev_command::SUCCESS;
use crate::orm::DataStore;
use crate::poly_execution::poly_command::PolyCommand;
use crate::poly_execution::poly_output::PolyOutput;

/// `SilverStripe\Dev\BuildTask`: a task of `dev/tasks` / `sake tasks:<name>`
pub trait BuildTask: PolyCommand {
    /// the PHP class (orders the tasks as ClassInfo::subclassesFor(BuildTask::class) does)
    fn class_name(&self) -> &'static str;
    /// `static::$commandName` (getNameWithoutNamespace())
    fn command_name(&self) -> &'static str;
    /// `$title` (getTitle() falls back to the class name)
    fn title(&self) -> &'static str;
    /// `execute($input, $output)`: runs the task; the exit code (`SUCCESS`, `FAILURE`, …)
    fn execute(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32;
    /// isEnabled(): `is_enabled` config
    fn is_enabled(&self) -> bool {
        true
    }

    /// BuildTask::run(): "Running task", execute(), "completed successfully in …"
    fn build_task_run(&self, ds: &DataStore, input: &Input, output: &mut PolyOutput) -> i32 {
        let title = self.get_title();
        output.write_for_ansi(&[&format!("<options=bold>Running task '{title}'</>")], true);
        output.write_for_html(&[&format!("<h1>Running task '{title}'</h1>")], false);
        let before = crate::view::dbfield::now();
        let exit_code = self.execute(ds, input, output);
        let after = crate::view::dbfield::now();
        let mut message = format!("Task '{title}' ");
        message.push_str(if exit_code == SUCCESS { "completed successfully" } else { "failed" });
        message.push_str(&format!(" in {}", get_time_between(before, after)));
        output.writeln(&["", &format!("<options=bold>{message}</>")]);
        exit_code
    }
}

/// BuildTask::getName(): "tasks:" + getNameWithoutNamespace()
pub fn task_name(task: &dyn BuildTask) -> String {
    format!("tasks:{}", task.command_name())
}

/// DBDatetime::getTimeBetween() with the en translations ("one second|{count} seconds" …)
pub fn get_time_between(from: NaiveDateTime, to: NaiveDateTime) -> String {
    // DateTime::diff(): whole seconds, calendar years/months/days
    let (from, to, _) = if to >= from { (from, to, false) } else { (to, from, true) };
    let from = from.with_nanosecond(0).unwrap();
    let to = to.with_nanosecond(0).unwrap();
    // the most whole months that fit (PHP's `+N months` lets the day overflow into the next month), then
    // days and the time of the rest
    let add_months = |dt: NaiveDateTime, n: i32| -> NaiveDateTime {
        let total = dt.year() * 12 + dt.month0() as i32 + n;
        let first = chrono::NaiveDate::from_ymd_opt(total.div_euclid(12), total.rem_euclid(12) as u32 + 1, 1).unwrap();
        (first + chrono::Duration::days(dt.day() as i64 - 1)).and_time(dt.time())
    };
    let mut months = (to.year() - from.year()) * 12 + to.month() as i32 - from.month() as i32;
    while months > 0 && add_months(from, months) > to {
        months -= 1;
    }
    let (y, m) = (months / 12, months % 12);
    let rest = (to - add_months(from, months)).num_seconds();
    let d = rest / 86400;
    let secs = rest % 86400;
    let (h, i, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    let plural = |n: i64, one: &str, many: &str| if n == 1 { one.to_string() } else { many.replace("{count}", &n.to_string()) };
    let mut result = vec![];
    if y != 0 {
        result.push(plural(y as i64, "one year", "{count} years"));
    }
    if m != 0 {
        result.push(plural(m as i64, "one month", "{count} months"));
    }
    if d != 0 {
        result.push(plural(d as i64, "one day", "{count} days"));
    }
    if h != 0 {
        result.push(plural(h, "one hour", "{count} hours"));
    }
    if i != 0 {
        result.push(plural(i, "one minute", "{count} minutes"));
    }
    let message = plural(s, "one second", "{count} seconds");
    if s != 0 {
        result.push(message.clone());
    }
    if result.is_empty() {
        return message;
    }
    result.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dt(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap()
    }
    #[test]
    fn time_between() {
        assert_eq!(get_time_between(dt("2026-01-01 10:00:00"), dt("2026-01-01 10:00:00")), "0 seconds");
        assert_eq!(get_time_between(dt("2026-01-01 10:00:00"), dt("2026-01-01 10:00:01")), "one second");
        assert_eq!(get_time_between(dt("2026-01-01 10:00:00"), dt("2026-01-01 11:02:03")), "one hour, 2 minutes, 3 seconds");
        assert_eq!(get_time_between(dt("2026-01-31 23:00:00"), dt("2026-03-01 00:00:00")), "28 days, one hour");
        assert_eq!(get_time_between(dt("2026-01-15 10:00:00"), dt("2026-03-14 09:00:00")), "one month, 26 days, 23 hours");
    }
}
