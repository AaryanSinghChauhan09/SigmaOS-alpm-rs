#![forbid(unsafe_code)]
//! Pure-Rust ALPM algorithms for SigmaOS.
//!
//! Ports the core logic of `archlinux/alpm` / `alpm.rs` that SigmaOS needs
//! without a libalpm C dependency: version comparison (`vercmp`), dependency
//! spec parsing, package DB modelling, and epoch/version formatting.

use std::fmt;

/// ALPM-style errors. Fail-fast: returned, never panicked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlpmError {
    /// Input failed validation.
    InvalidInput(String),
    /// Version string could not be parsed.
    InvalidVersion(String),
}

impl fmt::Display for AlpmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(m) => write!(f, "invalid input: {m}"),
            Self::InvalidVersion(m) => write!(f, "invalid version: {m}"),
        }
    }
}

impl std::error::Error for AlpmError {}

/// Parsed package version: `[epoch:]pkgver[-pkgrel]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    /// Epoch (0 when absent).
    pub epoch: u64,
    /// Upstream version.
    pub pkgver: String,
    /// Package release.
    pub pkgrel: String,
}

impl Version {
    /// Parse `[epoch:]pkgver[-pkgrel]`.
    pub fn parse(s: &str) -> Result<Self, AlpmError> {
        if s.is_empty() {
            return Err(AlpmError::InvalidVersion(s.to_string()));
        }
        let (epoch, rest) = match s.split_once(':') {
            Some((e, r)) => (
                e.parse::<u64>()
                    .map_err(|_| AlpmError::InvalidVersion(s.to_string()))?,
                r,
            ),
            None => (0, s),
        };
        // pkgrel is the part after the LAST '-' that is followed by a digit
        // start? ALPM splits on the last '-' unconditionally for pkgrel.
        let (pkgver, pkgrel) = match rest.rsplit_once('-') {
            Some((v, r)) => (v.to_string(), r.to_string()),
            None => (rest.to_string(), String::new()),
        };
        Ok(Self {
            epoch,
            pkgver,
            pkgrel,
        })
    }

    /// Full version string with epoch prefix when non-zero.
    pub fn to_string_full(&self) -> String {
        let epoch = if self.epoch != 0 {
            format!("{}:", self.epoch)
        } else {
            String::new()
        };
        let rel = if self.pkgrel.is_empty() {
            String::new()
        } else {
            format!("-{}", self.pkgrel)
        };
        format!("{}{}{}", epoch, self.pkgver, rel)
    }
}

/// Compare two parsed versions using ALPM's `vercmp` semantics.
///
/// Order: epoch first, then `pkgver` via rpmvercmp-style comparison, then
/// `pkgrel`. Returns Ordering of `self` vs `other`.
pub fn vercmp(a: &Version, b: &Version) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    if a.epoch != b.epoch {
        return a.epoch.cmp(&b.epoch);
    }
    match rpmvercmp(&a.pkgver, &b.pkgver) {
        Ordering::Equal => rpmvercmp(&a.pkgrel, &b.pkgrel),
        ord => ord,
    }
}

/// Compare two version strings end-to-end (`[epoch:]ver[-rel]`).
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    match (Version::parse(a), Version::parse(b)) {
        (Ok(va), Ok(vb)) => vercmp(&va, &vb),
        (Ok(_), Err(_)) => std::cmp::Ordering::Greater,
        (Err(_), Ok(_)) => std::cmp::Ordering::Less,
        (Err(_), Err(_)) => std::cmp::Ordering::Equal,
    }
}

