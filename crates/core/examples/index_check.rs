//! Downloads the whole directory, builds the index and reports what's in it.
//!
//! `cargo run --release -p radio-core --example index_check [-- saved.json]`
//! With a path, it also saves the stations there and times loading them back.

use std::time::Instant;

use radio_core::api;
use radio_core::genres::Genres;
use radio_core::index::{GenreRef, Index, Streams, load_saved};

fn main() -> anyhow::Result<()> {
    let started = Instant::now();
    let stations = api::download_all(|count| eprintln!("  {count} stations…"))?;
    println!("downloaded {} stations in {:.1?}", stations.len(), started.elapsed());

    let started = Instant::now();
    let index = Index::build(stations, Genres::builtin(), 0);
    println!(
        "built the index in {:.1?}: {} stations, {} countries, {} tags",
        started.elapsed(),
        index.len(),
        index.countries(Streams::All).len(),
        index.tags(Streams::All).len()
    );

    let (all, best) = (index.count(Streams::All), index.count(Streams::Best));
    println!("one stream per station: {best} entries ({} extra streams of the same stations)", all - best);
    let tagged = index.stations().iter().filter(|s| !index.genres().of(s).is_empty()).count();
    println!("{tagged} stations ({:.0}%) are in at least one genre", 100.0 * tagged as f64 / index.len() as f64);
    let with_geo = index.stations().iter().filter(|s| s.geo_lat.is_some()).count();
    println!("{with_geo} stations ({:.0}%) have coordinates", 100.0 * with_geo as f64 / index.len() as f64);
    println!("\ngenres:");
    for (id, count) in index.genre_counts(None, Streams::All) {
        println!("  {:<24} {count:>6}", index.genre_name(&GenreRef::Genre(id)));
    }
    let started = Instant::now();
    let results = index.search("radio paradise", 5, Streams::All);
    println!("\nsearch “radio paradise” in {:.1?}:", started.elapsed());
    for station in results {
        println!("  {}", station.display_name());
    }

    if let Some(path) = std::env::args().nth(1) {
        let path = std::path::Path::new(&path);
        index.save(path)?;
        let size = std::fs::metadata(path)?.len();
        let started = Instant::now();
        let (stations, _) = load_saved(path)?;
        let loaded = started.elapsed();
        let started = Instant::now();
        let index = Index::build(stations, Genres::builtin(), 0);
        println!(
            "\nsaved {:.1} MB; loading takes {loaded:.1?}, rebuilding {:.1?} ({} stations)",
            size as f64 / 1e6,
            started.elapsed(),
            index.len()
        );
    }
    Ok(())
}
