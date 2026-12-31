//! Showing the status of a room in plain words.

use super::*;

/// Colour only when printing to a terminal.
pub(super) struct Paint {
    pub(super) on: bool,
}

impl Paint {
    pub(super) fn stdout() -> Paint {
        Paint { on: std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none() && crate::adapters::console::colours_work() }
    }
    pub(super) fn c(&self, code: &str, s: &str) -> String {
        if self.on {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    pub(super) fn dim(&self, s: &str) -> String {
        self.c("2", s)
    }
    pub(super) fn bold(&self, s: &str) -> String {
        self.c("1", s)
    }
    #[cfg(feature = "measure")]
    pub(super) fn accent(&self, s: &str) -> String {
        self.c("38;2;77;214;255", s)
    }
}

/// A little slider: `─────●───────`.
pub(super) fn bar(v: i64, lo: i64, hi: i64) -> String {
    let width = 17i64;
    let pos = (((v - lo) as f64 / (hi - lo).max(1) as f64) * (width - 1) as f64).round() as i64;
    let pos = pos.clamp(0, width - 1);
    (0..width).map(|i| if i == pos { '●' } else { '─' }).collect()
}

pub(super) fn on_off(b: bool) -> String {
    msg!("setting-value", value = if b { "on" } else { "off" })
}

/// Status lines, hiding what this speaker doesn't have.
pub(super) fn status_lines(st: &State) -> Vec<(String, String)> {
    let label = |name: &str| msg!("cli-label", name = name);
    let mut v = Vec::new();
    v.push((label("volume"), format!("{:>3}{}", st.volume, if st.mute { format!("  {}", msg!("cli-muted")) } else { String::new() })));
    let level = |s: Setting, x: i64| {
        let (lo, hi) = match s.kind() {
            crate::domain::Kind::Level { min, max } => (min, max),
            _ => (-10, 10),
        };
        let shown = if x == 0 { "0".to_string() } else { format!("{x:+}") };
        format!("{}  {shown}", bar(x, lo, hi))
    };
    v.push((label("bass"), level(Setting::Bass, st.bass)));
    v.push((label("treble"), level(Setting::Treble, st.treble)));
    if st.caps.sub {
        v.push((label("sub"), level(Setting::Sub, st.sub)));
    }
    if st.caps.surrounds {
        v.push((label("surround"), level(Setting::Surround, st.surround)));
    }
    if st.caps.height {
        v.push((label("height"), level(Setting::Height, st.height)));
    }
    if let Some(on) = st.surrounds_on.filter(|_| st.supports(Setting::SurroundsOn)) {
        v.push((label("surrounds"), on_off(on)));
    }
    if let Some(m) = st.music_mode.filter(|_| st.supports(Setting::MusicMode)) {
        v.push((label("music-mode"), crate::domain::Value::MusicMode(m).shown()));
    }
    if let Some(n) = st.music_surround.filter(|_| st.supports(Setting::MusicSurround)) {
        v.push((label("music-surround"), level(Setting::MusicSurround, n)));
    }
    if let Some(n) = st.audio_delay.filter(|_| st.supports(Setting::AudioDelay)) {
        v.push((label("delay"), n.to_string()));
    }
    for (name, setting, d) in [("left-rear", Setting::LeftRearDistance, st.left_rear), ("right-rear", Setting::RightRearDistance, st.right_rear)] {
        if let Some(d) = d.filter(|_| st.supports(setting)) {
            v.push((label(name), crate::domain::Value::Distance(d).shown()));
        }
    }
    if let Some(n) = st.crossover.filter(|_| st.supports(Setting::Crossover)) {
        v.push((label("crossover"), format!("{n} Hz")));
    }
    v.push((label("loudness"), on_off(st.loudness)));
    if st.caps.tv {
        v.push((label("night"), on_off(st.night)));
        v.push((label("speech"), crate::domain::Value::Speech(st.speech).shown()));
    }
    if let Some(l) = st.light {
        v.push((label("light"), on_off(l)));
    }
    if let Some(l) = st.lock {
        v.push((label("lock"), on_off(l)));
    }
    v.push((label("trueplay"), match st.trueplay {
        crate::domain::Trueplay::On => on_off(true),
        crate::domain::Trueplay::Off => on_off(false),
        crate::domain::Trueplay::NotTuned => msg!("cli-not-tuned"),
    }));
    if let Some(words) = st.battery.words() {
        v.push((label("battery"), words));
    }
    v
}

pub(super) fn show_status(p: &Player, st: &State, paint: &Paint) {
    let lines = status_lines(st);
    // the labels line up, and a longer one (in another language too) moves the values rather than running into them
    let width = lines.iter().map(|(n, _)| n.chars().count()).max().unwrap_or(0).max(9);
    println!();
    println!("  {}  {}", paint.bold(&p.room), paint.dim(&p.address));
    if st.caps.tv {
        let (code, label) = match st.format.family() {
            Family::Atmos => ("33", "ATMOS"),
            Family::Dolby => ("32", "DOLBY"),
            Family::Pcm => ("36", "PCM"),
            Family::Silent => ("2", "QUIET"),
            Family::Other => ("37", "OTHER"),
        };
        println!("  {:width$} {}  {}", msg!("cli-label", name = "tv-input"), paint.c(code, &format!("{label:<6}")), st.format.name());
    }
    for (name, val) in lines {
        println!("  {name:width$} {val}");
    }
    if !st.transport.is_empty() {
        let nothing = msg!("cli-nothing");
        let now = if st.now.is_empty() { nothing.as_str() } else { st.now.as_str() };
        let how = match st.transport.as_str() {
            "PLAYING" => String::new(),
            "PAUSED_PLAYBACK" => format!("  {}", paint.dim(&msg!("cli-transport", state = "paused", raw = ""))),
            "STOPPED" => format!("  {}", paint.dim(&msg!("cli-transport", state = "stopped", raw = ""))),
            "TRANSITIONING" => format!("  {}", paint.dim(&msg!("cli-transport", state = "transitioning", raw = ""))),
            other => format!("  {}", paint.dim(&msg!("cli-transport", state = "other", raw = other.to_lowercase().replace('_', " ")))),
        };
        println!("  {:9} {now}{how}", msg!("cli-label", name = "playing"));
    }
    println!();
}
