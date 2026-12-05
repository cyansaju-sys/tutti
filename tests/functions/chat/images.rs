use super::*;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tutti-images-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_pasted_image_is_saved_and_can_be_attached() {
    let dir = folder("paste");
    let file = save_pasted(&dir, 2, 1, vec![255; 8]).unwrap();
    assert_eq!(file.file_name().unwrap(), "image.png");
    assert_eq!(image::image_dimensions(&file).unwrap(), (2, 1));
    let mut attached = Vec::new();
    assert!(attach(&mut attached, [file]));
    assert_eq!(attached.len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn only_small_images_are_attached_up_to_the_limit() {
    let dir = folder("attach");
    let image = dir.join("a.PNG");
    let text = dir.join("a.txt");
    std::fs::write(&image, "x").unwrap();
    std::fs::write(&text, "x").unwrap();
    let mut attached = Vec::new();
    assert!(!attach(&mut attached, [image.clone(), text]));
    assert_eq!(attached, std::slice::from_ref(&image));
    assert!(!attach(&mut attached, std::iter::repeat_n(image, LIMIT)));
    assert_eq!(attached.len(), LIMIT);
    let _ = std::fs::remove_dir_all(dir);
}
