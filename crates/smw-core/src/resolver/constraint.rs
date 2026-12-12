//! npm-style semver constraints as used on ficsit.app (`^1.2.0`, `>=1.0.0 <2.0.0`, `1.x || 2.x`).

use anyhow::{anyhow, bail, Result};
use pubgrub::Ranges;
use semver::{BuildMetadata, Prerelease, Version};

pub type VRange = Ranges<Version>;

#[derive(Debug, Clone)]
struct Partial {
    major: Option<u64>,
    minor: Option<u64>,
    patch: Option<u64>,
    pre: Prerelease,
}

impl Partial {
    fn lower(&self) -> Version {
        Version {
            major: self.major.unwrap_or(0),
            minor: self.minor.unwrap_or(0),
            patch: self.patch.unwrap_or(0),
            pre: self.pre.clone(),
            build: BuildMetadata::EMPTY,
        }
    }
}

/// The smallest version with these numbers: sorts below every prerelease of it, so using it
/// as an exclusive upper bound keeps `<2.0.0` from matching `2.0.0-alpha`.
fn floor(major: u64, minor: u64, patch: u64) -> Version {
    Version { major, minor, patch, pre: Prerelease::new("0").unwrap(), build: BuildMetadata::EMPTY }
}

fn parse_num(s: &str) -> Result<Option<u64>> {
    match s {
        "" | "*" | "x" | "X" => Ok(None),
        n => n.parse::<u64>().map(Some).map_err(|_| anyhow!("`{n}` is not a version number")),
    }
}

fn parse_partial(s: &str) -> Result<Partial> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let s = s.split('+').next().unwrap_or("");
    let (nums, pre) = match s.split_once('-') {
        Some((n, p)) => (n, Prerelease::new(p).map_err(|e| anyhow!("bad prerelease `{p}`: {e}"))?),
        None => (s, Prerelease::EMPTY),
    };
    let mut parts = nums.split('.');
    let major = parse_num(parts.next().unwrap_or(""))?;
    let minor = parse_num(parts.next().unwrap_or(""))?;
    let patch = parse_num(parts.next().unwrap_or(""))?;
    if parts.next().is_some() {
        bail!("`{s}` has too many version parts");
    }
    // A wildcard makes everything after it a wildcard too.
    let minor = if major.is_none() { None } else { minor };
    let patch = if minor.is_none() { None } else { patch };
    Ok(Partial { major, minor, patch, pre })
}

/// Parses a version leniently (`1.2` → `1.2.0`, leading `v` allowed).
pub fn parse_version(s: &str) -> Result<Version> {
    let p = parse_partial(s)?;
    if p.major.is_none() {
        bail!("`{s}` is not a version");
    }
    let mut v = p.lower();
    if let Some((_, b)) = s.split_once('+') {
        v.build = BuildMetadata::new(b).unwrap_or(BuildMetadata::EMPTY);
    }
    Ok(v)
}

/// Range covered by a partial version used as an exact match (`1.2` = every `1.2.z`).
fn exact(p: &Partial) -> VRange {
    match (p.major, p.minor, p.patch) {
        (None, _, _) => VRange::full(),
        (Some(ma), None, _) => VRange::between(Version::new(ma, 0, 0), floor(ma + 1, 0, 0)),
        (Some(ma), Some(mi), None) => VRange::between(Version::new(ma, mi, 0), floor(ma, mi + 1, 0)),
        _ => VRange::singleton(p.lower()),
    }
}

fn comparator(op: &str, p: &Partial) -> Result<VRange> {
    let Some(ma) = p.major else {
        return Ok(match op {
            "<" | ">" | "!=" => VRange::empty(),
            _ => VRange::full(),
        });
    };
    Ok(match op {
        "" | "=" | "==" => exact(p),
        "!=" => exact(p).complement(),
        ">=" => VRange::higher_than(p.lower()),
        ">" => match (p.minor, p.patch) {
            (None, _) => VRange::higher_than(Version::new(ma + 1, 0, 0)),
            (Some(mi), None) => VRange::higher_than(Version::new(ma, mi + 1, 0)),
            _ => VRange::strictly_higher_than(p.lower()),
        },
        "<" => {
            if p.pre.is_empty() {
                VRange::strictly_lower_than(floor(ma, p.minor.unwrap_or(0), p.patch.unwrap_or(0)))
            } else {
                VRange::strictly_lower_than(p.lower())
            }
        }
        "<=" => match (p.minor, p.patch) {
            (None, _) => VRange::strictly_lower_than(floor(ma + 1, 0, 0)),
            (Some(mi), None) => VRange::strictly_lower_than(floor(ma, mi + 1, 0)),
            _ => VRange::lower_than(p.lower()),
        },
        "~" | "~>" => match p.minor {
            None => exact(p),
            Some(mi) => VRange::between(p.lower(), floor(ma, mi + 1, 0)),
        },
        "^" => {
            let upper = match (ma, p.minor, p.patch) {
                (0, Some(0), Some(pa)) => floor(0, 0, pa + 1),
                (0, Some(mi), _) => floor(0, mi + 1, 0),
                _ => floor(ma + 1, 0, 0),
            };
            VRange::between(p.lower(), upper)
        }
        other => bail!("unknown operator `{other}`"),
    })
}

