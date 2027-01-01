//! Every pixel of a picture keeps its place and its channels, whatever its alpha.

use vitrum::BackdropImage;

#[test]
fn every_pixel_is_laid_over_black_in_its_own_place() {
    for (width, height) in [(1, 1), (3, 2), (5, 7)] {
        let count = (width * height) as usize;
        let rgba: Vec<u8> = (0..count)
            .flat_map(|i| {
                [
                    i as u8,
                    100 + i as u8,
                    200 + i as u8,
                    [0, 1, 128, 254, 255][i % 5],
                ]
            })
            .collect();
        let mut bgra = rgba.clone();
        let mut want = Vec::new();
        for i in 0..count {
            bgra.swap(i * 4, i * 4 + 2);
            let over = |c: usize| {
                let value = f64::from(rgba[i * 4 + c]) * f64::from(rgba[i * 4 + 3]) / 255.0;
                value.round() as u8
            };
            want.extend([over(2), over(1), over(0), 255]);
        }
        let read = |image: Option<BackdropImage>| image.expect("a picture").bgra().to_vec();
        assert_eq!(read(BackdropImage::from_rgba(width, height, &rgba)), want);
        assert_eq!(read(BackdropImage::from_bgra(width, height, &bgra)), want);
    }
}
