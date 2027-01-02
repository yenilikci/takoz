use std::collections::HashMap;
use std::fmt::{self, Write as _};
use std::mem::take;
use std::time::Duration;

pub(crate) type Stats = HashMap<&'static str, Totals>;

#[derive(Debug, Clone, Default)]
pub(crate) struct Totals {
    pub(crate) calls: u64,
    pub(crate) total: Duration,
    pub(crate) max: Duration,
    pub(crate) spread: Spread,
    pub(crate) self_time: Duration,
    pub(crate) self_cpu: Duration,
    pub(crate) waits: Waits,
    pub(crate) blocked: Duration,
}

/// Time per [`WaitReason`].
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Waits([Duration; WaitReason::ALL.len()]);

#[cfg_attr(
    not(feature = "enabled"),
    allow(dead_code, reason = "nothing is measured")
)]
impl Waits {
    pub(crate) fn add(&mut self, reason: WaitReason, time: Duration) {
        self.0[reason as usize] += time;
    }

    pub(crate) fn get(&self, reason: WaitReason) -> Duration {
        self.0[reason as usize]
    }

    pub(crate) fn merge(&mut self, other: Self) {
        for (into, from) in self.0.iter_mut().zip(other.0) {
            *into += from;
        }
    }

    pub(crate) fn longest(&self) -> Option<WaitReason> {
        let waits = WaitReason::ALL.into_iter().zip(self.0);
        let (reason, time) = waits.max_by_key(|&(_, time)| time)?;
        (!time.is_zero()).then_some(reason)
    }
}

/// How many calls took how long, in buckets at most 1/32 wide. It takes a few
/// KB however many calls there are.
#[derive(Debug, Clone, Default)]
pub(crate) struct Spread(Vec<u64>);

#[cfg_attr(
    not(feature = "enabled"),
    allow(dead_code, reason = "nothing is measured")
)]
impl Spread {
    pub(crate) fn add(&mut self, time: Duration) {
        let nanos = u64::try_from(time.as_nanos()).unwrap_or(u64::MAX);
        // Keeps the six highest bits: 32 buckets for each power of two.
        let shift = nanos.max(1).ilog2().saturating_sub(5) as usize;
        let bucket = shift * 32 + ((nanos >> shift) & 63) as usize;
        if self.0.len() <= bucket {
            self.0.resize(bucket + 1, 0);
        }
        self.0[bucket] += 1;
    }

    pub(crate) fn merge(&mut self, other: &Self) {
        if self.0.len() < other.0.len() {
            self.0.resize(other.0.len(), 0);
        }
        for (into, from) in self.0.iter_mut().zip(&other.0) {
            *into += from;
        }
    }

    /// The time that at least 95% of the calls stayed within. It is the upper
    /// end of a bucket, so up to 1/32 too long.
    fn p95(&self) -> Duration {
        let calls: u64 = self.0.iter().sum();
        let mut left = calls - calls / 20;
        for (bucket, count) in self.0.iter().enumerate() {
            left = left.saturating_sub(*count);
            if left == 0 {
                let shift = (bucket / 32).saturating_sub(1);
                let start = (bucket - shift * 32) as u64;
                return Duration::from_nanos((start << shift) | ((1 << shift) - 1));
            }
        }
        Duration::ZERO
    }
}

/// What the measured scopes spent their time on, slowest first.
///
/// Print it to get a table.
#[derive(Debug, Clone)]
pub struct Report {
    scopes: Vec<ScopeStats>,
}

impl Report {
    pub(crate) fn new(stats: Stats) -> Self {
        let mut scopes: Vec<_> = stats
            .into_iter()
            .map(|(name, mut totals)| {
                let p95 = take(&mut totals.spread).p95().min(totals.max);
                ScopeStats { name, totals, p95 }
            })
            .collect();
        scopes.sort_by(|a, b| {
            b.self_time()
                .cmp(&a.self_time())
                .then_with(|| a.name.cmp(b.name))
        });
        Self { scopes }
    }

    /// The scopes, sorted by [`ScopeStats::self_time`], longest first.
    pub fn scopes(&self) -> &[ScopeStats] {
        &self.scopes
    }

