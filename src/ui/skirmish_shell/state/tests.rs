//! Unit tests for the skirmish shell state modules.

use super::combos::apply_combo_selection as apply_combo_selection_for_test;
use super::*;
use crate::map::preview::PreviewSection;
use crate::map::scenario_menu::MapMenuEntry;
use crate::map::skirmish_scenarios::{SkirmishScenarioRecord, SkirmishScenarioSource};
use crate::map::waypoints::Waypoint;
use crate::rules::ini_parser::IniFile;
use crate::skirmish_launch::{LaunchCountry, LaunchStartPosition};
use crate::skirmish_modes::stock_skirmish_modes;
use crate::ui::shell::page::PageCue;
use crate::ui::skirmish_shell::layout::compute_choose_map_modal_layout;

// The page's widgets driven as the app drives them ([`page::pointer`]): one
// shell controller per test thread, with the layout and maps of the last
// call for the reads that take neither.
thread_local! {
    static PAGE: std::cell::RefCell<(
        crate::ui::shell::controller::DialogController,
        Option<(super::super::SkirmishShellLayout, Vec<MapMenuEntry>)>,
        (i32, i32),
    )> = Default::default();
    static SOUNDS: std::cell::RefCell<Vec<PageCue>> = Default::default();
}

fn test_map_entry_with_starts(name: &str, start_count: usize) -> MapMenuEntry {
    MapMenuEntry {
        file_name: name.to_string(),
        display_name: name.to_string(),
        author: None,
        preview: PreviewSection::default(),
        multiplayer_start_waypoints: (0..start_count)
            .map(|idx| Waypoint {
                index: idx as u32,
                rx: idx as u16,
                ry: idx as u16,
            })
            .collect(),
        player_capacity: i32::try_from(start_count).expect("test capacity fits i32"),
        preview_source_bounds: None,
    }
}

fn test_scenario_record(
    source_ordinal: usize,
    name: &str,
    game_modes: &str,
) -> SkirmishScenarioRecord {
    // Loose-map headers spell the mode-filter key `GameMode`, singular.
    let ini = IniFile::from_str(&format!("[Basic]\nName={name}\nGameMode={game_modes}\n"));
    SkirmishScenarioRecord::concrete_from_ini(
        source_ordinal,
        SkirmishScenarioSource::LooseMap(format!("{name}.yrm")),
        &format!("{name}.yrm"),
        &ini,
    )
}

fn controlled_country_shell() -> SkirmishShellState {
    let ids = [
        "Americans",
        "Alliance",
        "French",
        "Germans",
        "British",
        "Africans",
        "Arabs",
        "Confederation",
        "Russians",
        "YuriCountry",
    ];
    let mut ini = String::from("[Countries]\n");
    for (index, id) in ids.iter().enumerate() {
        ini.push_str(&format!("{index}={id}\n"));
    }
    for id in ids {
        ini.push_str(&format!("[{id}]\nMultiplay=yes\nUIName=NAME:{id}\n"));
    }
    let rules = crate::rules::ruleset::RuleSet::from_ini(&IniFile::from_str(&ini)).unwrap();
    let mut shell = SkirmishShellState::default();
    shell.refresh_country_catalog(&rules);
    shell
}

#[test]
fn country_catalog_uses_registered_identity_and_shared_native_eligibility() {
    let rules = crate::rules::ruleset::RuleSet::from_ini(&IniFile::from_str(
        "[Countries]\n0=Hidden\n1=Allocated\n2=Passive\n3=NoCaption\n[Hidden]\nMultiplay=no\nUIName=NAME:Hidden\n[Allocated]\nMultiplay=yes\nUIName=NAME:Allocated\n[Passive]\nMultiplay=yes\nMultiplayPassive=yes\nUIName=NAME:Passive\n[NoCaption]\nMultiplay=yes\n"
    )).unwrap();
    let expected = vec![
        SkirmishComboItem::Country(SkirmishCountryChoice::Random),
        SkirmishComboItem::Country(SkirmishCountryChoice::Country(
            LaunchCountry::from_country_index(1),
        )),
        SkirmishComboItem::Country(SkirmishCountryChoice::Country(
            LaunchCountry::from_country_index(2),
        )),
    ];
    assert_eq!(country_choices(&rules), expected);
    let mut shell = SkirmishShellState::default();
    shell.refresh_country_catalog(&rules);
    assert_eq!(combo_items(&shell, &[], SkirmishComboId::Side(1)), expected);
    // VERA: the player's own list ends with Observer.
    let mut player = expected;
    player.push(SkirmishComboItem::Country(SkirmishCountryChoice::Observer));
    assert_eq!(combo_items(&shell, &[], SkirmishComboId::Side(0)), player);
}

