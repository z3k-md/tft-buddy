//! Team codes (docs/team-codes.md, tests/fixtures/team_codes.json).

use super::*;

#[derive(Deserialize)]
struct TeamCodes {
    set: String,
    units: Vec<TableUnit>,
    decode: Vec<DecodeCase>,
    decode_raw: Vec<RawCase>,
    encode: Vec<EncodeCase>,
    import: Vec<ImportCase>,
    encode_refused: Vec<RefusedCase>,
    invalid: Vec<InvalidCase>,
}

#[derive(Deserialize)]
struct TableUnit {
    id: String,
    planner_id: u16,
}

#[derive(Deserialize)]
struct DecodeCase {
    name: String,
    text: String,
    set: String,
    units: Vec<String>,
}

#[derive(Deserialize)]
struct RawCase {
    name: String,
    text: String,
    version: u8,
    set: String,
    ids: Vec<u16>,
}

#[derive(Deserialize)]
struct EncodeCase {
    name: String,
    units: Vec<String>,
    set: String,
    code: String,
}

#[derive(Deserialize)]
struct ImportCase {
    name: String,
    text: String,
    error: Option<String>,
    units: Option<Vec<String>>,
    unknown: Option<Vec<u16>>,
}

#[derive(Deserialize)]
struct RefusedCase {
    units: Vec<String>,
    error: String,
}

#[derive(Deserialize)]
struct InvalidCase {
    text: String,
    why: String,
}

#[test]
fn team_codes_match_the_vectors() {
    let t: TeamCodes = fixture("team_codes.json");
    let c = set19();
    assert_eq!(t.set, c.set_name());
    assert_eq!(t.units.len(), c.units.len());
    for u in &t.units {
        assert_eq!(
            c.unit(&u.id).unwrap().planner_id,
            Some(u.planner_id),
            "{}",
            u.id
        );
    }

    for d in &t.decode {
        let r = team_code::import(&c, &d.text).unwrap_or_else(|e| panic!("{}: {e:?}", d.name));
        assert_eq!(r.added, d.units, "{}", d.name);
        assert_eq!(r.set, d.set, "{}", d.name);
        assert!(r.unknown_ids.is_empty(), "{}", d.name);
    }
    for d in &t.decode_raw {
        let read = team_code::import(&c, &d.text);
        if d.version == 2 && d.set == t.set {
            let id = |unit: &String| c.unit(unit).unwrap().planner_id.unwrap();
            let ids: Vec<u16> = read.unwrap().added.iter().map(id).collect();
            assert_eq!(ids, d.ids, "{}", d.name);
        } else {
            assert_eq!(
                read.unwrap_err().code,
                EditErrorCode::OtherSet,
                "{}",
                d.name
            );
        }
    }
    for e in &t.encode {
        if e.set == c.set_name() {
            let export = team_code::export(&c, e.units.iter().map(String::as_str));
            assert_eq!(
                export,
                TeamCodeExport::Ok {
                    code: e.code.clone()
                },
                "{}",
                e.name
            );
        }
        // And back.
        let r = team_code::import(&c, &e.code).unwrap();
        let mut unique = e.units.clone();
        unique.dedup();
        assert_eq!(r.added, unique, "{}", e.name);
    }
    for i in &t.import {
        let got = team_code::import(&c, &i.text);
        match (&i.error, got) {
            (Some(want), Err(e)) => {
                let code = match want.as_str() {
                    "other-set" => EditErrorCode::OtherSet,
                    "no-known-units" => EditErrorCode::NoKnownUnits,
                    "not-a-code" => EditErrorCode::NotACode,
                    other => panic!("{other}"),
                };
                assert_eq!(e.code, code, "{}", i.name);
            }
            (None, Ok(r)) => {
                assert_eq!(Some(&r.added), i.units.as_ref(), "{}", i.name);
                assert_eq!(Some(&r.unknown_ids), i.unknown.as_ref(), "{}", i.name);
            }
            (want, got) => panic!("{}: wanted {want:?}, got {got:?}", i.name),
        }
    }
    for r in &t.encode_refused {
        let export = team_code::export(&c, r.units.iter().map(String::as_str));
        let TeamCodeExport::Refused { reason, missing } = export else {
            panic!("{:?} encoded", r.units)
        };
        let want = match r.error.as_str() {
            "empty" => ExportRefusal::Empty,
            "too-many" => ExportRefusal::TooMany,
            "no-id" => ExportRefusal::NoId,
            other => panic!("{other}"),
        };
        assert_eq!(reason, want);
        if want == ExportRefusal::NoId {
            assert_eq!(missing, ["TFT19_Elise"]);
        }
    }
    for i in &t.invalid {
        assert_eq!(
            team_code::import(&c, &i.text).unwrap_err().code,
            EditErrorCode::NotACode,
            "{}",
            i.why
        );
    }
}

#[test]
fn a_code_is_found_in_the_text_around_it() {
    let c = set19();
    let read = |text: &str| team_code::import(&c, text).map(|r| r.added);
    let ahri = || Ok(vec!["DA_19_Ahri".to_owned()]);
    let code = "023e9000000000000000000000000000TFTSet19";
    assert_eq!(read(&format!("é{code}é")), ahri());
    assert_eq!(read(&format!("{code}_ next")), ahri());
    assert_eq!(read(&format!("{code}_Act2")), ahri());
    // After a lookalike, and after an old code.
    assert_eq!(read(&format!("02zz {code}")), ahri());
    assert_eq!(
        read(&format!("010102030405060708090ATFTSet13 {code}")),
        ahri()
    );
    for glued in [
        format!("{code}abc"),
        code.replace("19", ""),
        code.replace("TFTSet19", "Nonex"),
    ] {
        assert_eq!(
            read(&glued).unwrap_err().code,
            EditErrorCode::NotACode,
            "{glued}"
        );
    }
}

#[test]
fn a_code_from_another_set_says_which() {
    let said = |text| team_code::import(&set19(), text).unwrap_err().message;
    assert_eq!(
        said("023e9000000000000000000000000000TFTSet18_Act2"),
        "This code is for Set 18, not Set 19"
    );
    assert_eq!(
        said("010102030405060708090ATFTSet13"),
        "This code is for Set 13 (an old code format), not Set 19"
    );
}

#[test]
fn export_refuses_units_without_a_planner_id_first() {
    let mut c = set19();
    let jinx = c.units.iter_mut().find(|u| u.id == "DA_Jinx19").unwrap();
    jinx.planner_id = None;
    let many: Vec<&str> = c.units.iter().take(12).map(|u| u.id.as_str()).collect();
    let mut units = many.clone();
    units.push("DA_Jinx19");
    assert_eq!(
        team_code::export(&c, units),
        TeamCodeExport::Refused {
            reason: ExportRefusal::NoId,
            missing: vec!["DA_Jinx19".into()]
        }
    );
}
