use super::*;

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

#[test]
fn versions_are_compared_by_number() {
    assert!(version("0.10.0") > version("0.9.9"));
    assert!(version("1.0.0") > version("0.99.99"));
    assert_eq!(version("0.3.0").to_string(), "0.3.0");
    assert!(Version::current().is_some());
}

#[test]
fn only_plain_versions_are_accepted() {
    for text in
        ["", "1.2", "1.2.3.4", "1.2.x", "1.2.3-beta", "+1.2.3", "1..3", "1.2.3/../x", "1.2.99999999999"]
    {
        assert_eq!(Version::parse(text), None, "{text}");
    }
}

#[test]
fn the_version_comes_from_the_address_of_this_project_only() {
    let address = version("1.2.3").page();
    assert_eq!(version_of(&address), Some(version("1.2.3")));
    assert_eq!(version_of("https://example.com/releases/tag/v1.2.3"), None);
    assert_eq!(version_of(RELEASES), None);
    assert_eq!(version_of(""), None);
}

#[test]
fn a_program_that_was_not_installed_is_not_replaced() {
    assert_eq!(way(), Way::Page);
}
