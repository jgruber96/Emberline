//! What colours a part of the picture is made of: a mixture of a few
//! bell-shaped clouds of colour (a Gaussian mixture model), as GrabCut keeps
//! one for the subject and one for the background (Rother, Kolmogorov and
//! Blake, "GrabCut: Interactive Foreground Extraction using Iterated Graph
//! Cuts", ACM Transactions on Graphics, 2004, section 3.1).
//!
//! A mixture answers one question: how surprising is this colour here? The
//! answer is the paper's `D`, less a constant: for the cloud that fits best,
//! minus the logarithm of the cloud's share, plus half the logarithm of its
//! spread, plus half the colour's distance from its middle measured in
//! spreads.
//!
//! A mixture is started by dividing its colours into groups, and the paper
//! does not say how. They are divided here as Orchard and Bouman divide the
//! colours of a picture to choose a palette ("Color Quantization of Images",
//! IEEE Transactions on Signal Processing, 1991): the group that varies most
//! along any one direction is cut in two across that direction, through its
//! mean, until there are enough groups. Unlike a start from colours picked at
//! random, it gives the same groups every time.
//!
//! Colours are a file's red, green and blue as they are stored, on a scale
//! of 0 to 255: the distances that matter here are those the eye sees, which
//! the stored values follow far better than linear light does.

/// The clouds in a mixture: five, as in the paper.
pub(crate) const PARTS: usize = 5;

/// Red, green and blue, each 0 to 255.
pub(crate) type Colour = [f32; 3];

/// Added to the spread of every cloud along every direction, in squared
/// levels: a colour cannot be told from one half a level away, whatever a
/// flat patch of the picture claims.
const LEAST_SPREAD: f64 = 0.25;

/// A symmetric three-by-three matrix: `xx, xy, xz, yy, yz, zz`.
type Symmetric = [f64; 6];

/// The number of colours in a group, their sum, and the sum of their
/// products.
#[derive(Debug, Clone, Copy, Default)]
struct Sums {
    count: f64,
    sum: [f64; 3],
    products: Symmetric,
}

impl Sums {
    fn add(&mut self, colour: Colour) {
        let [r, g, b] = colour.map(f64::from);
        self.count += 1.0;
        self.sum[0] += r;
        self.sum[1] += g;
        self.sum[2] += b;
        self.products[0] += r * r;
        self.products[1] += r * g;
        self.products[2] += r * b;
        self.products[3] += g * g;
        self.products[4] += g * b;
        self.products[5] += b * b;
    }

    fn mean(&self) -> [f64; 3] {
        self.sum.map(|sum| sum / self.count)
    }

    /// How the colours vary about their mean.
    fn spread(&self) -> Symmetric {
        let [r, g, b] = self.mean();
        let n = self.count;
        [
            self.products[0] / n - r * r,
            self.products[1] / n - r * g,
            self.products[2] / n - r * b,
            self.products[3] / n - g * g,
            self.products[4] / n - g * b,
            self.products[5] / n - b * b,
        ]
    }
}

