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
        let code = team_code::decode(&d.text).unwrap_or_else(|| panic!("{}", d.name));
        assert_eq!(
            (code.version, code.set.as_str(), &code.ids),
            (d.version, d.set.as_str(), &d.ids),
            "{}",
            d.name
        );
    }
    for e in &t.encode {
        let ids: Vec<u16> = e
            .units
            .iter()
            .map(|u| c.unit(u).unwrap().planner_id.unwrap())
            .collect();
        assert_eq!(
            team_code::encode(&ids, &e.set).as_deref(),
            Some(e.code.as_str()),
            "{}",
            e.name
        );
        if e.set == c.set_name() {
            let export = team_code::export_units(&c, e.units.iter().map(String::as_str));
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
        let export = team_code::export_units(&c, r.units.iter().map(String::as_str));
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
        assert_eq!(team_code::decode(&i.text), None, "{}", i.why);
        assert_eq!(
            team_code::import(&c, &i.text).unwrap_err().code,
            EditErrorCode::NotACode,
            "{}",
            i.why
        );
    }
}

#[test]
fn team_code_edge_cases() {
    use team_code::{decode, encode};
    // Suffix parts, and what may sit next to a code.
    let code = decode("(023e9000000000000000000000000000TFTSet19_Act2)").unwrap();
    assert_eq!(code.set, "TFTSet19_Act2");
    let code = decode("023e9000000000000000000000000000TFTSet19_ next").unwrap();
    assert_eq!(code.set, "TFTSet19");
    assert_eq!(decode("023e9000000000000000000000000000TFTSet19abc"), None);
    assert_eq!(decode("023e9000000000000000000000000000TFTSet"), None);
    assert_eq!(decode("023e9000000000000000000000000000Nonex"), None);
    // A later code is found when an earlier lookalike isn't one.
    let code = decode("02zz 023e9000000000000000000000000000TFTSet19").unwrap();
    assert_eq!(code.ids, [0x3e9]);
    // A v2 code wins over an earlier v1 code.
    let code =
        decode("010102030405060708090ATFTSet13 023e9000000000000000000000000000TFTSet19").unwrap();
    assert_eq!(code.version, 2);
    // Non-ASCII around a code is fine.
    assert!(decode("é023e9000000000000000000000000000TFTSet19é").is_some());

    assert_eq!(encode(&[], "TFTSet19"), None);
    assert_eq!(encode(&[0], "TFTSet19"), None);
    assert_eq!(encode(&[0x1000], "TFTSet19"), None);
    assert_eq!(encode(&[1], "Set19"), None);
    assert_eq!(encode(&(1..=11).collect::<Vec<_>>(), "TFTSet19"), None);
    assert_eq!(
        encode(&[1, 1, 2], "TFTSet19").unwrap(),
        "02001002000000000000000000000000TFTSet19"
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
        team_code::export_units(&c, units),
        TeamCodeExport::Refused {
            reason: ExportRefusal::NoId,
            missing: vec!["DA_Jinx19".into()]
        }
    );
}
