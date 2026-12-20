// Offline test driver. ImageMagick decodes fixtures. Kin decides every join.
use emon::port::{self, bitmap_new, bitmap_set_u8, cells_at, Bitmap, Cells};
use generated::*;
use std::process::Command;
use std::time::Instant;
#[allow(unused_assignments, unused_mut)]
mod generated {
    include!("../../gen/rust/emon/registration.rs");
}

fn bitmap(data: &[u8], width: i32) -> Bitmap {
    assert_eq!(data.len() % width as usize, 0);
    let image = bitmap_new(width, data.len() as i32 / width, 1);
    for (i, &v) in data.iter().enumerate() {
        bitmap_set_u8(&image, i as i32 % width, i as i32 / width, 0, v as i32);
    }
    image
}
fn raster(path: &str) -> (i32, Vec<u8>) {
    let cmd = Command::new("magick")
        .args([
            path, "-depth", "8", "-format", "%w:", "-write", "info:", "gray:-",
        ])
        .output()
        .unwrap();
    assert!(cmd.status.success());
    let end = cmd.stdout.iter().position(|x| *x == b':').unwrap();
    let w = std::str::from_utf8(&cmd.stdout[..end])
        .unwrap()
        .parse()
        .unwrap();
    (w, cmd.stdout[end + 1..].to_vec())
}
fn source(path: &str) -> Bitmap {
    let (w, data) = raster(path);
    bitmap(&data, w)
}
fn preview(src: &Bitmap) -> Bitmap {
    let w = port::bitmap_w(src);
    let h = (port::bitmap_h(src) * 256 + w / 2) / w;
    let dst = bitmap_new(256, h, 1);
    assert_eq!(rg_preview(src, &dst), 1);
    dst
}
fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap();
    if mode == "join" {
        let output = args.next().unwrap();
        join(&args.collect::<Vec<_>>(), &output);
        return;
    }
    let mut times = vec![];
    let mut points = Cells::new();
    let mut result = Cells::new();
    let mut register = |a: &Bitmap, b: &Bitmap| {
        let start = Instant::now();
        let ok = rg_register(a, b, &mut points, &mut result);
        times.push(start.elapsed().as_micros());
        if ok == 1 {
            Some([0, 1, 2, 3].map(|i| cells_at(&result, i)))
        } else {
            None
        }
    };
    if mode == "controls" {
        let mut previous = None;
        let mut counts = [0; 5];
        for path in args {
            let (width, data) = raster(&path);
            let w = width as usize;
            let h = data.len() / w;
            let first = preview(&bitmap(&data[..h * 55 / 100 * w], width));
            let second = preview(&bitmap(&data[h * 41 / 100 * w..], width));
            let abut = preview(&bitmap(&data[h * 55 / 100 * w..], width));
            counts[0] += 1;
            counts[1] += register(&first, &second).is_some() as i32;
            counts[2] += register(&first, &abut).is_some() as i32;
            counts[3] += register(&second, &first).is_some() as i32;
            if let Some(ref prev) = previous {
                counts[4] += register(prev, &second).is_some() as i32;
            }
            previous = Some(first);
        }
        println!("cases, aligned, abutting, reversed, unrelated {counts:?}");
    } else {
        assert_eq!(mode, "triples");
        let files: Vec<_> = args.collect();
        assert_eq!(files.len() % 3, 0);
        for group in files.chunks(3) {
            let images: Vec<_> = group.iter().map(|f| preview(&source(f))).collect();
            let maps: Vec<_> = images
                .windows(2)
                .map(|pair| register(&pair[0], &pair[1]))
                .collect();
            println!(
                "{} {maps:?}",
                std::path::Path::new(&group[0])
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
            );
        }
    }
    times.sort();
    println!(
        "{} pairs, median {} us, p95 {} us",
        times.len(),
        times[times.len() / 2],
        times[times.len() * 95 / 100]
    );
}
fn join(files: &[String], output: &str) {
    use std::io::Write;
    let (mut sizes, mut pairs, mut maps, mut points, mut result, mut depth) = (
        Cells::new(),
        Cells::new(),
        Cells::new(),
        Cells::new(),
        Cells::new(),
        Cells::new(),
    );
    let mut previous = None;
    let mut sources = vec![];
    for path in files {
        let src = source(path);
        let preview = preview(&src);
        if let Some(prev) = previous {
            if rg_register(&prev, &preview, &mut points, &mut result) == 0 {
                eprintln!("Uncertain overlap. Keep the original photos.");
                std::process::exit(2);
            }
            for k in 0..4 {
                port::cells_push(&mut pairs, cells_at(&result, k));
            }
        }
        previous = Some(preview);
        let w = port::bitmap_w(&src);
        port::cells_push(&mut sizes, w);
        port::cells_push(&mut sizes, port::bitmap_h(&src));
        sources.push(src);
    }
    let width = cells_at(&sizes, 0).min(1400);
    assert_eq!(rg_layout(&mut sizes, &mut pairs, width, &mut maps), 1);
    let end = port::cells_len(&maps) - 2;
    let w = cells_at(&maps, end);
    let h = cells_at(&maps, end + 1);
    let mut file = std::io::BufWriter::new(std::fs::File::create(output).unwrap());
    write!(file, "P5\n{w} {h}\n255\n").unwrap();
    for y in (0..h).step_by(32) {
        let lines = (h - y).min(32);
        let dst = bitmap_new(w, lines, 1);
        for (page, source) in sources.iter().enumerate() {
            assert_eq!(
                rg_paint(source, &dst, &mut maps, page as i32, y, &mut depth),
                1
            );
        }
        for j in 0..lines {
            for i in 0..w {
                file.write_all(&[port::bitmap_u8(&dst, i, j, 0) as u8])
                    .unwrap();
            }
        }
    }
    println!(
        "{:?}",
        (0..end / 4)
            .map(|p| [
                cells_at(&maps, p * 4) as f64 / 1e6,
                cells_at(&maps, p * 4 + 1) as f64 / 1e6,
                cells_at(&maps, p * 4 + 2) as f64 / 24.,
                cells_at(&maps, p * 4 + 3) as f64 / 24.
            ])
            .collect::<Vec<_>>()
    );
}
