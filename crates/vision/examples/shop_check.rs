//! Reads the shop on recorded frames: `cargo run --example shop_check -- <frame.jpg>...`
fn main() {
    #[cfg(any(windows, target_os = "macos"))]
    {
        for path in std::env::args().skip(1) {
            let img = image::open(&path).expect("open").to_rgba8();
            // A fresh reader per frame: recorded frames aren't consecutive.
            let mut r = buddy_vision::shop::ShopReader::new(Box::new(
                buddy_vision::ocr::OsOcr::new().expect("ocr"),
            ));
            let read = r.read(&img).expect("read");
            let names: Vec<&str> = read.cards.iter().map(|c| c.name.as_str()).collect();
            println!(
                "{path}\t{}\t{:.1}ms\t{}",
                read.visible,
                read.ms,
                names.join(", ")
            );
        }
    }
}
