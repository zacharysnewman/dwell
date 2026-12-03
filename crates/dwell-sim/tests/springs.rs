//! The springs' panel (owner, 2026-12-03: "When within 10m of a water source block can you render
//! an interactable overlay (up/down arrows, with a number representing water output) that allows
//! you to adjust water output"; creative only, springs and sinks, doubling and halving, for the
//! session): the server's half, the list and the adjust.

mod common;
use common::*;
use dwell_protocol::*;
use dwell_sim::server::ServerConfig;

fn aqueduct(mode: &str) -> (Fixture, u16) {
    let mut f = Fixture::new(ServerConfig {
        mode: mode.into(),
        ..flat()
    });
    let w = f.join(1, &Client::new(1));
    f.send(
        1,
        Message::Capabilities(dwell_protocol::capabilities::Capabilities::this_client()),
    );
    f.server.step();
    f.take_all();
    let path = format!(
        "{}/../../shared/theater/scenes/dam_playground_aqueduct.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let scene = dwell_sim::scene::Scene::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    f.server.build_scene(&scene);
    f.server.step();
    (f, w.player_id)
}

fn springs_sent(f: &mut Fixture) -> Option<Vec<SpringEntry>> {
    f.take_all()
        .remove(&1)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|m| match m {
            Message::Springs(l) => Some(l),
            _ => None,
        })
        .next_back()
}

// face-a-only: the aqueduct scene is on face A.
#[test]
fn a_creative_player_by_a_spring_doubles_it_and_everyone_hears() {
    let (mut f, player) = aqueduct("creative");
    let list = springs_sent(&mut f).expect("the list, once the scene is built");
    assert_eq!(
        list.len(),
        3,
        "the aqueduct's spring and two sinks: {list:?}"
    );
    let spring = list.iter().position(|s| !s.sink).expect("a spring");
    assert_eq!(list[spring].rate, 10.0);
    assert!(
        list.iter().filter(|s| s.sink).all(|s| s.rate.is_nan()),
        "sinks drain everything"
    );
    // far from it: refused
    f.send(1, Message::SpringAdjust(spring as u16, true));
    f.server.step();
    assert!(springs_sent(&mut f).is_none(), "out of reach: unchanged");
    // beside it: doubled, the new list sent
    let at = list[spring].at;
    f.move_to(player, at[0] + 3.0, at[1], at[2]);
    f.send(1, Message::SpringAdjust(spring as u16, true));
    f.server.step();
    let after = springs_sent(&mut f).expect("the new list");
    assert_eq!(after[spring].rate, 20.0, "doubled");
    f.send(1, Message::SpringAdjust(spring as u16, false));
    f.send(1, Message::SpringAdjust(spring as u16, false));
    f.server.step();
    assert_eq!(
        springs_sent(&mut f).expect("halved twice")[spring].rate,
        5.0
    );
}

// face-a-only: as above.
#[test]
fn an_adventure_player_cannot_turn_a_spring() {
    let (mut f, player) = aqueduct("adventure");
    let list = springs_sent(&mut f).expect("the list");
    let spring = list.iter().position(|s| !s.sink).expect("a spring");
    let at = list[spring].at;
    f.move_to(player, at[0] + 3.0, at[1], at[2]);
    f.send(1, Message::SpringAdjust(spring as u16, true));
    f.server.step();
    assert!(
        springs_sent(&mut f).is_none(),
        "the mode has no `springs`: unchanged"
    );
}
