//! Assign native resource samples to sites without changing accumulation order.
use super::{Id, MapSizeLg, RectVolSize, SiteKind, Store, TerrainChunkSize, Vec2, WorldSite};

/// The difference of two squared distances is affine along a row. If one
/// site wins both endpoints, it also wins every point between them. Equal
/// distances always prefer the first site in the original store order.
fn fill_row(row: &mut [usize], x: usize, nearest: &impl Fn(usize) -> usize) {
    if row.len() <= 2 {
        return;
    }
    let first = row[0];
    if first == row[row.len() - 1] {
        row.fill(first);
        return;
    }
    let mid = row.len() / 2;
    row[mid] = nearest(x + mid);
    fill_row(&mut row[..=mid], x, nearest);
    fill_row(&mut row[mid..], x + mid, nearest);
}

pub(super) struct ResourceSites(Vec<(Id<WorldSite>, Vec2<i64>)>);

impl ResourceSites {
    pub(super) fn new(sites: &Store<WorldSite>) -> Self {
        // Non-economic sites still win their own territory. Only Myrmidon
        // sites were excluded from the original distance comparison.
        Self(
            sites
                .iter()
                .filter(|(_, s)| !matches!(s.kind, Some(SiteKind::Myrmidon)))
                .map(|(id, s)| (id, s.origin.map(i64::from)))
                .collect(),
        )
    }

    pub(super) fn visit(
        &self,
        size: MapSizeLg,
        mut visit: impl FnMut(Id<WorldSite>, Vec2<i32>, i64),
    ) {
        if self.0.is_empty() {
            return;
        }
        let dims = size.chunks();
        let step = TerrainChunkSize::RECT_SIZE.map(i64::from);
        let last = usize::from(dims.x) - 1;
        let mut row = vec![0; last + 1];
        for y in 0..i32::from(dims.y) {
            let position = |x: usize| Vec2::new(x as i64, i64::from(y)) * step;
            let nearest = |x| {
                let p = position(x);
                (0..self.0.len())
                    .min_by_key(|&i| self.0[i].1.distance_squared(p))
                    .unwrap()
            };
            row[0] = nearest(0);
            row[last] = nearest(last);
            fill_row(&mut row, 0, &nearest);
            for (x, &winner) in row.iter().enumerate() {
                let (id, origin) = self.0[winner];
                visit(
                    id,
                    Vec2::new(x as i32, y),
                    origin.distance_squared(position(x)),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        World, WorldProfile,
        sim::{DEFAULT_WORLD_MAP, DEFAULT_WORLD_SEED, FileOpts, WorldOpts},
    };
    use common::terrain::uniform_idx_as_vec2;

    #[test]
    fn narrow_rows_and_ties_retain_the_first_site() {
        let sites = ResourceSites(vec![
            (Id::new(3), Vec2::new(32, 0)),
            (Id::new(1), Vec2::new(96, 0)),
            (Id::new(2), Vec2::new(32, 0)),
        ]);
        for width in 0..=6 {
            let size = MapSizeLg::new(Vec2::new(width, 2)).unwrap();
            let mut seen = 0;
            sites.visit(size, |id, chunk, dist| {
                assert_eq!(chunk, uniform_idx_as_vec2(size, seen));
                let p = chunk.map(i64::from) * TerrainChunkSize::RECT_SIZE.map(i64::from);
                let (expected, origin) = sites
                    .0
                    .iter()
                    .min_by_key(|(_, site)| site.distance_squared(p))
                    .unwrap();
                assert_eq!((id, dist), (*expected, origin.distance_squared(p)));
                seen += 1;
            });
            assert_eq!(seen, size.chunks_len());
            ResourceSites(vec![]).visit(size, |_, _, _| panic!("no recipient"));
        }
    }

    #[test]
    fn every_native_chunk_matches_the_original_resource_scan() {
        let pool = rayon::ThreadPoolBuilder::new().build().unwrap();
        let (world, index) = World::generate_with_profile(
            WorldProfile::Orun,
            DEFAULT_WORLD_SEED,
            WorldOpts {
                seed_elements: true,
                world_file: FileOpts::LoadAsset(DEFAULT_WORLD_MAP.into()),
                calendar: None,
            },
            &pool,
            &|_| {},
        );
        let size = world.sim().map_size_lg();
        let mut seen = 0;
        ResourceSites::new(&index.sites).visit(size, |id, chunk, distance| {
            let chpos = uniform_idx_as_vec2(size, seen);
            let wpos = chpos.map(i64::from) * TerrainChunkSize::RECT_SIZE.map(i64::from);
            let (winner, site) = index
                .sites
                .iter()
                .filter(|(_, site)| !matches!(site.kind, Some(SiteKind::Myrmidon)))
                .min_by_key(|(_, site)| site.origin.map(i64::from).distance_squared(wpos))
                .unwrap();
            let expected = site.origin.map(i64::from).distance_squared(wpos);
            assert_eq!((id, chunk, distance), (winner, chpos, expected));
            seen += 1;
        });
        assert_eq!(seen, size.chunks_len());
        println!("Compared {seen} resource assignments in native chunk order");
    }
}
