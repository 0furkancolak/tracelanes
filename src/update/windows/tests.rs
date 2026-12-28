use super::*;

const HASH: &str = "d2036ad70400b1a879bf440fa77970f8d71a80c9856383cd9f65a3984df67052";

#[test]
fn the_hash_belongs_to_the_named_file() {
    let sums = format!("{}  other.exe\n{HASH}  setup.exe\n", "0".repeat(HASH_LENGTH));
    assert_eq!(listed_hash(&sums, "setup.exe").as_deref(), Some(HASH));
    assert_eq!(listed_hash(&sums, "up.exe"), None);
    assert_eq!(listed_hash("abc  setup.exe", "setup.exe"), None);
}

#[test]
fn the_system_computes_the_hash_of_a_file() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a b.txt");
    fs::write(&file, "abc").unwrap();
    let output = quiet(CERTUTIL).arg("-hashfile").arg(&file).arg("SHA256").output().unwrap();
    let hash = printed_hash(&String::from_utf8_lossy(&output.stdout));
    let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert_eq!(hash.as_deref(), Some(expected));
}

#[test]
fn only_a_copy_from_the_setup_program_is_replaced() {
    let folder = tempfile::tempdir().unwrap();
    let program = folder.path().join("program.exe");
    assert!(!can_replace(&program));
    fs::write(folder.path().join(UNINSTALLER), "").unwrap();
    assert!(can_replace(&program));
}