#[test]
fn choose_map_modal_cancel_restores_saved_selection_accept_uses_highlight() {
    let modes = stock_skirmish_modes();
    let records = vec![
        test_scenario_record(0, "first", "standard"),
        test_scenario_record(1, "second", "standard"),
    ];
    let layout = compute_choose_map_modal_layout(800, 600);
    let mut modal = ChooseMapModalState::open(
        crate::ui::skirmish_shell::ChooseMapContext::Skirmish,
        1,
        Some(0),
        &modes,
        &records,
        &layout,
    );

    modal.highlighted_filtered_index = Some(1);

    assert_eq!(
        modal.accept_selection(),
        Some(ChooseMapSelection {
            mode: 1.into(),
            record_index: Some(1),
        })
    );
    assert_eq!(
        modal.cancel_selection(),
        ChooseMapSelection {
            mode: 1.into(),
            record_index: Some(0),
        }
    );
}

#[test]
fn a_random_map_that_could_not_be_saved_says_so_over_the_hidden_chooser() {
    let layout = compute_choose_map_modal_layout(800, 600);
    let mut chooser = ChooseMapModalState::open(
        crate::ui::skirmish_shell::ChooseMapContext::Skirmish,
        1,
        None,
        &[],
        &[],
        &layout,
    );
    chooser.hide(); // The random-map run hid it.
    chooser.show_random_map_failure();
    // VERA: OK never goes on with Use Map, as no random map is selected.
    let prompt = chooser.message_box.expect("the failure box");
    assert_eq!(prompt.answer(true), ChooseMapPromptAnswer::Close);
    assert!(chooser.is_hidden());
    assert!(chooser.close_prompt());
    assert!(!chooser.is_hidden());
}

#[test]
fn status_help_keys_use_verified_stt_mappings() {
    assert_eq!(
        status_help_key_for_hover(SkirmishHoverTarget::OwnerDrawButton(
            OwnerDrawButton::StartGame0x617
        )),
        Some("STT:SkirmishButtonStartGame")
    );
    assert_eq!(
        status_help_key_for_hover(SkirmishHoverTarget::PlayerName0x6a0),
        Some("STT:SkirmishEditPlayer")
    );
    assert_eq!(
        status_help_key_for_hover(SkirmishHoverTarget::StatusHelp0x695),
        None
    );
    assert_eq!(
        status_help_key_for_hover(SkirmishHoverTarget::Checkbox(
            SkirmishCheckboxId::ShortGame0x54e
        )),
        Some("STT:SkirmishCBoxShortGame")
    );
    assert_eq!(
        status_help_key_for_hover(SkirmishHoverTarget::Trackbar(
            SkirmishTrackbarId::Credits0x511
        )),
        Some("STT:SkirmishSliderCredits")
    );
    assert_eq!(
        status_help_key_for_hover(SkirmishHoverTarget::MapPreview0x468),
        Some("STT:SkirmishMapThumbnail")
    );
    assert_eq!(
        status_help_key_for_hover(SkirmishHoverTarget::ComboFace(SkirmishComboId::Side(0))),
        Some("STT:SkirmishComboCountry")
    );
    assert_eq!(
        status_help_key_for_hover(SkirmishHoverTarget::ComboFace(SkirmishComboId::Start(0))),
        Some("STT:HostComboStart")
    );
    assert_eq!(
        status_help_key_for_hover(SkirmishHoverTarget::ComboFace(SkirmishComboId::Team(0))),
        Some("STT:HostComboTeam")
    );
}