    /// The report as a JSON array, in the same order. Times are whole nanoseconds.
    ///
    /// Each object has `name`, `calls`, `total_ns`, `p95_ns`, `max_ns`,
    /// `self_ns`, `self_cpu_ns`, `verdict` (`cpu_bound`, `waiting`, `mixed` or
    /// `nested`), `wait_reason` (`sleep`, `io`, `other_thread`, `async`, `other`
    /// or null) and `blocked_ns`.
    pub fn to_json(&self) -> String {
        let scopes: Vec<_> = self.scopes.iter().map(ScopeStats::to_json).collect();
        format!("[{}]", scopes.join(","))
    }
}

/// The measurements of all scopes with one name.
#[derive(Debug, Clone)]
pub struct ScopeStats {
    name: &'static str,
    totals: Totals,
    p95: Duration,
}

impl ScopeStats {
    /// The name given to [`scope`](crate::scope).
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// How many times the scope ended.
    pub fn calls(&self) -> u64 {
        self.totals.calls
    }

    /// Elapsed time, including nested scopes. Threads are added together, so
    /// this can be longer than the program ran.
    pub fn total(&self) -> Duration {
        self.totals.total
    }

    /// The elapsed time that 95% of the calls stayed within, including nested
    /// scopes. Far below [`max`](Self::max), it says that slow calls are rare.
    ///
    /// It can be up to 3% too long. With fewer than 20 calls it is the longest one.
    pub fn p95(&self) -> Duration {
        self.p95
    }

    /// Elapsed time of the longest call, including nested scopes.
    pub fn max(&self) -> Duration {
        self.totals.max
    }

    /// Elapsed time without nested scopes.
    pub fn self_time(&self) -> Duration {
        self.totals.self_time
    }

    /// CPU time without nested scopes.
    pub fn self_cpu(&self) -> Duration {
        self.totals.self_cpu
    }

    /// The part of [`self_time`](Self::self_time) spent on the CPU, from 0 to 1.
    /// It is 0 if there is no such time.
    pub fn cpu_share(&self) -> f64 {
        if self.self_time().is_zero() {
            return 0.0;
        }
        (self.self_cpu().as_secs_f64() / self.self_time().as_secs_f64()).min(1.0)
    }

    /// Why the scope takes the time it does.
    pub fn verdict(&self) -> Verdict {
        if self.self_time() * 100 < self.total() {
            return Verdict::Nested;
        }
        // Whole numbers: 0.02 / 0.1 is not exactly 0.2 in floating point.
        let (cpu, wall) = (self.self_cpu().as_nanos(), self.self_time().as_nanos());
        if cpu * 5 >= wall * 4 {
            Verdict::CpuBound
        } else if cpu * 5 <= wall {
            Verdict::Waiting
        } else {
            Verdict::Mixed
        }
    }

    /// What the scope itself waited for the longest.
    ///
    /// It comes from samples, so it can be missing for a scope that waited only
    /// a few milliseconds in all. Outside Windows and Linux it is always missing, except
    /// for futures.
    pub fn wait_reason(&self) -> Option<WaitReason> {
        self.totals.waits.longest()
    }

    /// How long the scope blocked an async runtime: it waited inside a poll, and
    /// the thread could not run other tasks. Zero if it did not.
    ///
    /// Only waits of 10 ms or more in one poll count, and only polls of futures
    /// that are measured. Outside Windows and Linux, takoz cannot tell such a wait from a
    /// machine that is too busy to run the thread.
    ///
    /// Use what the runtime offers instead, such as `tokio::time::sleep`, or
    /// move the work to a thread where it may block, as with
    /// `tokio::task::spawn_blocking`.
    pub fn blocked(&self) -> Duration {
        self.totals.blocked
    }

