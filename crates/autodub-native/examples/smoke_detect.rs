use autodub_native::detect_browser_media;

fn main() {
    let media = detect_browser_media();
    println!("{media:#?}");
}
