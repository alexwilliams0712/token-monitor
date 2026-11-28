// Plan usage for Claude and Codex.
// Claude: the OAuth usage endpoint Claude Code uses, with the token Claude Code stores.
// Codex: the newest `rate_limits` snapshot Codex writes into its session logs.

use crate::{
    BoxError,
    config::{ClaudeConfig, CodexConfig, Config, WindowMode, home},
};
use serde::Deserialize;
use std::{
    fs,
    io::{Read as _, Seek as _, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub name: String,
    pub percent: f64,
    /// Unix seconds.
    pub resets_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub windows: Vec<Window>,
    /// When the snapshot was taken, if it is not live.
    pub as_of: Option<i64>,
}

impl Reading {
    fn percent(&self, mode: WindowMode) -> Option<f64> {
        let mut windows = self.windows.iter();
        let named = |name| move |it: &&Window| it.name == name;
        match mode {
            WindowMode::Max => windows.map(|it| it.percent).reduce(f64::max),
            WindowMode::Session => windows.find(named("session")).map(|it| it.percent),
            WindowMode::Weekly => windows.find(named("weekly")).map(|it| it.percent),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Usage {
    pub provider: &'static str,
    pub reading: Result<Reading, String>,
    /// Why a reading is stale.
    pub notice: Option<String>,
}

impl Usage {
    pub fn percent(&self, mode: WindowMode) -> Option<f64> {
        self.reading.as_ref().ok().and_then(|it| it.percent(mode))
    }

    pub fn summary(&self, mode: WindowMode) -> String {
        match self.percent(mode) {
            Some(percent) => format!("{} {percent:.0}%", self.provider),
            None => format!("{} unavailable", self.provider),
        }
    }

    /// Menu rows.
    pub fn lines(&self, now: i64) -> Vec<String> {
        let Self {
            provider,
            reading,
            notice,
        } = self;
        match reading {
            Err(e) => vec![format!("{provider}: {e}")],
            Ok(Reading { windows, as_of }) => {
                let mut lines = vec![(*provider).to_owned()];
                lines.extend(windows.iter().map(
                    |Window {
                         name,
                         percent,
                         resets_at,
                     }| {
                        let reset = resets_at
                            .map(|it| format!(" · resets in {}", span(it - now)))
                            .unwrap_or_default();
                        format!("    {name} {percent:.0}%{reset}")
                    },
                ));
                lines.extend(as_of.map(|it| format!("    updated {} ago", span(now - it))));
                lines.extend(notice.as_ref().map(|it| format!("    {it}")));
                lines
            }
        }
    }
}

#[test]
fn rows_show_each_window_and_its_reset() {
    let usage = Usage {
        provider: "Codex",
        reading: Ok(Reading {
            windows: vec![
                Window {
                    name: "session".into(),
                    percent: 12.4,
                    resets_at: Some(3_600 + 5 * 60),
                },
                Window {
                    name: "weekly".into(),
                    percent: 86.0,
                    resets_at: Some(3 * 86_400 + 2 * 3_600),
                },
            ],
            as_of: Some(-90),
        }),
        notice: None,
    };
    assert_eq!(
        usage.lines(0),
        [
            "Codex",
            "    session 12% · resets in 1h 5m",
            "    weekly 86% · resets in 3d 2h",
            "    updated 1m ago",
        ]
    );
    assert_eq!(usage.percent(WindowMode::Max), Some(86.0));
    assert_eq!(usage.percent(WindowMode::Session), Some(12.4));
    assert_eq!(usage.summary(WindowMode::Max), "Codex 86%");
}

fn span(seconds: i64) -> String {
    let minutes = seconds.max(0) / 60;
    let (days, hours, minutes) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    match (days, hours) {
        (0, 0) => format!("{minutes}m"),
        (0, _) => format!("{hours}h {minutes}m"),
        _ => format!("{days}d {hours}h"),
    }
}

pub fn now() -> i64 {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the clock MUST be after 1970");
    i64::try_from(elapsed.as_secs()).expect("seconds since 1970 MUST fit in i64")
}

/// Longest wait after Anthropic rate-limits the usage endpoint.
const MAX_BACKOFF: u64 = 30 * 60;

/// Polls each provider. Claude keeps its last good reading through errors,
/// and backs off when rate limited, since retrying early only extends the limit.
#[derive(Debug, Default)]
pub struct Poller {
    claude: ClaudeState,
}

#[derive(Debug, Default)]
struct ClaudeState {
    /// The last good reading and when it was taken.
    last: Option<(Reading, i64)>,
    error: String,
    backoff: u64,
    retry_at: i64,
}

impl Poller {
    pub fn poll(&mut self, config: &Config) -> Vec<Usage> {
        let mut usages = Vec::new();
        if config.claude.enabled {
            usages.push(self.claude(config.refresh_seconds, now(), || claude(&config.claude)));
        }
        if config.codex.enabled {
            usages.push(Usage {
                provider: "Codex",
                reading: codex(&config.codex).map_err(|e| e.to_string()),
                notice: None,
            });
        }
        usages
    }

    fn claude(
        &mut self,
        refresh: u64,
        now: i64,
        fetch: impl FnOnce() -> Result<Reading, BoxError>,
    ) -> Usage {
        let ClaudeState {
            last,
            error,
            backoff,
            retry_at,
        } = &mut self.claude;
        if now >= *retry_at {
            match fetch() {
                Ok(reading) => {
                    *backoff = 0;
                    *last = Some((reading.clone(), now));
                    return Usage {
                        provider: "Claude",
                        reading: Ok(reading),
                        notice: None,
                    };
                }
                Err(e) if is_rate_limited(&*e) => {
                    *backoff = (*backoff * 2).max(refresh).min(MAX_BACKOFF);
                    *retry_at = now + i64::try_from(*backoff).expect("MAX_BACKOFF MUST fit in i64");
                    *error = "rate limited by Anthropic".into();
                }
                Err(e) => *error = e.to_string(),
            }
        }
        let notice = match *retry_at > now {
            true => format!("{error}; retrying in {}", span(*retry_at - now)),
            false => error.clone(),
        };
        match last {
            Some((reading, at)) => Usage {
                provider: "Claude",
                reading: Ok(Reading {
                    as_of: Some(*at),
                    ..reading.clone()
                }),
                notice: Some(notice),
            },
            None => Usage {
                provider: "Claude",
                reading: Err(notice),
                notice: None,
            },
        }
    }
}

fn is_rate_limited(error: &(dyn core::error::Error + 'static)) -> bool {
    matches!(
        error.downcast_ref::<ureq::Error>(),
        Some(ureq::Error::StatusCode(429))
    )
}

#[test]
fn claude_keeps_its_last_reading_and_backs_off_when_rate_limited() {
    let reading = Reading {
        windows: vec![Window {
            name: "session".into(),
            percent: 40.0,
            resets_at: None,
        }],
        as_of: None,
    };
    let limited = || -> Result<Reading, BoxError> { Err(Box::new(ureq::Error::StatusCode(429))) };
    let mut poller = Poller::default();

    let first = poller.claude(120, 0, || Ok(reading.clone()));
    assert_eq!((first.reading, first.notice), (Ok(reading.clone()), None));

    let stale = poller.claude(120, 120, limited);
    assert_eq!(stale.percent(WindowMode::Max), Some(40.0));
    assert_eq!(
        stale.lines(120)[2..],
        [
            "    updated 2m ago",
            "    rate limited by Anthropic; retrying in 2m"
        ]
    );

    // Inside the backoff the endpoint MUST NOT be called.
    poller.claude(120, 180, || unreachable!("called during backoff"));
    // The wait doubles on each further 429.
    poller.claude(120, 240, limited);
    assert_eq!(poller.claude.retry_at, 480);

    let recovered = poller.claude(120, 480, || Ok(reading.clone()));
    assert_eq!(recovered.notice, None);
    assert_eq!(poller.claude.backoff, 0);
}

#[test]
fn claude_errors_show_until_there_is_a_reading() {
    let mut poller = Poller::default();
    let usage = poller.claude(120, 0, || Err("not signed in to Claude Code".into()));
    assert_eq!(usage.reading, Err("not signed in to Claude Code".into()));
    assert_eq!(usage.percent(WindowMode::Max), None);
}

const NO_CREDENTIALS: &str = "not signed in to Claude Code";

#[derive(Deserialize)]
struct Credentials {
    #[serde(rename = "claudeAiOauth")]
    oauth: OAuth,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OAuth {
    access_token: String,
    /// Unix milliseconds.
    expires_at: Option<i64>,
}

fn claude_token() -> Result<String, BoxError> {
    let dir = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".claude"));
    let raw = match fs::read_to_string(dir.join(".credentials.json")) {
        Ok(it) => it,
        Err(_) => keychain()?,
    };
    let Credentials {
        oauth: OAuth {
            access_token,
            expires_at,
        },
    } = serde_json::from_str(&raw)?;
    // Refreshing here would rotate Claude Code's tokens, so leave that to Claude Code.
    if expires_at.is_some_and(|it| it / 1000 < now()) {
        return Err("Claude sign-in expired; run `claude` once".into());
    }
    Ok(access_token)
}

#[cfg(target_os = "macos")]
fn keychain() -> Result<String, BoxError> {
    let output = std::process::Command::new("security")
        .args([
            "find-generic-password",
            "-s",
            "Claude Code-credentials",
            "-w",
        ])
        .output()?;
    if !output.status.success() {
        return Err(NO_CREDENTIALS.into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

#[cfg(not(target_os = "macos"))]
fn keychain() -> Result<String, BoxError> {
    Err(NO_CREDENTIALS.into())
}

#[derive(Deserialize)]
struct ClaudeUsage {
    five_hour: Option<ClaudeWindow>,
    seven_day: Option<ClaudeWindow>,
}

#[derive(Deserialize)]
struct ClaudeWindow {
    utilization: Option<f64>,
    resets_at: Option<String>,
}

fn claude(config: &ClaudeConfig) -> Result<Reading, BoxError> {
    let token = claude_token()?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    let ClaudeUsage {
        five_hour,
        seven_day,
    } = agent
        .get(&config.usage_url)
        .header("Authorization", &format!("Bearer {token}"))
        .header("anthropic-beta", &config.beta_header)
        .header("User-Agent", "token-monitor")
        .call()?
        .body_mut()
        .read_json()?;
    let windows: Vec<_> = [("session", five_hour), ("weekly", seven_day)]
        .into_iter()
        .filter_map(|(name, window)| {
            let ClaudeWindow {
                utilization,
                resets_at,
            } = window?;
            Some(Window {
                name: name.into(),
                percent: utilization?,
                resets_at: resets_at.as_deref().and_then(parse_rfc3339),
            })
        })
        .collect();
    match windows.is_empty() {
        true => Err("no usage windows in response".into()),
        false => Ok(Reading {
            windows,
            as_of: None,
        }),
    }
}

#[derive(Deserialize)]
struct CodexEvent {
    timestamp: Option<String>,
    payload: Option<CodexPayload>,
}

#[derive(Deserialize)]
struct CodexPayload {
    rate_limits: Option<RateLimits>,
}

#[derive(Deserialize)]
struct RateLimits {
    primary: Option<CodexWindow>,
    secondary: Option<CodexWindow>,
}

#[derive(Deserialize)]
struct CodexWindow {
    used_percent: f64,
    window_minutes: Option<u64>,
    /// Unix seconds.
    resets_at: Option<i64>,
}

/// Rate limits are logged after every turn, so the newest is near the end.
const TAIL_BYTES: u64 = 1 << 20;

fn codex(config: &CodexConfig) -> Result<Reading, BoxError> {
    let root = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".codex"))
        .join("sessions");
    let now = now();
    session_files(&root, config.max_session_files)
        .iter()
        .find_map(|path| {
            let tail = tail(path, TAIL_BYTES).ok()?;
            reading_in(&tail, now).or_else(|| reading_in(&fs::read_to_string(path).ok()?, now))
        })
        .ok_or_else(|| "no Codex usage recorded yet; run codex once".into())
}

fn tail(path: &Path, bytes: u64) -> std::io::Result<String> {
    let mut file = fs::File::open(path)?;
    let len = file.seek(SeekFrom::End(0))?;
    file.seek(SeekFrom::Start(len.saturating_sub(bytes)))?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

fn reading_in(log: &str, now: i64) -> Option<Reading> {
    log.lines()
        .rev()
        .filter(|it| it.contains("\"rate_limits\""))
        .find_map(|line| {
            let CodexEvent { timestamp, payload } = serde_json::from_str(line).ok()?;
            let RateLimits { primary, secondary } = payload?.rate_limits?;
            let windows: Vec<_> = [primary, secondary]
                .into_iter()
                .flatten()
                .map(
                    |CodexWindow {
                         used_percent,
                         window_minutes,
                         resets_at,
                     }| Window {
                        name: window_name(window_minutes),
                        // A snapshot from before the reset says nothing about the new window.
                        percent: match resets_at.is_some_and(|it| it < now) {
                            true => 0.0,
                            false => used_percent,
                        },
                        resets_at,
                    },
                )
                .collect();
            (!windows.is_empty()).then(|| Reading {
                windows,
                as_of: timestamp.as_deref().and_then(parse_rfc3339),
            })
        })
}

#[test]
fn codex_uses_the_newest_snapshot_and_clears_expired_windows() {
    let log = [
        r#"{"timestamp":"2026-11-27T20:00:00.000Z","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":10.0,"window_minutes":10080,"resets_at":2000}}}}"#,
        r#"{"timestamp":"2026-11-27T21:00:00.000Z","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":40.0,"window_minutes":300,"resets_at":500},"secondary":{"used_percent":86.0,"window_minutes":10080,"resets_at":2000},"credits":null}}}"#,
        r#"{"timestamp":"2026-11-27T21:00:01.000Z","payload":{"type":"message"}}"#,
    ]
    .join("\n");
    let Reading { windows, as_of } = reading_in(&log, 1000).unwrap();
    assert_eq!(
        windows,
        [
            Window {
                name: "session".into(),
                percent: 0.0,
                resets_at: Some(500),
            },
            Window {
                name: "weekly".into(),
                percent: 86.0,
                resets_at: Some(2000),
            },
        ]
    );
    assert_eq!(as_of, parse_rfc3339("2026-11-27T21:00:00Z"));
}

fn window_name(minutes: Option<u64>) -> String {
    match minutes {
        Some(300) => "session".into(),
        Some(10080) => "weekly".into(),
        Some(it) if it % 1440 == 0 => format!("{}d", it / 1440),
        Some(it) if it % 60 == 0 => format!("{}h", it / 60),
        Some(it) => format!("{it}m"),
        None => "window".into(),
    }
}

/// Newest session logs first. Directories are `YYYY/MM/DD`, so name order is date order.
fn session_files(root: &Path, limit: usize) -> Vec<PathBuf> {
    fn newest_first(dir: &Path) -> Vec<PathBuf> {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|it| it.path())
            .collect();
        entries.sort_unstable_by(|a, b| b.cmp(a));
        entries
    }
    let is_log = |path: &PathBuf| {
        path.file_name()
            .and_then(|it| it.to_str())
            .is_some_and(|it| it.starts_with("rollout-") && it.ends_with(".jsonl"))
    };
    let mut files: Vec<_> = newest_first(root)
        .iter()
        .flat_map(|year| newest_first(year))
        .flat_map(|month| newest_first(&month))
        .flat_map(|day| newest_first(&day))
        .filter(is_log)
        .take(limit * 2)
        .collect();
    files.sort_by_cached_key(|it| {
        core::cmp::Reverse(fs::metadata(it).and_then(|it| it.modified()).ok())
    });
    files.truncate(limit);
    files
}

/// Unix seconds from an RFC 3339 timestamp such as `2026-11-28T21:59:59.93+00:00`.
fn parse_rfc3339(text: &str) -> Option<i64> {
    let num = |range: core::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (hour, minute, second) = (num(11..13)?, num(14..16)?, num(17..19)?);
    let zone = text
        .get(19..)?
        .trim_start_matches(|it: char| it == '.' || it.is_ascii_digit());
    let offset = match zone.as_bytes() {
        b"Z" | b"" => 0,
        [sign @ (b'+' | b'-'), ..] => {
            let magnitude = zone.get(1..3)?.parse::<i64>().ok()? * 3600
                + zone.get(4..6)?.parse::<i64>().ok()? * 60;
            match sign {
                b'-' => -magnitude,
                _ => magnitude,
            }
        }
        _ => return None,
    };
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

/// Days since 1970-01-01 in the proleptic Gregorian calendar (Howard Hinnant's algorithm).
const fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - (month <= 2) as i64;
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[test]
fn timestamps_parse_with_fractions_and_offsets() {
    for (text, expected) in [
        ("1970-01-01T00:00:00Z", Some(0)),
        ("2000-03-01T01:00:00+01:00", Some(951_868_800)),
        ("2026-11-28T21:59:59.934657+00:00", Some(1_795_903_199)),
        ("2026-11-27T21:00:18.626Z", Some(1_795_813_218)),
        ("1999-12-31T19:00:00-05:00", Some(946_684_800)),
        ("yesterday", None),
    ] {
        assert_eq!(parse_rfc3339(text), expected, "{text}");
    }
}