/// The direction along which a spread is widest, and the spread along it:
/// the largest eigenvalue of the matrix and its eigenvector, by Jacobi's
/// rotations, which need nothing but arithmetic and square roots.
fn widest(spread: Symmetric) -> (f64, [f64; 3]) {
    let [xx, xy, xz, yy, yz, zz] = spread;
    let mut a = [[xx, xy, xz], [xy, yy, yz], [xz, yz, zz]];
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..16 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off < 1e-12 {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-300 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            // A' = J^T A J, with J the rotation in the plane of p and q.
            for row in &mut a {
                let (ap, aq) = (row[p], row[q]);
                row[p] = c * ap - s * aq;
                row[q] = s * ap + c * aq;
            }
            let (row_p, row_q) = (a[p], a[q]);
            for k in 0..3 {
                a[p][k] = c * row_p[k] - s * row_q[k];
                a[q][k] = s * row_p[k] + c * row_q[k];
            }
            for row in &mut v {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    let mut best = 0;
    for k in 1..3 {
        if a[k][k] > a[best][best] {
            best = k;
        }
    }
    (a[best][best], [v[0][best], v[1][best], v[2][best]])
}

/// Divides `colours` into at most `groups` groups and returns the group of
/// each. Fewer come back where the colours do not vary enough to divide
/// further; the groups are numbered from 0 with none left empty.
pub(crate) fn divide(colours: &[Colour], groups: usize) -> Vec<u8> {
    let mut group = vec![0u8; colours.len()];
    if colours.is_empty() {
        return group;
    }
    let mut sums = vec![Sums::default()];
    for &colour in colours {
        sums[0].add(colour);
    }
    while sums.len() < groups.min(usize::from(u8::MAX)) {
        // The group that varies most along one direction.
        let mut cut: Option<(usize, f64, [f64; 3])> = None;
        for (index, each) in sums.iter().enumerate() {
            let (width, direction) = widest(each.spread());
            if each.count >= 2.0 && cut.is_none_or(|(_, most, _)| width > most) {
                cut = Some((index, width, direction));
            }
        }
        let Some((index, width, direction)) = cut else {
            break;
        };
        if width <= LEAST_SPREAD {
            break;
        }
        let mean = sums[index].mean();
        let level = direction[0] * mean[0] + direction[1] * mean[1] + direction[2] * mean[2];
        let new = sums.len() as u8;
        let (mut stays, mut goes) = (Sums::default(), Sums::default());
        for (&colour, group) in colours.iter().zip(&mut group) {
            if usize::from(*group) != index {
                continue;
            }
            let along = direction[0] * f64::from(colour[0])
                + direction[1] * f64::from(colour[1])
                + direction[2] * f64::from(colour[2]);
            if along > level {
                *group = new;
                goes.add(colour);
            } else {
                stays.add(colour);
            }
        }
        if goes.count == 0.0 || stays.count == 0.0 {
            // Rounding put every colour on one side: it cannot be divided.
            for group in &mut group {
                if *group == new {
                    *group = index as u8;
                }
            }
            break;
        }
        sums[index] = stays;
        sums.push(goes);
    }
    group
}

/// One cloud of colour.
#[derive(Debug, Clone, Copy)]
struct Cloud {
    mean: [f64; 3],
    /// The inverse of its spread.
    inverse: Symmetric,
    /// Minus the logarithm of its share of the mixture, plus half the
    /// logarithm of the size of its spread.
    offset: f64,
}

impl Cloud {
    fn surprise(&self, colour: Colour) -> f64 {
        let x = f64::from(colour[0]) - self.mean[0];
        let y = f64::from(colour[1]) - self.mean[1];
        let z = f64::from(colour[2]) - self.mean[2];
        let i = &self.inverse;
        let distance = x * (i[0] * x + 2.0 * i[1] * y + 2.0 * i[2] * z)
            + y * (i[3] * y + 2.0 * i[4] * z)
            + z * i[5] * z;
        self.offset + 0.5 * distance
    }
}

/// The colours of the subject, or of the background.
#[derive(Debug, Clone)]
pub(crate) struct Mixture {
    clouds: Vec<Cloud>,
}

impl Mixture {
    /// The mixture of `colours`, each given with its group: one cloud to a
    /// group that has any colours. Groups past [`PARTS`] are not counted.
    pub(crate) fn learn(colours: impl Iterator<Item = (Colour, u8)>) -> Self {
        let mut sums = [Sums::default(); PARTS];
        let mut all = 0.0;
        for (colour, group) in colours {
            if let Some(sums) = sums.get_mut(usize::from(group)) {
                sums.add(colour);
                all += 1.0;
            }
        }
        let clouds = sums
            .iter()
            .filter(|sums| sums.count > 0.0)
            .map(|sums| {
                let [mut xx, xy, xz, mut yy, yz, mut zz] = sums.spread();
                xx += LEAST_SPREAD;
                yy += LEAST_SPREAD;
                zz += LEAST_SPREAD;
                // The inverse, by cofactors.
                let (cxx, cxy, cxz) = (yy * zz - yz * yz, xz * yz - xy * zz, xy * yz - xz * yy);
                let size = xx * cxx + xy * cxy + xz * cxz;
                let (cyy, cyz, czz) = (xx * zz - xz * xz, xy * xz - xx * yz, xx * yy - xy * xy);
                Cloud {
                    mean: sums.mean(),
                    inverse: [cxx, cxy, cxz, cyy, cyz, czz].map(|c| c / size),
                    offset: -libm::log(sums.count / all) + 0.5 * libm::log(size),
                }
            })
            .collect();
        Self { clouds }
    }

    /// Whether there are no colours in it at all.
    pub(crate) fn is_empty(&self) -> bool {
        self.clouds.is_empty()
    }

    /// The cloud `colour` fits best, and how surprising the colour is there.
    /// An empty mixture is surprised without limit.
    fn best(&self, colour: Colour) -> (u8, f64) {
        let mut best = (0u8, f64::INFINITY);
        for (index, cloud) in self.clouds.iter().enumerate() {
            let surprise = cloud.surprise(colour);
            if surprise < best.1 {
                best = (index as u8, surprise);
            }
        }
        best
    }

    /// The group `colour` belongs to: the cloud it fits best.
    pub(crate) fn group(&self, colour: Colour) -> u8 {
        self.best(colour).0
    }

    /// How surprising `colour` is in this mixture: the paper's `D`, less a
    /// constant that is the same for every mixture.
    pub(crate) fn surprise(&self, colour: Colour) -> f64 {
        self.best(colour).1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_fixtures::rng::Rng;

    /// `count` colours scattered about `middle` by `spread` levels.
    fn cloud(rng: &mut Rng, middle: Colour, spread: f64, count: usize) -> Vec<Colour> {
        (0..count)
            .map(|_| middle.map(|level| (f64::from(level) + spread * rng.normal()) as f32))
            .collect()
    }

    #[test]
    fn the_widest_direction_of_a_spread_is_found() {
        // Colours along the grey diagonal, with a little spread across it.
        let mut sums = Sums::default();
        let mut rng = Rng::new(3);
        for _ in 0..4000 {
            let along = 40.0 * rng.normal();
            let across = 2.0 * rng.normal();
            sums.add([
                (100.0 + along + across) as f32,
                (100.0 + along - across) as f32,
                (100.0 + along) as f32,
            ]);
        }
        let (width, direction) = widest(sums.spread());
        let diagonal = 1.0 / 3f64.sqrt();
        for part in direction {
            assert!((part.abs() - diagonal).abs() < 0.01, "{direction:?}");
        }
        assert!((width - 3.0 * 1600.0).abs() < 400.0, "{width}");
        // A spread with nothing off the diagonal is read straight off.
        let (width, direction) = widest([1.0, 0.0, 0.0, 9.0, 0.0, 4.0]);
        assert_eq!((width, direction), (9.0, [0.0, 1.0, 0.0]));
    }

    #[test]
    fn colours_are_divided_where_they_differ_most() {
        // Four clouds strung out from dark to light: cut first between the
        // second and the third, then each half between its two.
        let mut rng = Rng::new(7);
        let mut colours = cloud(&mut rng, [30.0, 40.0, 50.0], 5.0, 300);
        colours.extend(cloud(&mut rng, [90.0, 80.0, 100.0], 5.0, 300));
        colours.extend(cloud(&mut rng, [160.0, 170.0, 150.0], 5.0, 300));
        colours.extend(cloud(&mut rng, [230.0, 220.0, 225.0], 5.0, 300));
        let groups = divide(&colours, 4);
        let starts = [0, 300, 600, 900];
        for start in starts {
            let first = groups[start];
            assert!(
                groups[start..start + 300].iter().all(|&g| g == first),
                "the colours from {start} are in one group"
            );
        }
        for (index, a) in starts.iter().enumerate() {
            for b in &starts[index + 1..] {
                assert_ne!(groups[*a], groups[*b]);
            }
        }
    }

    #[test]
    fn colours_all_alike_are_one_group() {
        let colours = vec![[10.0, 20.0, 30.0]; 50];
        assert!(divide(&colours, 5).iter().all(|&group| group == 0));
        assert!(divide(&[], 5).is_empty());
        // And every group asked for is used when the colours allow.
        let mut rng = Rng::new(1);
        let colours = cloud(&mut rng, [128.0, 128.0, 128.0], 40.0, 2000);
        let groups = divide(&colours, 5);
        for group in 0..5 {
            assert!(groups.contains(&group), "group {group} is empty");
        }
        assert!(groups.iter().all(|&group| group < 5));
    }

    #[test]
    fn a_colour_is_least_surprising_in_the_mixture_it_came_from() {
        let mut rng = Rng::new(11);
        let mut warm = cloud(&mut rng, [210.0, 160.0, 120.0], 8.0, 500);
        warm.extend(cloud(&mut rng, [120.0, 60.0, 40.0], 6.0, 500));
        let mut cool = cloud(&mut rng, [60.0, 90.0, 150.0], 8.0, 500);
        cool.extend(cloud(&mut rng, [200.0, 210.0, 230.0], 6.0, 500));
        let learn = |colours: &[Colour]| {
            let groups = divide(colours, PARTS);
            Mixture::learn(colours.iter().copied().zip(groups))
        };
        let (warm_mix, cool_mix) = (learn(&warm), learn(&cool));
        let fits = |colours: &[Colour], own: &Mixture, other: &Mixture| {
            colours
                .iter()
                .filter(|&&colour| own.surprise(colour) < other.surprise(colour))
                .count()
        };
        assert!(fits(&warm, &warm_mix, &cool_mix) >= 995);
        assert!(fits(&cool, &cool_mix, &warm_mix) >= 995);
        // A colour belongs to the cloud it is nearest.
        assert_ne!(
            warm_mix.group([210.0, 160.0, 120.0]),
            warm_mix.group([120.0, 60.0, 40.0])
        );
    }

    #[test]
    fn a_flat_patch_makes_a_cloud_that_still_has_a_spread() {
        let mixture = Mixture::learn(std::iter::repeat_n(([90.0, 90.0, 90.0], 0u8), 100));
        let here = mixture.surprise([90.0, 90.0, 90.0]);
        let near = mixture.surprise([91.0, 90.0, 90.0]);
        let far = mixture.surprise([120.0, 90.0, 90.0]);
        assert!(here.is_finite() && near.is_finite() && far.is_finite());
        assert!(here < near && near < far);
        // A mixture of nothing fits nothing.
        let empty = Mixture::learn(std::iter::empty());
        assert!(empty.is_empty());
        assert_eq!(empty.surprise([1.0, 2.0, 3.0]), f64::INFINITY);
    }
}