fn split_op(token: &str) -> (&str, &str) {
    for op in [">=", "<=", "!=", "==", "~>", ">", "<", "=", "~", "^"] {
        if let Some(rest) = token.strip_prefix(op) {
            return (op, rest);
        }
    }
    ("", token)
}

fn parse_group(group: &str) -> Result<VRange> {
    let group = group.replace(',', " ");
    let tokens: Vec<&str> = group.split_whitespace().collect();
    if tokens.is_empty() {
        return Ok(VRange::full());
    }
    let mut range = VRange::full();
    let mut i = 0;
    while i < tokens.len() {
        // `a - b`
        if i + 2 < tokens.len() && tokens[i + 1] == "-" {
            let lo = parse_partial(tokens[i])?;
            let hi = parse_partial(tokens[i + 2])?;
            range = range.intersection(&comparator(">=", &lo)?).intersection(&comparator("<=", &hi)?);
            i += 3;
            continue;
        }
        let (op, mut rest) = split_op(tokens[i]);
        if rest.is_empty() {
            // operator and version separated by a space
            i += 1;
            rest = tokens.get(i).ok_or_else(|| anyhow!("`{op}` is missing a version"))?;
        }
        range = range.intersection(&comparator(op, &parse_partial(rest)?)?);
        i += 1;
    }
    Ok(range)
}

pub fn parse_constraint(s: &str) -> Result<VRange> {
    let mut range = VRange::empty();
    for group in s.split("||") {
        range = range.union(&parse_group(group).map_err(|e| anyhow!("invalid constraint `{s}`: {e}"))?);
    }
    Ok(range)
}

/// True when `version` satisfies `constraint`; unparsable input never matches.
pub fn matches(constraint: &str, version: &str) -> bool {
    match (parse_constraint(constraint), parse_version(version)) {
        (Ok(r), Ok(v)) => r.contains(&v),
        _ => false,
    }
}

/// Whether a mod's `game_version` range accepts the given changelist.
pub fn game_matches(game_version: &str, changelist: u32) -> bool {
    if game_version.trim().is_empty() {
        return true;
    }
    parse_constraint(game_version)
        .map(|r| r.contains(&Version::new(changelist as u64, 0, 0)))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(c: &str, v: &str) -> bool {
        matches(c, v)
    }

    #[test]
    fn caret() {
        assert!(ok("^3.8.0", "3.12.1"));
        assert!(!ok("^3.8.0", "4.0.0"));
        assert!(!ok("^3.8.0", "3.7.9"));
        assert!(ok("^0.2.3", "0.2.9"));
        assert!(!ok("^0.2.3", "0.3.0"));
        assert!(ok("^0.0.3", "0.0.3"));
        assert!(!ok("^0.0.3", "0.0.4"));
        assert!(ok("^1", "1.9.9"));
        assert!(!ok("^1.2.3", "2.0.0-alpha"));
    }

    #[test]
    fn tilde_and_partials() {
        assert!(ok("~1.2.3", "1.2.9"));
        assert!(!ok("~1.2.3", "1.3.0"));
        assert!(ok("~1", "1.5.0"));
        assert!(ok("1.2", "1.2.7"));
        assert!(!ok("1.2", "1.3.0"));
        assert!(ok("1.x", "1.9.0"));
        assert!(ok("*", "0.0.1"));
        assert!(ok("", "5.0.0"));
        assert!(ok("1.2.3", "1.2.3"));
        assert!(!ok("1.2.3", "1.2.4"));
    }

    #[test]
    fn comparators_and_groups() {
        assert!(ok(">=0.0.0", "0.0.1"));
        assert!(ok(">=1.0.0 <2.0.0", "1.5.0"));
        assert!(!ok(">=1.0.0 <2.0.0", "2.0.0"));
        assert!(ok(">=1.0.0, <2.0.0", "1.5.0"));
        assert!(ok(">= 1.0.0", "1.0.0"));
        assert!(ok("<1.0.0 || >=2.0.0", "2.1.0"));
        assert!(!ok("<1.0.0 || >=2.0.0", "1.5.0"));
        assert!(ok("1.0.0 - 1.4", "1.4.9"));
        assert!(!ok("1.0.0 - 1.4", "1.5.0"));
        assert!(ok("!=1.2.3", "1.2.4"));
        assert!(!ok("!=1.2.3", "1.2.3"));
        assert!(ok(">1.2", "1.3.0"));
        assert!(!ok(">1.2", "1.2.9"));
        assert!(ok("<=1.2", "1.2.9"));
    }

    #[test]
    fn game_versions() {
        assert!(game_matches(">=520140", 520140));
        assert!(game_matches(">=520140", 600000));
        assert!(!game_matches(">=520140", 365306));
        assert!(game_matches(">=264901 <273254", 270000));
        assert!(game_matches("", 1));
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_constraint(">=abc").is_err());
        assert!(parse_version("x").is_err());
    }
}
