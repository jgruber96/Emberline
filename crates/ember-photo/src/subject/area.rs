//! Two tools the steps of subject isolation share: the average of a plane
//! over a square round each pixel, and the pieces a set of pixels falls
//! into.

/// The average of `plane`, `width` pixels wide, over the square that reaches
/// `radius` pixels each way from every pixel. At the picture's border the
/// square is cut off, and the average is of the part that is picture.
///
/// It is read off a summed-area table (Crow, "Summed-Area Tables for Texture
/// Mapping", SIGGRAPH 1984), so the work does not grow with the radius. The
/// table is summed in double precision, top to bottom, one way only: the
/// result is the same wherever it is run.
pub(crate) fn box_mean(
    plane: &[f32],
    width: usize,
    radius: usize,
    table: &mut Vec<f64>,
) -> Vec<f32> {
    if width == 0 {
        return Vec::new();
    }
    let height = plane.len() / width;
    let stride = width + 1;
    table.clear();
    table.resize(stride * (height + 1), 0.0);
    for y in 0..height {
        let mut along = 0.0f64;
        for x in 0..width {
            along += f64::from(plane[y * width + x]);
            table[(y + 1) * stride + x + 1] = table[y * stride + x + 1] + along;
        }
    }
    let mut mean = vec![0.0f32; plane.len()];
    for y in 0..height {
        let (top, bottom) = (y.saturating_sub(radius), (y + radius + 1).min(height));
        for x in 0..width {
            let (left, right) = (x.saturating_sub(radius), (x + radius + 1).min(width));
            let sum = table[bottom * stride + right]
                - table[top * stride + right]
                - table[bottom * stride + left]
                + table[top * stride + left];
            mean[y * width + x] = (sum / ((bottom - top) * (right - left)) as f64) as f32;
        }
    }
    mean
}

/// The pieces of a set of pixels: runs of pixels that touch, corners
/// included.
#[derive(Debug)]
pub(crate) struct Pieces {
    /// The piece of every pixel, numbered from 1; 0 for a pixel not in the
    /// set.
    pub(crate) piece: Vec<u32>,
    /// How many pixels each piece has; `sizes[0]` is not used.
    pub(crate) sizes: Vec<usize>,
}

impl Pieces {
    /// The pieces of the pixels for which `set` holds.
    pub(crate) fn of(set: &[bool], width: usize) -> Self {
        let height = set.len().checked_div(width).unwrap_or(0);
        let mut piece = vec![0u32; set.len()];
        let mut sizes = vec![0usize];
        let mut stack = Vec::new();
        for start in 0..set.len() {
            if !set[start] || piece[start] != 0 {
                continue;
            }
            let number = sizes.len() as u32;
            let mut size = 0;
            piece[start] = number;
            stack.push(start);
            while let Some(at) = stack.pop() {
                size += 1;
                let (x, y) = (at % width, at / width);
                for ny in y.saturating_sub(1)..(y + 2).min(height) {
                    for nx in x.saturating_sub(1)..(x + 2).min(width) {
                        let next = ny * width + nx;
                        if set[next] && piece[next] == 0 {
                            piece[next] = number;
                            stack.push(next);
                        }
                    }
                }
            }
            sizes.push(size);
        }
        Self { piece, sizes }
    }

    /// The size of the largest piece, or 0 if there is none.
    pub(crate) fn largest(&self) -> usize {
        self.sizes.iter().skip(1).copied().max().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_average_over_a_square_is_exact_and_stops_at_the_border() {
        let (width, height) = (7, 5);
        let plane: Vec<f32> = (0..width * height).map(|i| (i % 11) as f32).collect();
        let mut table = Vec::new();
        let mean = box_mean(&plane, width, 1, &mut table);
        for y in 0..height {
            for x in 0..width {
                let (mut sum, mut count) = (0.0f64, 0.0);
                for ny in y.saturating_sub(1)..(y + 2).min(height) {
                    for nx in x.saturating_sub(1)..(x + 2).min(width) {
                        sum += f64::from(plane[ny * width + nx]);
                        count += 1.0;
                    }
                }
                assert_eq!(mean[y * width + x], (sum / count) as f32, "({x}, {y})");
            }
        }
        // A square wider than the picture is the picture's own average.
        let all = box_mean(&plane, width, 100, &mut table);
        let whole = plane.iter().map(|&v| f64::from(v)).sum::<f64>() / plane.len() as f64;
        assert!(all.iter().all(|&v| v == whole as f32));
        assert!(box_mean(&[], 0, 3, &mut table).is_empty());
    }

    #[test]
    fn pixels_that_touch_are_one_piece() {
        // Two pieces: one joined through a corner, one apart.
        let rows = ["##...", "..#..", ".....", "...##"];
        let set: Vec<bool> = rows
            .iter()
            .flat_map(|row| row.chars().map(|c| c == '#'))
            .collect();
        let pieces = Pieces::of(&set, 5);
        assert_eq!(pieces.sizes, vec![0, 3, 2]);
        assert_eq!(pieces.piece[0], 1);
        assert_eq!(pieces.piece[7], 1);
        assert_eq!(pieces.piece[19], 2);
        assert_eq!(pieces.piece[2], 0);
        assert_eq!(pieces.largest(), 3);
        assert_eq!(Pieces::of(&[false; 6], 3).largest(), 0);
    }
}
