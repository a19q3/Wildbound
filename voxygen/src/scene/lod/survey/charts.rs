use common::terrain::BiomeKind;
use image::{ImageBuffer, Luma, Rgb, RgbImage};
use std::{fs, path::Path};
use vek::Vec2;
use world::sim::{
    WorldSim,
    ancient::family::{SIDE, Specimen},
};

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t.clamp(0., 1.)) as u8)
}

pub(super) fn export(sample: Specimen, sim: &WorldSim, digest: [u8; 32], dir: &Path) {
    let path = |suffix: &str| dir.join(format!("{}-{suffix}", sample.name()));
    let mut height = ImageBuffer::new(SIDE as u32, SIDE as u32);
    let mut surface = RgbImage::new(SIDE as u32, SIDE as u32);
    let mut streams = surface.clone();
    let mut habitats = surface.clone();
    let mut land = 0;
    let mut river = 0;
    let mut lakes = 0;
    let mut geothermal = 0;
    let mut max = 0f32;
    let mut humidity = 0f32;
    let mut forest = 0f32;
    let mut rows = String::from(concat!(
        "x,y,elevation_m,water_m,downhill_x,downhill_y,",
        "flux,humidity,temperature,trees,biome,heat",
    ));
    rows.push('\n');
    for y in 0..SIDE {
        for x in 0..SIDE {
            let k = Vec2::new(x, y);
            let cell = sim.get(k).unwrap();
            let z = cell.alt - world::CONFIG.sea_level;
            let wet = cell.water_alt - world::CONFIG.sea_level;
            let ocean = cell.river.is_ocean();
            let flow = cell.flux.max(0.).ln_1p();
            let vent = sample.geothermal(k);
            let biome = cell.get_biome();
            let d = cell
                .downhill
                .map(|p| p.map(|v| v.div_euclid(32)))
                .unwrap_or(Vec2::broadcast(-1));
            rows.push_str(&format!(
                "{x},{y},{z},{wet},{},{},{},{},{},{},{biome:?},{vent}\n",
                d.x, d.y, cell.flux, cell.humidity, cell.temp, cell.tree_density
            ));
            let u = x as u32;
            let v = (SIDE - y - 1) as u32;
            // Decimetres relative to sea level, offset binary, north up.
            let code = (z * 10.).round() as i32 + 32768;
            height.put_pixel(u, v, Luma([u16::try_from(code).unwrap()]));
            let depth = mix([15, 39, 61], [49, 105, 128], (z / 29.).exp());
            let h = |i: i32, j: i32| sim.get(k + Vec2::new(i, j)).map_or(cell.alt, |c| c.alt);
            let light = ((h(-1, 0) - h(1, 0) + h(0, 1) - h(0, -1)) / 64.).clamp(-0.7, 0.7);
            let shade = |c: [u8; 3]| Rgb(c.map(|v| (v as f32 * (1. + light * 0.55)) as u8));
            let relief = if z < 85. {
                mix([88, 138, 113], [219, 199, 143], z / 85.)
            } else {
                mix([219, 199, 143], [255, 250, 244], (z - 85.) / 135.)
            };
            surface.put_pixel(u, v, if ocean { Rgb(depth) } else { shade(relief) });
            let channel = if ocean {
                [13, 36, 56]
            } else if cell.river.is_lake() {
                lakes += 1;
                [57, 172, 218]
            } else if cell.river.is_river() {
                river += 1;
                [148, 242, 255]
            } else {
                mix([51, 66, 81], [46, 171, 201], flow / 6.)
            };
            streams.put_pixel(u, v, shade(channel));
            let habitat = match biome {
                BiomeKind::Ocean => depth,
                BiomeKind::Lake => [70, 170, 214],
                BiomeKind::Desert => [233, 185, 114],
                BiomeKind::Savannah => [199, 180, 96],
                BiomeKind::Grassland => [156, 188, 108],
                BiomeKind::Forest => [48, 119, 79],
                BiomeKind::Jungle => [25, 87, 75],
                BiomeKind::Taiga => [69, 116, 119],
                BiomeKind::Snowland => [222, 231, 225],
                BiomeKind::Mountain => [151, 138, 134],
                BiomeKind::Swamp => [92, 119, 73],
                BiomeKind::Void => unreachable!(),
            };
            let mut colour = habitat;
            if !ocean && !cell.river.is_lake() {
                land += 1;
                max = max.max(z);
                forest += cell.tree_density;
                humidity += cell.humidity;
                if vent >= 0.6 {
                    geothermal += 1;
                    colour = [239, 96, 66];
                }
            }
            habitats.put_pixel(u, v, shade(colour));
        }
    }
    height.save(path("height16.png")).unwrap();
    surface.save(path("relief.png")).unwrap();
    streams.save(path("water.png")).unwrap();
    habitats.save(path("ecology.png")).unwrap();
    fs::write(path("cells.csv"), rows).unwrap();
    let sha = digest
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let humidity = humidity / land as f32;
    let forest = forest / land as f32;
    fs::write(
        path("metrics.csv"),
        format!(
            "land,peak,river,lakes,humidity,forest,geothermal,sha256\n{land},{max},{river},\
             {lakes},{humidity},{forest},{geothermal},{sha}\n"
        ),
    )
    .unwrap();
}
