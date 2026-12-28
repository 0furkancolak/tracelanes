use super::*;

fn app_with(folder: &Path, name: &str, contents: &str) -> PathBuf {
    let app = folder.join(name);
    fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
    fs::write(app.join("Contents/MacOS/program"), contents).unwrap();
    app
}

fn contents(app: &Path) -> String {
    fs::read_to_string(app.join("Contents/MacOS/program")).unwrap()
}

#[test]
fn only_a_program_inside_an_app_belongs_to_one() {
    let app = |path: &str| app_of(Path::new(path));
    assert_eq!(app("/Applications/My App.app/Contents/MacOS/x"), Some("/Applications/My App.app".into()));
    assert_eq!(app("/opt/tools/bin/x"), None);
    assert_eq!(app("/a/b.app/Contents/Resources/x"), None);
    assert_eq!(app("/x"), None);
}

#[test]
fn an_app_in_a_changing_place_is_not_replaced() {
    let folder = tempfile::tempdir().unwrap();
    let app = app_with(folder.path(), "A.app", "");
    assert!(can_replace(&app.join("Contents/MacOS/program")));
    let moved = app_with(&folder.path().join("AppTranslocation"), "A.app", "");
    assert!(!can_replace(&moved.join("Contents/MacOS/program")));
}

#[test]
fn the_new_app_takes_the_place_of_the_old_one() {
    let folder = tempfile::tempdir().unwrap();
    let app = app_with(folder.path(), "A.app", "old");
    let new = app_with(folder.path(), "new.app", "new");
    replace(&app, &new).unwrap();
    assert_eq!(contents(&app), "new");
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
}

#[test]
fn the_old_app_stays_when_there_is_no_new_one() {
    let folder = tempfile::tempdir().unwrap();
    let app = app_with(folder.path(), "A.app", "old");
    assert!(replace(&app, &folder.path().join("missing.app")).is_err());
    assert_eq!(contents(&app), "old");
}

#[test]
fn an_app_without_the_signature_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let app = app_with(folder.path(), "A.app", "");
    let error = check(&app, Version::parse("1.0.0").unwrap()).unwrap_err();
    assert!(error.to_string().contains("signature"), "{error}");
}
