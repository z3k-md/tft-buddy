//! Import, and the team code in the state.

use super::*;

#[test]
fn import_makes_an_auto_placed_plan() {
    let dir = TempDir::new("import");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Jinx19"));
    let out = apply(
        &mut s,
        PlanEdit::Import {
            code: "Team code: 0243f4434383f43fb41e412400407000TFTSet19 (Zeri)".into(),
            name: None,
        },
    )
    .unwrap();
    let st = out.state;
    assert_eq!(st.active.name, "Imported");
    assert_eq!(st.saved.len(), 2);
    let ids: Vec<&str> = st.active.units.iter().map(|u| u.unit_id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "DA_Yorick19",
            "DA_Zeri19",
            "DA_Vi19",
            "DA_Bard19",
            "DA_DrMundo19",
            "DA_Nunu19",
            "DA_Leona19",
            "DA_Galio19",
            "DA_Jax19"
        ]
    );
    let c = set19();
    for u in &st.active.units {
        let h = u.hex.expect("9 units all fit");
        let front = c.unit(&u.unit_id).unwrap().front_liner();
        assert_eq!(h.row <= 1, front, "{}", u.unit_id);
    }
    assert_eq!(
        out.report,
        Some(EditReport::Import(ImportReport {
            added: ids.iter().map(|s| s.to_string()).collect(),
            unknown_ids: vec![],
            set: "TFTSet19".into()
        }))
    );
    assert_eq!(
        *active_code(&st),
        TeamCodeExport::Ok {
            code: "0243f4434383f43fb41e412400407000TFTSet19".into()
        }
    );

    // A second import has the same name, and isn't saved either; a PBE code loads; unknown ids are reported.
    let out = apply(
        &mut s,
        PlanEdit::Import {
            code: "023e9fff445000000000000000000000None".into(),
            name: None,
        },
    )
    .unwrap();
    assert_eq!(out.state.active.name, "Imported");
    assert!(out.state.saved.iter().all(|p| !p.saved));
    let Some(EditReport::Import(r)) = out.report else {
        panic!()
    };
    assert_eq!(
        (r.added, r.unknown_ids, r.set.as_str()),
        (
            vec!["DA_19_Ahri".to_owned(), "DA_Zoe19".to_owned()],
            vec![0xfff],
            PBE_SET
        )
    );
    let st = ok(
        &mut s,
        PlanEdit::Import {
            code: "023e9000000000000000000000000000TFTSet19".into(),
            name: Some("Ahri".into()),
        },
    );
    assert_eq!(st.active.name, "Ahri");

    let import = |code: &str| PlanEdit::Import {
        code: code.into(),
        name: None,
    };
    assert_eq!(refused(&mut s, import("hello")), EditErrorCode::NotACode);
    assert_eq!(
        refused(&mut s, import("023e93f7429000000000000000000000TFTSet18")),
        EditErrorCode::OtherSet
    );
    assert_eq!(
        refused(&mut s, import("01122E0834040238073B00TFTSet13")),
        EditErrorCode::OtherSet
    );
    assert_eq!(
        refused(&mut s, import("02fff000000000000000000000000000TFTSet19")),
        EditErrorCode::NoKnownUnits
    );
    assert_eq!(
        refused(
            &mut s,
            PlanEdit::Import {
                code: "023e9000000000000000000000000000TFTSet19".into(),
                name: Some("".into())
            }
        ),
        EditErrorCode::BadName
    );
    // With both wrong, the code is what the refusal is about.
    let both = PlanEdit::Import {
        code: "hello".into(),
        name: Some("".into()),
    };
    assert_eq!(refused(&mut s, both), EditErrorCode::NotACode);
    let e = apply(&mut s, import("023e93f7429000000000000000000000TFTSet18")).unwrap_err();
    assert!(e.message.contains("Set 18"), "{}", e.message);
}

#[test]
fn the_state_carries_the_team_code() {
    let dir = TempDir::new("code");
    let mut s = open(&dir);
    ok(&mut s, add("DA_19_Ahri"));
    ok(&mut s, add("DA_19_Ahri"));
    let st = ok(&mut s, add("DA_Zoe19"));
    assert_eq!(
        *active_code(&st),
        TeamCodeExport::Ok {
            code: "023e9445000000000000000000000000TFTSet19".into()
        }
    );
    let c = set19();
    for u in c.units.iter().take(9) {
        ok(&mut s, add(&u.id));
    }
    assert!(matches!(
        active_code(&s.state()),
        TeamCodeExport::Refused {
            reason: ExportRefusal::TooMany,
            ..
        }
    ));
}