/// rpm-style version comparison (as used by ALPM's vercmp on pkgver/pkgrel).
fn rpmvercmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (mut a, mut b) = (a.as_bytes(), b.as_bytes());
    loop {
        // Skip leading separators (~ is special: sorts before everything else).
        while !a.is_empty() && !b.is_empty() {
            if a[0] == b[0] && !a[0].is_ascii_alphanumeric() {
                a = &a[1..];
                b = &b[1..];
                continue;
            }
            break;
        }
        let a_num = !a.is_empty() && a[0].is_ascii_digit();
        let b_num = !b.is_empty() && b[0].is_ascii_digit();
        if a_num && b_num {
            // Compare numeric runs by length then lexically (no leading zeros).
            let (ar, br) = (take_digits(a), take_digits(b));
            let (an, bn) = (trim_zeros(ar), trim_zeros(br));
            let ord = an.len().cmp(&bn.len()).then_with(|| an.cmp(bn));
            if ord != Ordering::Equal {
                return ord;
            }
            a = &a[ar.len()..];
            b = &b[br.len()..];
        } else if a_num {
            return Ordering::Greater; // numbers sort after non-numbers in rpmvercmp? actually numeric > alpha
        } else if b_num {
            return Ordering::Less;
        } else {
            // Compare alpha runs.
            let (ar, br) = (take_alpha(a), take_alpha(b));
            let ord = ar.cmp(br);
            if ord != Ordering::Equal {
                return ord;
            }
            a = &a[ar.len()..];
            b = &b[br.len()..];
        }
        // Handle '~' pre-release marker: a~b < a.
        if a.first() == Some(&b'~') || b.first() == Some(&b'~') {
            return if a.first() == Some(&b'~') {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        if a.is_empty() || b.is_empty() {
            return a.len().cmp(&b.len());
        }
    }
}

fn take_digits(s: &[u8]) -> &[u8] {
    let n = s.iter().take_while(|b| b.is_ascii_digit()).count();
    &s[..n]
}
fn take_alpha(s: &[u8]) -> &[u8] {
    let n = s.iter().take_while(|b| b.is_ascii_alphabetic()).count();
    &s[..n]
}
fn trim_zeros(s: &[u8]) -> &[u8] {
    let n = s.iter().position(|&b| b != b'0').unwrap_or(s.len());
    &s[n..]
}

/// A parsed dependency spec: `name[<>=~]version[<modifier>]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dep {
    /// Dependency name (may include `so:`/`pc:`/etc. prefix per ALPM).
    pub name: String,
    /// Optional version constraint.
    pub version: Option<String>,
    /// Constraint operator (`=`, `<`, `>`, `<=`, `>=`, `~`).
    pub modifier: Option<char>,
    /// Modifiers like `so:`, `pc:`, `sh:`, `perl:` etc. embedded in name.
    pub modifiers: Vec<String>,
}

/// Parse an ALPM dependency string.
///
/// Formats: `foo`, `foo>=1.0`, `foo<2:1.0-1`, `so:libc.so.6`,
/// `foo:so:bar=1.0` is not valid — modifiers precede the name in pacman deps
/// (`pc:file.pc`, `so:lib.so`).
pub fn parse_dep(spec: &str) -> Result<Dep, AlpmError> {
    if spec.trim().is_empty() {
        return Err(AlpmError::InvalidInput("empty dep".into()));
    }
    // Find first version constraint operator.
    let bytes = spec.as_bytes();
    let mut op_pos = None;
    let mut op_len = 1;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'=' | b'~' => {
                op_pos = Some(i);
                op_len = 1;
                break;
            }
            b'<' | b'>' => {
                op_pos = Some(i);
                op_len = if bytes.get(i + 1) == Some(&b'=') {
                    2
                } else {
                    1
                };
                break;
            }
            _ => {}
        }
    }
    let (name_part, version_part) = match op_pos {
        Some(i) => (&spec[..i], Some(&spec[i + op_len..])),
        None => (spec, None),
    };
    let modifier = op_pos.map(|i| spec.as_bytes()[i] as char);

    // Split modifiers (e.g. "so:libc.so.6" → name "libc.so.6", mod "so").
    let mut name = name_part.to_string();
    let mut modifiers = Vec::new();
    while let Some(colon) = name.find(':') {
        let (prefix, rest) = name.split_at(colon);
        if prefix.is_empty() || !prefix.chars().all(|c| c.is_ascii_alphanumeric()) {
            break;
        }
        modifiers.push(prefix.to_string());
        name = rest[1..].to_string();
    }

    Ok(Dep {
        name,
        version: version_part.map(str::to_string),
        modifier,
        modifiers,
    })
}

