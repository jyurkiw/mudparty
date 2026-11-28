//! A party's file, `parties/<file>.yaml` (#132, design §17.4): a name, members in order, and
//! an optional leader. The file is named after the party.

use mp_config::{PartyFile, load_party, party_file_name};

#[test]
fn a_party_file_reads() {
    let p = PartyFile::from_yaml(
        "schema: 1\nname: Arena crew\nleader: Grond\nmembers: [Grond, Braven, Tzarst]\n",
    )
    .unwrap();
    assert_eq!(p.name, "Arena crew");
    assert_eq!(p.leader.as_deref(), Some("Grond"));
    assert_eq!(p.members, ["Grond", "Braven", "Tzarst"]);
}

#[test]
fn the_leader_is_the_first_member_unless_named() {
    let p = PartyFile::from_yaml("schema: 1\nname: Healers\nmembers: [Mira, Kade]\n").unwrap();
    assert_eq!(p.leader, None);
    assert_eq!(p.lead(), Some("Mira"));
    let named =
        PartyFile::from_yaml("schema: 1\nname: H\nleader: Kade\nmembers: [Mira, Kade]\n").unwrap();
    assert_eq!(named.lead(), Some("Kade"));
    let empty = PartyFile::from_yaml("schema: 1\nname: Empty\n").unwrap();
    assert!(empty.members.is_empty());
    assert_eq!(empty.lead(), None);
}

#[test]
fn a_party_file_is_named_after_the_party() {
    assert_eq!(party_file_name("Arena crew").unwrap(), "arena-crew");
    assert_eq!(
        party_file_name("  Night_Shift-2 ").unwrap(),
        "night_shift-2"
    );
    for bad in ["", "   ", "a/b", "dots.are.out", &"x".repeat(31)] {
        assert!(party_file_name(bad).is_err(), "{bad:?}");
    }
    assert!(party_file_name(&"x".repeat(30)).is_ok());
}

#[test]
fn a_bad_party_file_is_refused() {
    for (yaml, field) in [
        ("schema: 2\nname: A\n", "schema"),
        ("schema: 1\nname: \"a/b\"\n", "name"),
        ("schema: 1\nname: A\nmembers: [Mira, Mira]\n", "members"),
        ("schema: 1\nname: A\nmembers: [\"\"]\n", "members"),
        ("schema: 1\nname: A\nbanker: Mira\n", ""),
    ] {
        let e = PartyFile::from_yaml(yaml).unwrap_err();
        assert!(
            e.field.as_deref().unwrap_or("") == field,
            "{yaml}: {e} (field {:?})",
            e.field
        );
    }
}

#[test]
fn it_writes_as_it_reads() {
    let p = PartyFile::new("Arena crew");
    let mut q = p.clone();
    q.members = vec!["Grond".into(), "Braven".into()];
    q.leader = Some("Braven".into());
    for p in [p, q] {
        assert_eq!(PartyFile::from_yaml(&p.to_yaml()).unwrap(), p);
    }
}

#[test]
fn a_loaded_party_has_its_revision() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("arena-crew.yaml");
    std::fs::write(&path, "schema: 1\nname: Arena crew\nmembers: [Grond]\n").unwrap();
    let l = load_party(&path).unwrap();
    assert_eq!(l.value.members, ["Grond"]);
    assert_eq!(l.rev.len(), 12);
}