#[test]
fn status_help_color_row_uses_item_specific_stt_with_generic_miss_fallback() {
    for (item, key) in [
        (
            SkirmishComboItem::ColorSentinel(-2),
            "STT:PlayerColorRandom",
        ),
        (SkirmishComboItem::Color(0), "STT:PlayerColorGold"),
        (SkirmishComboItem::Color(5), "STT:PlayerColorSkyBlue"),
        (SkirmishComboItem::Color(7), "STT:PlayerColorPink"),
        (SkirmishComboItem::Color(8), "STT:PlayerColorObserver"),
    ] {
        assert_eq!(
            status_help_key_for_hover(SkirmishHoverTarget::ComboItem {
                id: SkirmishComboId::Color(0),
                item,
            }),
            Some(key)
        );
    }

    assert_eq!(
        status_help_key_for_hover(SkirmishHoverTarget::ComboItem {
            id: SkirmishComboId::Color(0),
            item: SkirmishComboItem::Color(9),
        }),
        Some("STT:SkirmishComboColor")
    );
    assert_eq!(
        status_help_key_for_hover(SkirmishHoverTarget::ComboFace(SkirmishComboId::Color(0))),
        Some("STT:SkirmishComboColor")
    );
}

/// The help table lookup `0x006040B0` executed for `dialog`'s `control`
/// (`tools/storage_oracle/shell_help_keys.py`).
fn native_help_key(dialog: u64, control: u64) -> Option<String> {
    let fixture: serde_json::Value = serde_json::from_str(crate::test_fixture::text(
        "tools/storage_oracle/shell_help_keys.json",
    ))
    .unwrap();
    let case = fixture["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["dialog_id"] == dialog && case["control_id"] == control)
        .unwrap_or_else(|| panic!("no help case for {dialog:#x}/{control:#x}"));
    case["help"].as_str().map(str::to_owned)
}

#[test]
fn choose_map_help_keys_match_the_native_table() {
    for (target, id) in [
        (ChooseMapHoverTarget::ModeList0x6eb, 0x6EB),
        (ChooseMapHoverTarget::MapList0x553, 0x553),
        (ChooseMapHoverTarget::Preview0x468, 0x468),
        (ChooseMapHoverTarget::StatusHelp0x695, 0x695),
        (
            ChooseMapHoverTarget::Button(ChooseMapModalButton::UseMap0x6c5),
            0x6C5,
        ),
        (
            ChooseMapHoverTarget::Button(ChooseMapModalButton::CreateRandomMap0x583),
            0x583,
        ),
        (
            ChooseMapHoverTarget::Button(ChooseMapModalButton::Cancel0x5c0),
            0x5C0,
        ),
    ] {
        assert_eq!(
            status_help_key_for_choose_map_hover(target).map(str::to_owned),
            native_help_key(0x6B, id),
            "{id:#x}"
        );
    }
}

#[test]
fn ares_country_catalog_sorts_hides_and_exposes_flag_and_status() {
    use crate::rules::ini_parser::IniFile;
    let _ares = crate::rules::ares_switch::read_ares_way(true);
    let ini = IniFile::from_str(
        "[Countries]\n0=Low\n1=High\n2=Hidden\n3=Custom\n\
         [Low]\nMultiplay=yes\nUIName=NAME:Low\nListIndex=10\n\
         [High]\nMultiplay=yes\nUIName=NAME:High\nListIndex=1\n\
         [Hidden]\nMultiplay=yes\nUIName=NAME:Hidden\nListIndex=-1\n\
         [Custom]\nMultiplay=yes\nUIName=NAME:Custom\nListIndex=5\n\
         File.Flag=CustomFlag.PCX\nMenuText.Status=STT:Custom\n",
    );
    let processed = crate::rules::native_processing::RulesLayerStack::new(ini)
        .process()
        .expect("country catalog rules");
    let rules =
        crate::rules::ruleset::RuleSet::from_processed_rules(&processed).expect("country catalog");
    let expected = vec![
        SkirmishComboItem::Country(SkirmishCountryChoice::Random),
        SkirmishComboItem::Country(SkirmishCountryChoice::Country(
            LaunchCountry::from_country_index(1),
        )),
        SkirmishComboItem::Country(SkirmishCountryChoice::Country(
            LaunchCountry::from_country_index(3),
        )),
        SkirmishComboItem::Country(SkirmishCountryChoice::Country(
            LaunchCountry::from_country_index(0),
        )),
    ];
    assert_eq!(country_choices(&rules), expected);
    let mut shell = SkirmishShellState::default();
    shell.refresh_country_catalog(&rules);
    assert_eq!(
        shell
            .country_catalog
            .flag_for_choice(false, LaunchCountry::from_country_index(3)),
        Some("customflag.pcx")
    );
    assert_eq!(
        shell
            .country_catalog
            .status_key_for_choice(SkirmishCountryChoice::Country(
                LaunchCountry::from_country_index(3)
            )),
        Some("STT:Custom")
    );
    assert_eq!(
        status_help_key_for_hover_with_catalog(
            SkirmishHoverTarget::ComboItem {
                id: SkirmishComboId::Side(0),
                item: SkirmishComboItem::Country(SkirmishCountryChoice::Country(
                    LaunchCountry::from_country_index(3)
                )),
            },
            Some(&shell.country_catalog),
        ),
        Some("STT:Custom")
    );
    assert_eq!(
        status_help_key_for_hover_with_catalog(
            SkirmishHoverTarget::ComboItem {
                id: SkirmishComboId::Side(0),
                item: SkirmishComboItem::Country(SkirmishCountryChoice::Random),
            },
            Some(&shell.country_catalog),
        ),
        Some("STT:PlayerSideRandom")
    );
}

/// VERA's last setup goes back on the page as it was kept, clearing the
/// page's own claims first; a saved choice the page does not offer leaves
/// Random.
#[test]
fn saved_setup_loads_back_through_the_combo_rules() {
    use SkirmishComboId as Id;
    use SkirmishComboItem as Item;
    let maps = [test_map_entry_with_starts("four.map", 4)];
    let country = |index| {
        Item::Country(SkirmishCountryChoice::Country(
            LaunchCountry::from_country_index(index),
        ))
    };
    let page = || {
        let mut shell = controlled_country_shell();
        initialize_rows_for_selected_map(&mut shell, &maps);
        shell
    };
    let mut shell = page();
    for (id, item) in [
        (Id::Side(0), country(6)),
        (Id::Color(0), Item::Color(2)),
        (Id::Start(0), Item::Start(LaunchStartPosition::Position(3))),
        (Id::Team(0), Item::Team(1)),
        (Id::AiType(0), Item::AiType(SkirmishAiRowType::Hard)),
        (Id::Side(1), country(2)),
        (Id::Color(1), Item::Color(5)),
        (Id::Start(1), Item::Start(LaunchStartPosition::Position(0))),
        (Id::Team(1), Item::Team(0)),
        (Id::AiType(1), Item::AiType(SkirmishAiRowType::Normal)),
        (Id::Side(2), country(8)),
        (Id::Team(2), Item::Team(1)),
    ] {
        apply_combo_selection_for_test(&mut shell, id, item);
    }
    shell.game_speed = 2;
    shell.starting_credits = 7500;
    shell.short_game = false;
    shell.crates = false;
    let saved = SkirmishSavedSetup::capture(&shell, &maps);
    assert_eq!(saved.computers.len(), 3, "a four-start map shows three");

    // The page to load on gives the player's saved colour and start to a
    // third computer row.
    let mut loaded = page();
    for (id, item) in [
        (Id::AiType(2), Item::AiType(SkirmishAiRowType::Easy)),
        (Id::Color(3), Item::Color(2)),
        (Id::Start(3), Item::Start(LaunchStartPosition::Position(3))),
    ] {
        apply_combo_selection_for_test(&mut loaded, id, item);
    }
    loaded.game_speed = 5;
    saved.apply(&mut loaded, &maps);
    assert_eq!(SkirmishSavedSetup::capture(&loaded, &maps), saved);

    // Row 2's list lacks the colour row 1 took and any start past the map's
    // four.
    let mut clash = saved.clone();
    clash.computers[1].seat.color = Some(5);
    clash.computers[1].seat.start = LaunchStartPosition::Position(4);
    clash.apply(&mut loaded, &maps);
    let shown = SkirmishSavedSetup::capture(&loaded, &maps);
    assert_eq!(shown.computers[0].seat.color, Some(5));
    assert_eq!(shown.computers[1].seat.color, None);
    assert_eq!(shown.computers[1].seat.start, LaunchStartPosition::Auto);
}

#[test]
fn harness_seat_is_unique_even_offscreen_and_a_smaller_map_releases_it() {
    use SkirmishComboId::AiType;
    let maps = [
        test_map_entry_with_starts("large.mmx", 30),
        test_map_entry_with_starts("small.mmx", 2),
    ];
    let mut shell = controlled_country_shell();
    shell.harness_options = None;
    initialize_rows_for_selected_map(&mut shell, &maps);
    let model = SkirmishComboItem::AiType(SkirmishAiRowType::Harness(2));
    assert!(!combo_items(&shell, &maps, AiType(0)).contains(&model));
    apply_combo_selection_for_test(&mut shell, AiType(0), model);
    assert!(shell.harness_seats().is_empty());

    shell.harness_options = Some(Default::default());
    assert!(combo_items(&shell, &maps, AiType(28)).contains(&model));
    apply_combo_selection_for_test(&mut shell, AiType(28), model);
    assert!(!player_row_visible(&shell, &maps, 29));
    assert_eq!(shell.harness_seats(), [(29, 2)]);
    assert!(!combo_items(&shell, &maps, AiType(0)).contains(&model));
    apply_combo_selection_for_test(&mut shell, AiType(0), model);
    assert_eq!(shell.harness_seats(), [(29, 2)]);
    assert!(accept_selected_map(&mut shell, &maps, 1));
    assert!(shell.harness_seats().is_empty());
    assert!(combo_items(&shell, &maps, AiType(0)).contains(&model));
}

#[test]
fn harness_switch_keeps_the_chosen_seat_through_launch_packing() {
    use SkirmishComboId as Id;
    use SkirmishComboItem as Item;
    let maps = [test_map_entry_with_starts("battle.mmx", 4)];
    let mut shell = controlled_country_shell();
    shell.harness_options = Some(Default::default());
    initialize_rows_for_selected_map(&mut shell, &maps);
    let start = LaunchStartPosition::Position(2);
    for (id, item) in [
        (Id::AiType(2), Item::AiType(SkirmishAiRowType::Hard)),
        (
            Id::Side(3),
            Item::Country(SkirmishCountryChoice::Country(LaunchCountry::Russia)),
        ),
        (Id::Color(3), Item::Color(5)),
        (Id::Start(3), Item::Start(start)),
        (Id::Team(3), Item::Team(1)),
        (Id::AiType(2), Item::AiType(SkirmishAiRowType::Harness(1))),
    ] {
        apply_combo_selection_for_test(&mut shell, id, item);
    }
    apply_seat_action(
        &mut shell,
        &maps,
        crate::ui::team_tools::SeatAction::RemoveAi,
        || unreachable!(),
    );
    let session = launch_session(&shell, &maps, &stock_skirmish_modes(), false).unwrap();
    assert_eq!(session.opponents.len(), 1);
    let seat = &session.opponents[0];
    assert_eq!(shell.harness_seats(), [(3, 1)]);
    assert_eq!(seat.raw_slot_index, 3);
    assert_eq!(seat.country, LaunchCountry::Russia);
    assert_eq!(seat.color_index, 5);
    assert!(!seat.country_random && !seat.color_random);
    assert_eq!(seat.start_position, start);
    assert_eq!(seat.team, crate::skirmish_launch::LaunchTeam::Team(1));
    let easy = Item::AiType(SkirmishAiRowType::Easy);
    apply_combo_selection_for_test(&mut shell, Id::AiType(2), easy);
    assert!(shell.harness_seats().is_empty());
    assert_eq!(selected_combo_item(&shell, Id::AiType(2)), Some(easy));
    assert_eq!(shell.opponents[2].team, 1);
}

#[test]
fn harness_models_can_play_in_any_order_but_cannot_share_a_registration() {
    use SkirmishComboId::AiType;
    let maps = [test_map_entry_with_starts("four.mmx", 4)];
    let mut shell = controlled_country_shell();
    shell.harness_options = Some(Default::default());
    initialize_rows_for_selected_map(&mut shell, &maps);
    let model = |n| SkirmishComboItem::AiType(SkirmishAiRowType::Harness(n));
    // A high model number is a registration, independent of the map's capacity.
    let last = SkirmishShellState::HARNESS_MODEL_COUNT;
    for (index, n) in [last, 1, 2].into_iter().enumerate() {
        assert!(combo_items(&shell, &maps, AiType(index)).contains(&model(n)));
        apply_combo_selection(&mut shell, AiType(index), model(n));
    }
    for n in [0, 1, 2, last + 1] {
        assert!(!combo_items(&shell, &maps, AiType(0)).contains(&model(n)));
        apply_combo_selection(&mut shell, AiType(0), model(n));
    }
    assert_eq!(shell.harness_seats(), [(1, last), (2, 1), (3, 2)]);
    let session = launch_session(&shell, &maps, &stock_skirmish_modes(), false).unwrap();
    assert_eq!(session.opponents.len(), 3);
    shell.opponents[0].row_type = SkirmishAiRowType::Harness(2);
    assert!(launch_session(&shell, &maps, &stock_skirmish_modes(), false).is_err());
}

#[test]
fn harness_alias_cancel_does_not_send_the_alias_as_chat() {
    use crate::ui::skirmish_shell::{layout, page};
    let mut shell = controlled_country_shell();
    shell.harness_options = Some(Default::default());
    let maps = [test_map_entry_with_starts("four.mmx", 4)];
    initialize_rows_for_selected_map(&mut shell, &maps);
    let mut controller = crate::ui::shell::controller::DialogController::default();
    let layout = layout::compute_layout(800, 600);
    page::sync_page(&mut controller, &shell, &layout, &maps, &Default::default()).unwrap();
    shell.chat.draft = "先守桥".into();
    shell.chat.next_alias();
    assert!(shell.chat.draft.is_empty());
    shell.chat.draft = "前锋".into();
    controller.focus_control(page::DIALOG, Some(page::CHAT_EDIT));
    assert!(page::cancel_chat_on_escape(&mut controller, &mut shell));
    assert!(!page::cancel_chat_on_escape(&mut controller, &mut shell));
    assert!(!shell.chat.editing_alias());
    assert_eq!(shell.chat.draft, "先守桥");
    assert!(shell.chat.pending.is_empty());

    shell.chat.next_alias();
    shell.chat.draft = "先锋".into();
    controller.focus_control(page::DIALOG, Some(page::CHAT_EDIT));
    for _ in 0..2 {
        assert!(page::key(
            &mut controller,
            &mut shell,
            Some(vera20k_gui::InputEvent::Key(vera20k_gui::Key::Enter)),
            |_| 0,
        ));
    }
    assert_eq!(
        shell.chat.pending,
        [(Some(1), "先锋".into()), (None, "先守桥".into())]
    );
}

#[test]
fn harness_chat_tile_only_opens_on_local_lobby_pages() {
    use crate::ui::skirmish_shell::{layout, page};
    let mut shell = controlled_country_shell();
    let maps = [test_map_entry_with_starts("four.mmx", 4)];
    initialize_rows_for_selected_map(&mut shell, &maps);
    let compact = layout::compute_layout(640, 480);
    shell.harness_options = None;
    assert!(!compact.needs_lobby_scale(&shell));
    shell.harness_options = Some(Default::default());
    assert!(compact.needs_lobby_scale(&shell));
    for layout in [
        crate::ui::shell::geom::fit_window(640, 480, layout::compute_layout),
        layout::compute_layout(800, 600),
        layout::compute_wide_layout(1920, 1080).unwrap(),
    ] {
        assert!(!layout.needs_lobby_scale(&shell));
        let tile = layout.static_rect(layout::HARNESS_CHAT);
        assert!(tile.w > 0 && tile.y + tile.h <= layout.static_rect(0x5C0).y);
        let mut controller = crate::ui::shell::controller::DialogController::default();
        for enabled in [false, true] {
            shell.harness_options = enabled.then(Default::default);
            let action = [page::Pointer::Move, page::Pointer::Down, page::Pointer::Up]
                .into_iter()
                .find_map(|at| {
                    page::pointer(
                        &mut controller,
                        &mut shell,
                        &layout,
                        &maps,
                        &page::SkirmishLabels::default(),
                        at,
                        tile.x + tile.w / 2,
                        tile.y + tile.h / 2,
                    )
                    .1
                });
            assert_eq!(action, enabled.then_some(SkirmishShellAction::HarnessChat));
        }
    }
}

#[test]
fn harness_name_prefers_alias_and_forgets_stale_listeners() {
    let root = std::env::temp_dir().join(format!("vera20k-model-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let slot = root.join("slots/2");
    std::fs::create_dir_all(&slot).unwrap();
    let read = || SkirmishShellState::read_registration(&root, 2);
    let invitation = slot.join("waiting.json");
    std::fs::write(&invitation, "{}").unwrap();
    std::fs::write(slot.join("name.txt"), "Agent").unwrap();
    assert_eq!(read(), (Some("Agent".into()), true));
    std::fs::write(slot.join("alias.txt"), "蓝鹰").unwrap();
    std::fs::File::options()
        .write(true)
        .open(invitation)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH)
        .unwrap();
    assert_eq!(read(), (Some("蓝鹰".into()), false));
    for bad in ["A\nB", "123456789012345🦅"] {
        std::fs::write(slot.join("alias.txt"), bad).unwrap();
        assert_eq!(read(), (None, false));
    }
    std::fs::remove_dir_all(root).unwrap();
}

/// Keeping a setup and putting it back reach every computer row the map
/// seats, not only the rows VERA's scrollbar shows.
#[test]
fn saved_setup_keeps_computer_rows_scrolled_out_of_view() {
    let maps = [test_map_entry_with_starts("thirty.mmx", 30)];
    let page = || {
        let mut shell = controlled_country_shell();
        initialize_rows_for_selected_map(&mut shell, &maps);
        shell
    };
    // Player thirty takes the last start while the page shows rows 1-7.
    let mut shell = page();
    apply_combo_selection_for_test(
        &mut shell,
        SkirmishComboId::AiType(28),
        SkirmishComboItem::AiType(SkirmishAiRowType::Hard),
    );
    apply_combo_selection_for_test(
        &mut shell,
        SkirmishComboId::Start(29),
        SkirmishComboItem::Start(LaunchStartPosition::Position(29)),
    );
    assert!(!player_row_visible(&shell, &maps, 29));
    let saved = SkirmishSavedSetup::capture(&shell, &maps);
    assert_eq!(saved.computers.len(), 29);

    let mut loaded = page();
    saved.apply(&mut loaded, &maps);
    assert_eq!(loaded.opponents[28].row_type, SkirmishAiRowType::Hard);
    assert_eq!(SkirmishSavedSetup::capture(&loaded, &maps), saved);
}

/// RA2 Mode's lobby seats its computers on no team (game.exe's lobby has no
/// Team lists, VERA's adds them), where Yuri's Revenge's Battle puts them on
/// Team D (`0x005D5DD0`).
#[test]
fn ra2_mode_computers_start_on_no_team() {
    let modes = stock_skirmish_modes();
    for (ra2, team) in [(false, 3), (true, -2)] {
        crate::util::ra2_launch::set_override(ra2);
        let mut state = SkirmishShellState::default();
        let fresh = state.opponents.iter().all(|opponent| opponent.team == team);
        repair_teams_for_selected_mode(&mut state, &modes);
        crate::util::ra2_launch::clear_override();
        assert!(state.selected_mode_allies_allowed);
        assert!(fresh, "fresh rows, RA2 Mode {ra2}");
        assert!(
            state.opponents.iter().all(|opponent| opponent.team == team),
            "RA2 Mode {ra2}"
        );
    }
}

/// VERA's Observer, the last item of the player's own Side list: the player
/// watches, so a two-start map seats two computers, which leave the team the
/// mode gives them against the player. Start asks for two computer players
/// or more, not all on one team, whatever `SoloSkirmish` admits, and packs
/// the player as an observer with no start; playing again closes the
/// computer row the map has no start for.
#[test]
fn observer_watches_two_computers_on_a_two_start_map() {
    use crate::skirmish_launch::{LaunchTeam, LaunchValidationError};
    use SkirmishComboId as Id;
    use SkirmishComboItem as Item;
    let maps = [test_map_entry_with_starts("duel.map", 2)];
    let modes = stock_skirmish_modes();
    let mut shell = controlled_country_shell();
    repair_teams_for_selected_mode(&mut shell, &modes);
    initialize_rows_for_selected_map(&mut shell, &maps);
    let observer = Item::Country(SkirmishCountryChoice::Observer);
    assert!(combo_items(&shell, &maps, Id::Side(0)).contains(&observer));
    assert!(!combo_items(&shell, &maps, Id::Side(1)).contains(&observer));
    assert_eq!(selected_player_rows(&shell, &maps), 2);
    assert_eq!(
        shell.opponents[0].team, 3,
        "Battle's computers start on Team D"
    );

    apply_combo_selection_for_test(&mut shell, Id::Side(0), observer);
    assert_eq!(selected_combo_item(&shell, Id::Side(0)), Some(observer));
    assert_eq!(selected_player_rows(&shell, &maps), 3);
    assert!(player_row_visible(&shell, &maps, 2));
    assert!(!combo_open(&shell, Id::Color(0)));
    assert!(!combo_open(&shell, Id::Start(0)));
    assert!(!combo_open(&shell, Id::Team(0)));
    assert_eq!(shell.opponents[0].team, -2);
    assert!(matches!(
        launch_session(&shell, &maps, &modes, true),
        Err(LaunchValidationError::NoEnabledOpponent)
    ));

    apply_combo_selection_for_test(
        &mut shell,
        Id::AiType(1),
        Item::AiType(SkirmishAiRowType::Hard),
    );
    assert_eq!(shell.opponents[1].team, -2, "a row added while watching");
    let session = launch_session(&shell, &maps, &modes, false).expect("two computers");
    assert!(session.local_player().is_observer());
    assert_eq!(
        session.local_slot().start_position,
        LaunchStartPosition::Auto
    );
    assert_eq!(session.opponents.len(), 2);

    for row in [1, 2] {
        apply_combo_selection_for_test(&mut shell, Id::Team(row), Item::Team(0));
    }
    assert!(matches!(
        launch_session(&shell, &maps, &modes, true),
        Err(LaunchValidationError::SameExplicitTeam { team: 0 })
    ));
    assert_eq!(session.local_slot().team, LaunchTeam::None);

    // Playing again: the second computer row has no start on this map.
    apply_combo_selection_for_test(
        &mut shell,
        Id::Side(0),
        Item::Country(SkirmishCountryChoice::Random),
    );
    fit_rows_to_selected_map(&mut shell, &maps);
    assert!(!shell.player_observer);
    assert_eq!(selected_player_rows(&shell, &maps), 2);
    assert!(!shell.opponents[1].is_active());
    assert!(combo_open(&shell, Id::Color(0)));
}

/// The last setup keeps that the player watched, the extra computer row the
/// map gave them, and the colour, start and team the player plays with
/// again, though the page shows none of those three while they watch.
#[test]
fn saved_setup_brings_observer_back_with_the_players_own_picks() {
    use SkirmishComboId as Id;
    use SkirmishComboItem as Item;
    let maps = [test_map_entry_with_starts("duel.map", 2)];
    let modes = stock_skirmish_modes();
    let page = || {
        let mut shell = controlled_country_shell();
        repair_teams_for_selected_mode(&mut shell, &modes);
        initialize_rows_for_selected_map(&mut shell, &maps);
        shell
    };
    let observer = Item::Country(SkirmishCountryChoice::Observer);
    let mut shell = page();
    for (id, item) in [
        (Id::Color(0), Item::Color(2)),
        (Id::Side(0), observer),
        (Id::AiType(1), Item::AiType(SkirmishAiRowType::Hard)),
    ] {
        apply_combo_selection_for_test(&mut shell, id, item);
    }
    let saved = SkirmishSavedSetup::capture(&shell, &maps);
    assert_eq!(saved.player.country, SkirmishCountryChoice::Observer);
    assert_eq!(saved.player.color, Some(2));
    assert_eq!(saved.computers.len(), 2);

    let mut loaded = page();
    saved.apply(&mut loaded, &maps);
    assert!(loaded.player_observer);
    assert!(loaded.opponents[1].is_active());
    assert_eq!(SkirmishSavedSetup::capture(&loaded, &maps), saved);
    // Loading it again over the watching page changes nothing.
    saved.apply(&mut loaded, &maps);
    assert_eq!(SkirmishSavedSetup::capture(&loaded, &maps), saved);

    apply_combo_selection_for_test(
        &mut loaded,
        Id::Side(0),
        Item::Country(SkirmishCountryChoice::Random),
    );
    assert_eq!(
        selected_combo_item(&loaded, Id::Color(0)),
        Some(Item::Color(2))
    );
}