    fn to_json(&self) -> String {
        let verdict = match self.verdict() {
            Verdict::CpuBound => "cpu_bound",
            Verdict::Waiting => "waiting",
            Verdict::Mixed => "mixed",
            Verdict::Nested => "nested",
        };
        let reason = match self.wait_reason() {
            None => "null",
            Some(WaitReason::Sleep) => r#""sleep""#,
            Some(WaitReason::Io) => r#""io""#,
            Some(WaitReason::OtherThread) => r#""other_thread""#,
            Some(WaitReason::Async) => r#""async""#,
            Some(WaitReason::Other) => r#""other""#,
        };
        format!(
            r#"{{"name":"{}","calls":{},"total_ns":{},"p95_ns":{},"max_ns":{},"self_ns":{},"self_cpu_ns":{},"verdict":"{verdict}","wait_reason":{reason},"blocked_ns":{}}}"#,
            escape(self.name),
            self.calls(),
            self.total().as_nanos(),
            self.p95().as_nanos(),
            self.max().as_nanos(),
            self.self_time().as_nanos(),
            self.self_cpu().as_nanos(),
            self.blocked().as_nanos(),
        )
    }
}

/// Escapes text for a JSON string.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '"' | '\\' => escaped.extend(['\\', c]),
            c if c < ' ' => {
                let _ = write!(escaped, "\\u{:04x}", u32::from(c));
            }
            c => escaped.push(c),
        }
    }
    escaped
}

/// Why a scope takes the time it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Verdict {
    /// At least 80% of the time is CPU work: make the code do less.
    CpuBound,
    /// At most 20% is CPU work: look at I/O, locks and sleeps.
    Waiting,
    /// Somewhere in between.
    Mixed,
    /// Less than 1% of the total is the scope's own time: look at the scopes
    /// inside it.
    Nested,
}

/// What a scope waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WaitReason {
    /// A timer, as in [`std::thread::sleep`].
    Sleep,
    /// A file, socket or pipe.
    Io,
    /// Another thread: a lock, a channel, a condition variable or a join.
    OtherThread,
    /// A future that was not ready. Measure the futures it awaits to see which.
    Async,
    /// Something else, such as the end of another program.
    Other,
}

impl WaitReason {
    const ALL: [Self; 5] = [
        Self::Sleep,
        Self::Io,
        Self::OtherThread,
        Self::Async,
        Self::Other,
    ];
}