#[test]
fn add_comp_makes_an_auto_placed_plan_and_skips_what_it_cannot_add() {
    let dir = TempDir::new("add-comp");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Jinx19"));
    let unit_ids = [
        "DA_Bard19",
        "DA_Galio19",
        "DA_Kayle19",
        "DA_NotAUnit",
        "DA_Galio19",
        "DA_Galio19",
    ]
    .map(String::from)
    .to_vec();
    let out = apply(
        &mut s,
        PlanEdit::AddComp {
            name: Some("Swiftstriker Kayle".into()),
            unit_ids,
            bonus_traits: vec!["DA_Arcanist19".into(), "DA_NotATrait".into()],
            browsed: false,
        },
    )
    .unwrap();
    let st = out.state;
    assert_eq!(st.active.name, "Swiftstriker Kayle");
    assert_eq!(st.active.bonus_traits, ["DA_Arcanist19"]);
    assert_eq!(st.saved[1].bonus_traits, ["DA_Arcanist19"]);
    assert_eq!(st.saved.len(), 2);
    assert!(!st.can_undo);
    let ids: Vec<&str> = st.active.units.iter().map(|u| u.unit_id.as_str()).collect();
    // The third Galio is past the cap.
    assert_eq!(ids, ["DA_Bard19", "DA_Galio19", "DA_Kayle19", "DA_Galio19"]);
    let c = set19();
    for u in &st.active.units {
        let h = u.hex.expect("four units fit");
        assert_eq!(
            h.row <= 1,
            c.unit(&u.unit_id).unwrap().front_liner(),
            "{}",
            u.unit_id
        );
    }
    assert_eq!(
        out.report,
        Some(EditReport::AddComp(AddCompReport {
            added: ids.iter().map(|s| s.to_string()).collect(),
            skipped: vec!["DA_NotAUnit".into(), "DA_Galio19".into()],
        }))
    );

    // Without a name Rust picks one; nothing known is refused and changes nothing.
    let out = apply(
        &mut s,
        PlanEdit::AddComp {
            name: None,
            unit_ids: vec!["DA_Jinx19".into()],
            bonus_traits: vec![],
            browsed: false,
        },
    )
    .unwrap();
    assert_eq!(out.state.active.name, "Comp");
    let before = out.state.saved.len();
    let e = apply(
        &mut s,
        PlanEdit::AddComp {
            name: None,
            unit_ids: vec!["DA_NotAUnit".into()],
            bonus_traits: vec![],
            browsed: false,
        },
    )
    .unwrap_err();
    assert_eq!(e.code, EditErrorCode::NoKnownUnits);
    assert_eq!(s.state().saved.len(), before);
    // A bad name is refused first.
    let both = PlanEdit::AddComp {
        name: Some(" ".into()),
        unit_ids: vec!["DA_NotAUnit".into()],
        bonus_traits: vec![],
        browsed: false,
    };
    assert_eq!(refused(&mut s, both), EditErrorCode::BadName);
}

#[test]
fn whole_teams_are_placed_by_who_holds_items() {
    let dir = TempDir::new("place-by-items");
    let mut s = open(&dir);
    // Finds the holders of the edit's team as the app does, by its +1 traits too.
    let place = |s: &mut PlanStore, edit: PlanEdit| {
        let team = s.team_of(&edit).expect("a whole team");
        let holders: &[&str] = match &team.bonus_traits[..] {
            [] => &["DA_Swain19", "DA_Pyke19"],
            _ => &["DA_Galio19", "DA_Locke19"],
        };
        let holders: Vec<String> = holders.iter().map(|id| id.to_string()).collect();
        apply_for(s, edit, &holders).unwrap().state
    };
    let team = ["Pyke", "Locke", "Alistar", "Swain", "Galio"].map(|n| format!("DA_{n}19"));
    let comp = |bonus_traits: &[&str]| PlanEdit::AddComp {
        name: None,
        unit_ids: team.to_vec(),
        bonus_traits: bonus_traits.iter().map(|t| t.to_string()).collect(),
        browsed: false,
    };
    let st = place(&mut s, comp(&[]));
    let by_swain = [hex(1, 5), hex(0, 4), hex(0, 5), hex(0, 1), hex(0, 2)];
    assert_eq!(hexes(&s), by_swain);
    // The Idol has the middle of the front row.
    assert_eq!(st.active.summons[0].hex, hex(0, 3));

    let TeamCodeExport::Ok { code, .. } = active_code(&st).clone() else {
        panic!("a code");
    };
    place(&mut s, PlanEdit::Import { code, name: None });
    let stands = |s: &PlanStore, id: &str| s.active().units.iter().find(|u| u.unit_id == id)?.hex;
    for (id, hex) in team.iter().zip(by_swain) {
        assert_eq!(stands(&s, id), hex, "{id} from a code");
    }

    place(&mut s, comp(&["DA_Arcanist19"]));
    let by_galio = [hex(0, 4), hex(1, 5), hex(0, 5), hex(0, 2), hex(0, 1)];
    assert_eq!(hexes(&s), by_galio);

    // A board filled goes by the +1 traits it has.
    let fill = |unit_ids: &[String]| PlanEdit::Fill {
        unit_ids: unit_ids.to_vec(),
    };
    place(&mut s, fill(&team[..1]));
    place(&mut s, fill(&team));
    assert_eq!(hexes(&s), by_galio);

    assert_eq!(s.team_of(&add("DA_Pyke19")), None, "one unit is no team");
    assert_eq!(s.team_of(&fill(&["DA_NotAUnit".into()])), None);
}
