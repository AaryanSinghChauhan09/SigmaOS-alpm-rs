use sigmaos_alpm_rs::{compare_versions, parse_dep, vercmp, Package, Version};
use std::cmp::Ordering;

#[test]
fn epoch_dominates_comparison() {
    assert_eq!(compare_versions("1:0.1-1", "0:99.0-1"), Ordering::Greater);
}

#[test]
fn version_parse_and_format_roundtrip() {
    let v = Version::parse("2:1.2.3-4").unwrap();
    assert_eq!(v.to_string_full(), "2:1.2.3-4");
}

#[test]
fn vercmp_equal_versions() {
    assert_eq!(
        vercmp(
            &Version::parse("1.0-1").unwrap(),
            &Version::parse("1.0-1").unwrap()
        ),
        Ordering::Equal
    );
}

#[test]
fn package_default_is_empty() {
    assert_eq!(Package::default().name, "");
}
