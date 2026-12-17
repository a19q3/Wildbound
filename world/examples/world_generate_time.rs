use std::time::Instant;
use wildbound_world::{
    World,
    sim::{DEFAULT_WORLD_MAP, DEFAULT_WORLD_SEED, FileOpts, WorldOpts},
};

fn main() {
    let threadpool = rayon::ThreadPoolBuilder::new().build().unwrap();

    let start = Instant::now();
    let (world, index) = World::generate(
        DEFAULT_WORLD_SEED,
        WorldOpts {
            seed_elements: true,
            // Load default map from assets.
            world_file: FileOpts::LoadAsset(DEFAULT_WORLD_MAP.into()),
            calendar: None,
        },
        &threadpool,
        &|_| {},
    );
    assert_eq!(world.profile(), wildbound_world::WorldProfile::Native);
    assert!(
        index.time > 0.0,
        "reference world skipped its economic history"
    );
    assert!(index.sites.values().any(|site| site.economy.is_some()));
    core::hint::black_box((world, index));
    println!("{} ms", start.elapsed().as_nanos() / 1_000_000);
}
