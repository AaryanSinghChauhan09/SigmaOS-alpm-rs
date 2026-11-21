use sigmaos_alpm_rs::*;
use std::cmp::Ordering;

#[test]
fn vercmp_orders_versions() {
    assert_eq!(compare_versions("1.0-1", "1.0-2"), Ordering::Less);
    assert_eq!(compare_versions("2:1.0-1", "1:9.9-9"), Ordering::Greater);
}

#[test]
fn parse_dep_extracts_name_version_modifiers() {
    let d = parse_dep("so:libfoo.so>=1.2").unwrap();
    assert_eq!(d.name, "libfoo.so");
    assert_eq!(d.version.as_deref(), Some("1.2"));
    assert_eq!(d.modifiers, vec!["so"]);
}

#[test]
fn package_satisfies_dep_spec() {
    let p = Package {
        name: "foo".into(),
        version: "1.2-1".into(),
        provides: vec!["foo-virt".into()],
        ..Default::default()
    };
    assert!(p.satisfies("foo>=1.0"));
    assert!(p.satisfies("foo-virt"));
    assert!(!p.satisfies("foo>=2.0"));
}
