use super::*;

#[test]
fn the_choice_is_kept_and_on_at_first() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("settings");
    assert_eq!(read_in(&folder), Checks::On);
    write_in(&folder, Checks::On).unwrap();
    for checks in [Checks::Off, Checks::Off, Checks::On] {
        write_in(&folder, checks).unwrap();
        assert_eq!(read_in(&folder), checks);
    }
}
