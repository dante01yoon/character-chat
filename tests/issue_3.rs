mod common;
use common::*;
use std::sync::Mutex;
use storyajar::{model::{Call, Role}, schema::{Judgement, Setup, World}, story::{replay, stage}};

#[tokio::test]
async fn calling_a_later_character_introduces_them_even_without_a_place() {
    let world = World::parse(include_str!("../worlds/paper-director/world.json")).unwrap();
    let walter = world.character("walter").unwrap();
    assert_eq!(walter.act.as_deref(), Some(world.acts[1].id.as_str()));

    for scene in [Some("A quiet cafe.".into()), None] {
        let setup = Setup { with: Some(xs(&["walter"])), scene, ..Default::default() };
        let game = on(stage(&world, &setup).unwrap(), vec![]);
        let start = replay(&game);
        assert_eq!(start.present, ["walter"]);

        let judgement = Judgement {
            place: start.place, present: start.present, hearers: xs(&["walter"]),
            ..Default::default()
        };
        let described = Mutex::new((false, false));
        let model = Ask(|call: &Call| {
            let knows_walter = call.system.contains(&walter.role) || call.prompt.contains(&walter.role);
            match call.role {
                Role::Judge => {
                    described.lock().unwrap().0 |= knows_walter;
                    Ok(serde_json::to_string(&judgement).unwrap())
                }
                Role::Act => {
                    described.lock().unwrap().1 |= knows_walter;
                    Ok("Walter smiles.".into())
                }
                _ => Ok("{}".into()),
            }
        });
        say(&game, "Hello, Walter!", &model).await;
        assert_eq!(described.into_inner().unwrap(), (true, true),
            "Walter should be described to (judge, narrator) with scene {:?}", setup.scene);
    }
}
