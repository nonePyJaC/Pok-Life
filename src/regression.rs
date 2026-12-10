use crate::{
    content::Content,
    game::{Activity, Care, World, SAVE_VERSION},
    session::Session,
    sprite::{AnimationSet, Pose},
    storage::Store,
};
use std::{
    fs, io,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

const START: i64 = 1_800_000_000;

pub(crate) struct Temp(pub PathBuf);
impl Temp {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "pokelife-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("{e}"),
            }
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn family() -> (Content, World, u64) {
    let content = Content::default();
    let mut world = World::new(START);
    let id = world.adopt("露露", "sprout", &content).unwrap();
    (content, world, id)
}

#[test]
fn feeding_commits_once_and_rejection_keeps_inventory() {
    let (content, mut world, pet) = family();
    assert!(world.adopt("", "sprout", &content).is_err());
    world.arrival(pet, Care::FeedBerry, &content).unwrap();
    assert_eq!(world.quantity("berry"), 3, "placing food is cancellable");
    world.care(pet, Care::FeedBerry, &content).unwrap();
    assert!(world.care(pet, Care::FeedBerry, &content).is_err());
    assert_eq!(world.quantity("berry"), 2);
    assert!(world.pet(pet).unwrap().stats.satiety > 90.0);
}

#[test]
fn sleep_clearing_and_house_actions_share_life_rules() {
    let (content, mut world, pet) = family();
    world.pets[0].stats.energy = 25.0;
    world.pets[0].stats.bowel = 75.0;
    world.advance(START + 4, &content, false, false, 30, None);
    assert_eq!(world.pets[0].activity, Activity::Sleep);
    let waste = world.mess[0];
    assert!(world.clear_mess(waste) && !world.clear_mess(waste));
    assert_eq!(world.environmental_cleanliness, 100);
    assert_eq!(world.pets[0].activity.pose(), Pose::Sleep);
    assert_eq!(Activity::Sleep.label(), "睡觉");
    assert!(world.care(pet, Care::Bath, &content).is_err());
    world.advance(START + 70 * 60, &content, false, true, 30, None);
    assert_eq!(world.pets[0].activity, Activity::Wake);
    world.pets[0].stats.satiety = 40.0;
    world.care(pet, Care::FeedKibble, &content).unwrap();
    world.care(pet, Care::Toy, &content).unwrap();
    world.care(pet, Care::Sleep, &content).unwrap();
    assert_eq!(world.pets[0].activity, Activity::Sleep);
}

#[test]
fn long_absence_caps_needs_and_cannot_run_twice_or_roll_back() {
    let (content, world, _) = family();
    let mut long = world.clone();
    let mut limited = world.clone();
    let mut stepped = world.clone();
    long.advance(START + 30 * 86400, &content, false, true, 30, None);
    limited.advance(START + 8 * 3600, &content, false, true, 30, None);
    assert_eq!(long.pets[0].stats.satiety, limited.pets[0].stats.satiety);
    let before = long.pets[0].stats.satiety;
    assert!(!long.advance(long.cursor, &content, false, true, 30, None));
    assert!(!long.advance(START, &content, false, true, 30, None));
    assert_eq!(long.pets[0].stats.satiety, before);
    for hour in 1..=8 {
        stepped.advance(START + 3600 * hour, &content, false, true, 30, Some(1));
    }
    assert!((limited.pets[0].stats.satiety - stepped.pets[0].stats.satiety).abs() < 0.001);
}

#[test]
fn staging_and_saved_travel_settle_once_across_restarts() {
    let (_content, world, pet) = family();
    let temp = Temp::new();
    let store = Store::open(&temp.0).unwrap();
    store.save(&world).unwrap();
    let mut session = Session::open(store).unwrap();
    assert!(session.notice.is_empty());
    session.setting(|s| s.weather = true).unwrap();
    session.change(World::toggle_pack).unwrap();
    assert_eq!(session.world.quantity("berry"), 2);
    session.change(World::toggle_pack).unwrap();
    assert_eq!(session.world.quantity("berry"), 3);
    session.change(World::toggle_pack).unwrap();
    for now in START + 1..START + 90 {
        session.advance(now, false, 30, None).unwrap();
        if session.world.trip.is_some() {
            break;
        }
    }
    let due = session.world.trip.as_ref().unwrap().returns;
    assert!(session.world.away(pet));
    assert_eq!(session.world.quantity("berry"), 2);
    assert!(session.world.packed.is_none());
    drop(session);
    let mut replay = Session::open(Store::open(&temp.0).unwrap()).unwrap();
    assert!(replay.world.away(pet));
    replay.advance(due - 4, true, 30, None).unwrap();
    assert!(replay.world.trip.as_ref().unwrap().observed);
    replay.advance(due + 3000, true, 30, None).unwrap();
    drop(replay);
    let mut again = Session::open(Store::open(&temp.0).unwrap()).unwrap();
    again.advance(due + 3000, true, 30, None).unwrap();
    assert!(!again.world.away(pet));
    assert_eq!(again.world.quantity("berry"), 3);
    assert_eq!(
        again.world.quantity("pebble") + again.world.quantity("seed"),
        1
    );
    assert_eq!(
        again
            .world
            .diary
            .iter()
            .filter(|e| e.postcard.is_some())
            .count(),
        1
    );
}

#[test]
fn two_pets_evolve_and_return_without_losing_identity() {
    let (content, mut world, a) = family();
    let b = world.adopt("小芽", "sprout", &content).unwrap();
    assert_ne!(a, b);
    assert_eq!(world.quantity("berry"), 3);
    world.pets[0].bond = 12;
    world.pets[0].experience = 23;
    world.care(a, Care::Pet, &content).unwrap();
    assert_eq!(world.pet(a).unwrap().species, "bloom");
    assert_eq!(world.pet(a).unwrap().name, "露露");
    let first_seen = world.dex["bloom"].first_seen;
    let mut trips = 0;
    for window in 0..4 {
        world.toggle_pack(&content).unwrap();
        let start = world.cursor;
        for now in start + 1..start + 350 {
            world.advance(now, &content, false, false, 30, None);
            if world.trip.is_some() {
                break;
            }
        }
        let trip = world.trip.clone().unwrap();
        world.advance(trip.returns, &content, false, true, 30, None);
        if trip.party.len() == 2 {
            assert_eq!(
                world
                    .diary
                    .iter()
                    .filter(|e| e.at == trip.returns && e.postcard.is_some())
                    .count(),
                2
            );
            assert!(world.relationships[&format!("{a}:{b}")] >= 4);
            trips += 1;
            break;
        }
        for pet in &mut world.pets {
            pet.stats.energy = 100.0;
        }
        world.cursor += 1801;
        assert!(window < 3, "fixed seeds should produce a shared trip");
    }
    assert_eq!(trips, 1);
    assert_eq!(world.dex["bloom"].first_seen, first_seen);
    assert_eq!(world.diary.iter().filter(|e| e.kind == "evolve").count(), 1);
}

#[test]
fn saves_recover_valid_backup_and_keep_bad_or_future_files() {
    let (content, mut world, _) = family();
    let temp = Temp::new();
    let store = Store::open(&temp.0).unwrap();
    assert!(matches!(Store::open(&temp.0), Err(e) if e.kind() == io::ErrorKind::WouldBlock));
    store.save(&world).unwrap();
    world.adopt("小芽", "sprout", &content).unwrap();
    store.save(&world).unwrap();
    let main = temp.0.join("save.json");
    fs::write(&main, b"{").unwrap();
    let (restored, from_backup) = store.load().unwrap();
    assert!(from_backup);
    assert_eq!(restored.pets.len(), 1);
    let future = br#"{"schema_version":999}"#;
    fs::write(&main, future).unwrap();
    assert!(matches!(store.load(), Err(e) if e.kind() == io::ErrorKind::Unsupported));
    assert!(store.save(&world).is_err());
    assert_eq!(fs::read(&main).unwrap(), future);
    let backup = temp.0.join("save.backup.json");
    fs::write(&main, b"{").unwrap();
    fs::write(&backup, b"[bad]").unwrap();
    assert!(store.load().is_err());
    assert_eq!(fs::read(&main).unwrap(), b"{");
    assert_eq!(fs::read(&backup).unwrap(), b"[bad]");
}

#[test]
fn legacy_snapshot_exports_and_imports_without_overwriting_an_existing_backup() {
    let (_, world, pet) = family();
    let temp = Temp::new();
    let old = temp.0.join("old.json");
    let mut encoded = serde_json::to_value(&world).unwrap();
    encoded["schema_version"] = serde_json::json!(1);
    encoded.as_object_mut().unwrap().remove("relationships");
    encoded.as_object_mut().unwrap().remove("display_case");
    fs::write(&old, serde_json::to_vec(&encoded).unwrap()).unwrap();
    let store = Store::open(&temp.0.join("target")).unwrap();
    let restored = store.restore(&old).unwrap();
    assert_eq!(restored.schema_version, SAVE_VERSION);
    assert_eq!(restored.pet(pet).unwrap().name, "露露");
    let export = temp.0.join("export.json");
    store.export(&export, &restored).unwrap();
    assert!(store.export(&export, &restored).is_err());
    assert_eq!(
        store.restore(&export).unwrap().diary[0].text,
        world.diary[0].text
    );
}

#[test]
fn invalid_mod_leaves_base_assets_and_optional_actions_fall_back() {
    let temp = Temp::new();
    fs::write(temp.0.join("bad.json"), br#"{"version":9,"species":{}}"#).unwrap();
    let dir = temp.0.join("test_sprites");
    fs::create_dir(&dir).unwrap();
    let mut clip = b"PLF2".to_vec();
    for n in [1u32, 1, 1, 1, 210, 0, 1] {
        clip.extend(n.to_le_bytes());
    }
    clip.extend([55, 70, 86, 255]);
    for action in ["idle", "walk", "sleep", "eat"] {
        fs::write(dir.join(format!("{action}.plf")), &clip).unwrap();
    }
    fs::write(temp.0.join("good.json"), br#"{"version":1,"species":{"little":{"name":"Little","sprite":"test_sprites","source":"Local fixture","activity":30,"sociability":50,"appetite":45}}}"#).unwrap();
    let (content, warnings) = Content::with_packs(&temp.0);
    assert!(content.species.contains_key("eevee") && content.species.contains_key("little"));
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("bad.json"));
    let base = AnimationSet::load(&dir).unwrap();
    assert_eq!(base.frame(Pose::Wake, 6, 0).draw(2, false).len(), 16);
    let original = AnimationSet::original(false);
    assert_eq!(
        original.frame(Pose::Idle, 0, 0).draw(4, false).len(),
        11 * 11 * 4 * 16
    );
}