impl fmt::Display for WaitReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Sleep => "sleep",
            Self::Io => "I/O",
            Self::OtherThread => "other thread",
            Self::Async => "async",
            Self::Other => "other",
        })
    }
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::CpuBound => "CPU-bound",
            Self::Waiting => "waiting",
            Self::Mixed => "mixed",
            Self::Nested => "nested",
        })
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.scopes.is_empty() {
            return f.write_str("no scopes measured");
        }
        let width = self
            .scopes
            .iter()
            .map(|scope| scope.name.chars().count())
            .fold("scope".len(), usize::max);
        write!(
            f,
            "{:width$}  {:>9}  {:>9}  {:>9}  {:>9}  {:>9}  {:>4}  {:>4}  verdict",
            "scope", "calls", "total", "p95", "max", "self", "cpu", "wait"
        )?;
        for scope in &self.scopes {
            let verdict = scope.verdict();
            let (cpu, wait) = if verdict == Verdict::Nested {
                ("-".into(), "-".into())
            } else {
                let cpu = (scope.cpu_share() * 100.0).round();
                (format!("{cpu}%"), format!("{}%", 100.0 - cpu))
            };
            write!(
                f,
                "\n{:width$}  {:>9}  {:>9.1?}  {:>9.1?}  {:>9.1?}  {:>9.1?}  {cpu:>4}  {wait:>4}  {verdict}",
                scope.name,
                scope.calls(),
                scope.total(),
                scope.p95(),
                scope.max(),
                scope.self_time()
            )?;
            if let Some(reason) = scope
                .wait_reason()
                .filter(|_| matches!(verdict, Verdict::Waiting | Verdict::Mixed))
            {
                write!(f, ": {reason}")?;
            }
            if !scope.blocked().is_zero() {
                write!(f, ", blocks the runtime for {:.1?}", scope.blocked())?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats(name: &'static str, self_ms: u64, cpu_ms: u64) -> (&'static str, Totals) {
        let mut spread = Spread::default();
        spread.add(Duration::from_millis(self_ms / 2));
        let totals = Totals {
            calls: 2,
            total: Duration::from_millis(self_ms),
            max: Duration::from_millis(self_ms / 2),
            spread,
            self_time: Duration::from_millis(self_ms),
            self_cpu: Duration::from_millis(cpu_ms),
            waits: Waits::default(),
            blocked: Duration::ZERO,
        };
        (name, totals)
    }

    #[test]
    fn verdict_follows_the_cpu_share() {
        for (cpu, expected) in [
            (0, Verdict::Waiting),
            (20, Verdict::Waiting),
            (21, Verdict::Mixed),
            (79, Verdict::Mixed),
            (80, Verdict::CpuBound),
            (101, Verdict::CpuBound),
        ] {
            let report = Report::new(Stats::from([stats("s", 100, cpu)]));
            assert_eq!(report.scopes()[0].verdict(), expected, "{cpu}% CPU");
        }
    }

    #[test]
    fn prints_the_slowest_scope_first() {
        let (mut parse, mut load) = (stats("parse", 840, 823), stats("load_user", 2200, 84));
        parse.1.waits.add(WaitReason::Io, Duration::from_millis(5));
        load.1
            .waits
            .add(WaitReason::Io, Duration::from_millis(1900));
        load.1
            .waits
            .add(WaitReason::Sleep, Duration::from_millis(200));
        load.1.blocked = Duration::from_millis(150);
        let report = Report::new(Stats::from([parse, load]));
        let expected = "\
scope          calls      total        p95        max       self   cpu  wait  verdict
load_user          2       2.2s       1.1s       1.1s       2.2s    4%   96%  waiting: I/O, blocks the runtime for 150.0ms
parse              2    840.0ms    420.0ms    420.0ms    840.0ms   98%    2%  CPU-bound";
        assert_eq!(report.to_string(), expected);
    }

    #[test]
    fn p95_is_close_for_every_length() {
        let lengths =
            (0..64).flat_map(|bit| [1 << bit, (1 << bit) + 1, (1 << bit) + (1 << bit) / 2]);
        for nanos in lengths.chain([0, 31, 63, 64, 999, 1_000_000, u64::MAX]) {
            let mut spread = Spread::default();
            spread.add(Duration::from_nanos(nanos));
            let found = spread.p95().as_nanos();
            let exact = u128::from(nanos);
            assert!(
                (exact..=exact + exact / 32).contains(&found),
                "{nanos}: {found}"
            );
        }
    }

    #[test]
    fn p95_leaves_out_the_slowest_calls() {
        let (fast, slow) = (Duration::from_millis(1), Duration::from_millis(50));
        for (fast_calls, slow_calls, expected) in
            [(18, 1, slow), (19, 1, fast), (94, 6, slow), (95, 5, fast)]
        {
            // Two threads that are added together.
            let (mut spread, mut other) = (Spread::default(), Spread::default());
            (0..fast_calls).for_each(|_| spread.add(fast));
            (0..slow_calls).for_each(|_| other.add(slow));
            spread.merge(&other);
            let found = spread.p95();
            assert!(
                found >= expected && found < expected * 2,
                "{fast_calls} fast, {slow_calls} slow: {found:?}"
            );
        }
        assert_eq!(Spread::default().p95(), Duration::ZERO);
    }

    #[test]
    fn a_scope_without_time_of_its_own_is_nested() {
        for (self_ms, expected) in [
            (0, Verdict::Nested),
            (9, Verdict::Nested),
            (10, Verdict::CpuBound),
        ] {
            let mut outer = stats("outer", self_ms, self_ms);
            outer.1.total = Duration::from_secs(1);
            let report = Report::new(Stats::from([outer]));
            assert_eq!(report.scopes()[0].verdict(), expected, "{self_ms} ms");
            let dashes = report.to_string().contains("   -     -  nested");
            assert_eq!(dashes, expected == Verdict::Nested, "{report}");
        }
    }

    #[test]
    fn json_escapes_names() {
        let report = Report::new(Stats::from([stats("a\"b\\c\n", 4, 0)]));
        let expected = concat!(
            r#"[{"name":"a\"b\\c\u000a","calls":2,"total_ns":4000000,"p95_ns":2000000,"max_ns":2000000,"#,
            r#""self_ns":4000000,"self_cpu_ns":0,"verdict":"waiting","wait_reason":null,"blocked_ns":0}]"#
        );
        assert_eq!(report.to_json(), expected);
    }

    #[test]
    fn says_so_when_nothing_was_measured() {
        assert_eq!(Report::new(Stats::new()).to_string(), "no scopes measured");
    }
}
