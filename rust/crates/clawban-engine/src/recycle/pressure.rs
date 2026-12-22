//! How much of its context window a session has used.

/// Text is about this many bytes per token.
pub(super) const BYTES_PER_TOKEN: u64 = 4;
const DEFAULT_LIMIT: u64 = 200_000;
const MILLION: u64 = 1_000_000;

/// How full a session's context is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContextHealth {
    pub tokens: u64,
    /// What the model can hold; never 0.
    pub limit: u64,
    /// The agent counted the tokens itself. Otherwise they are estimated from the text.
    pub is_exact: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Healthy,
    /// From 65%.
    Elevated,
    /// From 80%.
    High,
}

impl Level {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Elevated => "elevated",
            Self::High => "high",
        }
    }
}

impl ContextHealth {
    pub fn exact(tokens: u64, limit: u64) -> Self {
        Self {
            tokens,
            limit: limit.max(1),
            is_exact: true,
        }
    }

    /// An estimate from this many bytes of text.
    pub fn estimate(bytes: u64, limit: u64) -> Self {
        Self {
            is_exact: false,
            ..Self::exact(bytes / BYTES_PER_TOKEN, limit)
        }
    }

    pub const fn level(&self) -> Level {
        let hundredfold = self.tokens.saturating_mul(100);
        if hundredfold >= self.limit.saturating_mul(80) {
            Level::High
        } else if hundredfold >= self.limit.saturating_mul(65) {
            Level::Elevated
        } else {
            Level::Healthy
        }
    }

    /// Rounded, and at most 999.
    pub fn percent(&self) -> u64 {
        let half = self.limit / 2;
        (self.tokens.saturating_mul(100).saturating_add(half) / self.limit).min(999)
    }

    const fn about(&self) -> &'static str {
        if self.is_exact { "" } else { "~" }
    }

    /// What the captain's panel shows, such as `Context ~74%`. `None` while there is nothing to worry about.
    pub fn pill(&self) -> Option<String> {
        let is_shown = self.level() != Level::Healthy;
        is_shown.then(|| format!("Context {}{}%", self.about(), self.percent()))
    }

    /// Such as `~148k / 200k`.
    pub fn ratio(&self) -> String {
        let (tokens, limit) = (short_count(self.tokens), short_count(self.limit));
        format!("{}{tokens} / {limit}", self.about())
    }

    /// For a problem report, such as `86% high (172k / 200k, exact)`.
    pub fn summary(&self) -> String {
        let (about, percent, level) = (self.about(), self.percent(), self.level().as_str());
        let how = if self.is_exact { "exact" } else { "approx" };
        format!("{about}{percent}% {level} ({}, {how})", self.ratio())
    }
}

fn short_count(tokens: u64) -> String {
    if tokens >= MILLION {
        let tenths = (tokens + 50_000) / 100_000;
        return match (tokens % MILLION, tenths / 10, tenths % 10) {
            (0, whole, _) => format!("{whole}M"),
            (_, whole, tenth) => format!("{whole}.{tenth}M"),
        };
    }
    if tokens >= 1000 {
        return format!("{}k", (tokens + 500) / 1000);
    }
    tokens.to_string()
}

/// How many tokens a model can hold, by its name and the name of who runs it.
pub fn limit_of(model: Option<&str>, provider: Option<&str>) -> u64 {
    let Some(model) = model.map(|m| m.trim().to_lowercase()) else {
        return DEFAULT_LIMIT;
    };
    let has = |part: &str| model.contains(part);
    let from_google = provider.is_some_and(|p| {
        let p = p.to_lowercase();
        p.contains("gemini") || p.contains("antigravity")
    });
    if has("[1m]") || has("-1m") || model.ends_with("1m") || has("gemini") {
        MILLION
    } else if has("gpt-4o") || has("gpt-4-turbo") {
        128_000
    } else if !has("claude") && from_google && (has("neon") || has("pro")) {
        MILLION
    } else {
        DEFAULT_LIMIT
    }
}