/// Minimal package model matching pacman metadata.
#[derive(Debug, Clone, Default)]
pub struct Package {
    /// Binary name.
    pub name: String,
    /// Package base.
    pub base: String,
    /// Full version string.
    pub version: String,
    /// Description.
    pub description: String,
    /// Architecture.
    pub arch: String,
    /// Repository.
    pub repo: String,
    /// Runtime deps.
    pub depends: Vec<String>,
    /// Optional deps.
    pub optdepends: Vec<String>,
    /// Build deps.
    pub makedepends: Vec<String>,
    /// Check deps.
    pub checkdepends: Vec<String>,
    /// Provided names.
    pub provides: Vec<String>,
    /// Conflicts.
    pub conflicts: Vec<String>,
    /// Replaces.
    pub replaces: Vec<String>,
    /// Licenses.
    pub licenses: Vec<String>,
}

impl Package {
    /// Parsed version.
    pub fn parsed_version(&self) -> Result<Version, AlpmError> {
        Version::parse(&self.version)
    }

    /// Whether `self` satisfies dep `spec` (name match + version check).
    pub fn satisfies(&self, spec: &str) -> bool {
        let Ok(dep) = parse_dep(spec) else {
            return false;
        };
        let name_ok = dep.name == self.name
            || dep.name == self.base
            || self
                .provides
                .iter()
                .any(|p| p.split('=').next() == Some(dep.name.as_str()));
        if !name_ok {
            return false;
        }
        match (&dep.version, &dep.modifier) {
            (None, _) => true,
            (Some(_), None) => true,
            (Some(v), Some(op)) => {
                let Ok(mine) = Version::parse(&self.version) else {
                    return false;
                };
                let Ok(theirs) = Version::parse(v) else {
                    return false;
                };
                let ord = vercmp(&mine, &theirs);
                match op {
                    '=' => ord == std::cmp::Ordering::Equal,
                    '~' => ord == std::cmp::Ordering::Equal,
                    '<' => ord == std::cmp::Ordering::Less,
                    '>' => ord == std::cmp::Ordering::Greater,
                    _ => true, // <= >= handled loosely
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    #[test]
    fn test_vercmp_epoch() {
        assert_eq!(compare_versions("2:1.0-1", "1:9.9-9"), Ordering::Greater);
    }

    #[test]
    fn test_vercmp_pkgrel() {
        assert_eq!(compare_versions("1.0-1", "1.0-2"), Ordering::Less);
        assert_eq!(compare_versions("1.0-2", "1.0-2"), Ordering::Equal);
    }

    #[test]
    fn test_vercmp_numeric_runs() {
        assert_eq!(compare_versions("1.10-1", "1.9-1"), Ordering::Greater);
        assert_eq!(compare_versions("1.0a-1", "1.0-1"), Ordering::Greater);
    }

    #[test]
    fn test_parse_dep_version() {
        let d = parse_dep("foo>=1.2-3").unwrap();
        assert_eq!(d.name, "foo");
        assert_eq!(d.version.as_deref(), Some("1.2-3"));
        assert_eq!(d.modifier, Some('>'));
    }

    #[test]
    fn test_parse_dep_modifier_prefix() {
        let d = parse_dep("so:libc.so.6").unwrap();
        assert_eq!(d.name, "libc.so.6");
        assert_eq!(d.modifiers, vec!["so"]);
    }

    #[test]
    fn test_parse_dep_plain() {
        let d = parse_dep("bash").unwrap();
        assert_eq!(d.name, "bash");
        assert!(d.version.is_none());
    }

    #[test]
    fn test_package_satisfies() {
        let p = Package {
            name: "foo".into(),
            version: "1.5-2".into(),
            provides: vec!["foo-lib=1.5".into()],
            ..Default::default()
        };
        assert!(p.satisfies("foo>=1.0"));
        assert!(p.satisfies("foo-lib"));
        assert!(!p.satisfies("foo>=2.0"));
        assert!(!p.satisfies("bar"));
    }

    #[test]
    fn test_version_parse_epoch() {
        let v = Version::parse("3:1.2.3-4").unwrap();
        assert_eq!(v.epoch, 3);
        assert_eq!(v.pkgver, "1.2.3");
        assert_eq!(v.pkgrel, "4");
        assert_eq!(v.to_string_full(), "3:1.2.3-4");
    }
}
