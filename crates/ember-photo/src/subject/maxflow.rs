//! The cheapest cut between two sets of pixels: the minimum cut of a grid.
//!
//! Every pixel is a node, joined to its eight neighbours by links and to one
//! of two terminals, the *source* (the subject) and the *sink* (the
//! background). A cut divides the nodes into those left with the source and
//! those left with the sink, and costs the capacity of every link it severs.
//! The cheapest cut is found as the largest flow from source to sink, which
//! comes to the same number (Ford and Fulkerson, 1956).
//!
//! The flow is found by the algorithm of Boykov and Kolmogorov, "An
//! Experimental Comparison of Min-Cut/Max-Flow Algorithms for Energy
//! Minimization in Vision" (IEEE Transactions on Pattern Analysis and
//! Machine Intelligence, 2004), section 3, written here from the paper. Two
//! search trees are kept, one rooted at each terminal, and three steps are
//! repeated:
//!
//! - **growth**: the trees take in free nodes along links that still have
//!   room, until a node of one tree touches a node of the other, which is a
//!   path from source to sink;
//! - **augmentation**: as much flow as the path has room for is pushed along
//!   it, which fills at least one link; the nodes below a filled link have
//!   lost their parent and are *orphans*;
//! - **adoption**: each orphan looks for a new parent among its neighbours in
//!   the same tree, one still joined to the terminal; an orphan that finds
//!   none becomes free, and its children become orphans in turn.
//!
//! The trees are kept from one path to the next, which is what makes the
//! algorithm quick on pictures.
//!
//! Two things here are this implementation's own. The graph is a grid and
//! nothing else, so a link is found from a node and one of eight directions,
//! and no list of links is stored; a rim of unused nodes round the grid lets
//! every node have all eight neighbours. And an orphan's search remembers,
//! for the length of one adoption step, which nodes it has already followed
//! to a terminal and how far away it was, so that no path is followed twice;
//! the paper leaves how to do that open.
//!
//! Capacities are whole numbers, so the flow is exact, the algorithm always
//! ends, and the cut is the same on every platform.

use std::collections::VecDeque;

/// A node's neighbours, clockwise from the one to its right. The opposite of
/// direction `d` is `d ^ 4`.
const DIRECTIONS: usize = 8;

/// The four directions that name every link once: right, down and right,
/// down, down and left.
pub(crate) const HALF: [usize; 4] = [0, 1, 2, 3];

/// Which tree a node is in.
const FREE: u8 = 0;
const SOURCE: u8 = 1;
const SINK: u8 = 2;

/// What a node's parent is, where it is not a direction: its terminal, none
/// (the node is free), or none yet (the node is an orphan).
const TERMINAL: u8 = 8;
const NONE: u8 = 9;
const ORPHAN: u8 = 10;

/// A grid of pixels to cut.
#[derive(Debug)]
pub(crate) struct Grid {
    width: usize,
    height: usize,
    /// Nodes in a row, the rim included.
    stride: usize,
    /// How far each direction moves through the nodes.
    step: [isize; DIRECTIONS],
    /// The capacity of every link, as it was set: `capacity[node * 8 +
    /// direction]` is that of the link from `node` towards the neighbour in
    /// `direction`.
    capacity: Vec<i32>,
    /// What is left of each link's capacity.
    room: Vec<i32>,
    /// What is left of each node's link to a terminal: above zero, from the
    /// source; below, to the sink.
    terminal: Vec<i32>,
    tree: Vec<u8>,
    parent: Vec<u8>,
    /// The adoption step in which a node was last followed to its terminal,
    /// and how many links away the terminal was.
    stamp: Vec<u32>,
    distance: Vec<u32>,
    time: u32,
    active: VecDeque<u32>,
    queued: Vec<bool>,
    orphans: VecDeque<u32>,
}

impl Grid {
    /// A grid of `width` by `height` pixels with no links.
    pub(crate) fn new(width: usize, height: usize) -> Self {
        let stride = width + 2;
        let nodes = stride * (height + 2);
        let s = stride as isize;
        Self {
            width,
            height,
            stride,
            step: [1, s + 1, s, s - 1, -1, -s - 1, -s, -s + 1],
            capacity: vec![0; nodes * DIRECTIONS],
            room: vec![0; nodes * DIRECTIONS],
            terminal: vec![0; nodes],
            tree: vec![FREE; nodes],
            parent: vec![NONE; nodes],
            stamp: vec![0; nodes],
            distance: vec![0; nodes],
            time: 0,
            active: VecDeque::new(),
            queued: vec![false; nodes],
            orphans: VecDeque::new(),
        }
    }

    fn node(&self, x: usize, y: usize) -> usize {
        (y + 1) * self.stride + x + 1
    }

    fn towards(&self, node: usize, direction: usize) -> usize {
        node.wrapping_add_signed(self.step[direction])
    }

    /// Joins the pixel at `(x, y)` to its neighbour in `direction`, one of
    /// [`HALF`], with `capacity` each way. A neighbour off the grid is not
    /// joined.
    pub(crate) fn set_link(&mut self, x: usize, y: usize, direction: usize, capacity: i32) {
        let (dx, dy): (isize, isize) = match direction {
            0 => (1, 0),
            1 => (1, 1),
            2 => (0, 1),
            _ => (-1, 1),
        };
        let (nx, ny) = (x as isize + dx, y as isize + dy);
        if nx < 0 || nx >= self.width as isize || ny >= self.height as isize {
            return;
        }
        let node = self.node(x, y);
        let other = self.towards(node, direction);
        self.capacity[node * DIRECTIONS + direction] = capacity.max(0);
        self.capacity[other * DIRECTIONS + (direction ^ 4)] = capacity.max(0);
    }

    /// Joins the pixel at `(x, y)` to a terminal: with `pull` above zero, to
    /// the source with that capacity; below zero, to the sink with its size.
    ///
    /// A node joined to both terminals, by `a` from the source and `b` to
    /// the sink, is cut the same way as one joined by `a - b` alone: the
    /// smaller of the two flows straight through whatever the cut.
    pub(crate) fn set_terminal(&mut self, x: usize, y: usize, pull: i32) {
        let node = self.node(x, y);
        self.terminal[node] = pull;
    }

    /// Finds the largest flow, and with it the cheapest cut. Returns the
    /// flow. The links are as they were set; the terminals are used up, and
    /// are set again before the next cut.
    pub(crate) fn solve(&mut self) -> i64 {
        self.room.copy_from_slice(&self.capacity);
        self.tree.fill(FREE);
        self.parent.fill(NONE);
        self.stamp.fill(0);
        self.queued.fill(false);
        self.active.clear();
        self.orphans.clear();
        self.time = 0;
        for y in 0..self.height {
            for x in 0..self.width {
                let node = self.node(x, y);
                let pull = self.terminal[node];
                if pull != 0 {
                    self.tree[node] = if pull > 0 { SOURCE } else { SINK };
                    self.parent[node] = TERMINAL;
                    self.distance[node] = 1;
                    self.activate(node);
                }
            }
        }

        let mut flow = 0i64;
        while let Some(&front) = self.active.front() {
            let p = front as usize;
            let mine = self.tree[p];
            if mine != FREE {
                let mut direction = 0;
                while direction < DIRECTIONS {
                    let q = self.towards(p, direction);
                    // Room for flow to run from the source's tree outwards,
                    // or into the sink's tree.
                    let room = if mine == SOURCE {
                        self.room[p * DIRECTIONS + direction]
                    } else {
                        self.room[q * DIRECTIONS + (direction ^ 4)]
                    };
                    if room > 0 {
                        let theirs = self.tree[q];
                        if theirs == FREE {
                            self.tree[q] = mine;
                            self.parent[q] = (direction ^ 4) as u8;
                            self.stamp[q] = self.stamp[p];
                            self.distance[q] = self.distance[p] + 1;
                            self.activate(q);
                        } else if theirs != mine {
                            flow += if mine == SOURCE {
                                self.augment(p, q, direction)
                            } else {
                                self.augment(q, p, direction ^ 4)
                            };
                            self.adopt();
                            if self.tree[p] != mine {
                                break;
                            }
                            // The same link may have room for another path.
                            continue;
                        }
                    }
                    direction += 1;
                }
            }
            self.active.pop_front();
            self.queued[p] = false;
        }
        flow
    }

    /// Whether the pixel at `(x, y)` is left with the source by the cut.
    pub(crate) fn with_source(&self, x: usize, y: usize) -> bool {
        self.tree[self.node(x, y)] == SOURCE
    }

    fn activate(&mut self, node: usize) {
        if !self.queued[node] {
            self.queued[node] = true;
            self.active.push_back(node as u32);
        }
    }

    /// Pushes as much flow as there is room for along the path from the
    /// source through its tree to `s`, over the link from `s` in `direction`
    /// to `t`, and through the sink's tree to the sink. Returns how much.
    fn augment(&mut self, s: usize, t: usize, direction: usize) -> i64 {
        // The narrowest place on the path.
        let mut most = self.room[s * DIRECTIONS + direction];
        let mut node = s;
        loop {
            let up = self.parent[node];
            if up == TERMINAL {
                most = most.min(self.terminal[node]);
                break;
            }
            let above = self.towards(node, usize::from(up));
            most = most.min(self.room[above * DIRECTIONS + (usize::from(up) ^ 4)]);
            node = above;
        }
        node = t;
        loop {
            let up = self.parent[node];
            if up == TERMINAL {
                most = most.min(-self.terminal[node]);
                break;
            }
            most = most.min(self.room[node * DIRECTIONS + usize::from(up)]);
            node = self.towards(node, usize::from(up));
        }

        // The flow, and an orphan below every link it fills.
        self.room[s * DIRECTIONS + direction] -= most;
        self.room[t * DIRECTIONS + (direction ^ 4)] += most;
        node = s;
        loop {
            let up = self.parent[node];
            if up == TERMINAL {
                self.terminal[node] -= most;
                if self.terminal[node] == 0 {
                    self.orphan(node);
                }
                break;
            }
            let up = usize::from(up);
            let above = self.towards(node, up);
            self.room[above * DIRECTIONS + (up ^ 4)] -= most;
            self.room[node * DIRECTIONS + up] += most;
            if self.room[above * DIRECTIONS + (up ^ 4)] == 0 {
                self.orphan(node);
            }
            node = above;
        }
        node = t;
        loop {
            let up = self.parent[node];
            if up == TERMINAL {
                self.terminal[node] += most;
                if self.terminal[node] == 0 {
                    self.orphan(node);
                }
                break;
            }
            let up = usize::from(up);
            let above = self.towards(node, up);
            self.room[node * DIRECTIONS + up] -= most;
            self.room[above * DIRECTIONS + (up ^ 4)] += most;
            if self.room[node * DIRECTIONS + up] == 0 {
                self.orphan(node);
            }
            node = above;
        }
        i64::from(most)
    }

    fn orphan(&mut self, node: usize) {
        self.parent[node] = ORPHAN;
        self.orphans.push_back(node as u32);
    }

    /// Finds every orphan a parent, or sets it free.
    fn adopt(&mut self) {
        // What was known of the trees before the flow was pushed is known
        // no longer.
        if self.time == u32::MAX {
            self.stamp.fill(0);
            self.time = 0;
        }
        self.time += 1;
        while let Some(orphan) = self.orphans.pop_front() {
            let p = orphan as usize;
            let mine = self.tree[p];
            // The neighbour nearest its terminal, of those in the same tree
            // that still have room towards this node.
            let mut best: Option<(usize, u32)> = None;
            for direction in 0..DIRECTIONS {
                let q = self.towards(p, direction);
                if self.tree[q] != mine || self.room_from(mine, p, q, direction) <= 0 {
                    continue;
                }
                if let Some(distance) = self.rooted(q)
                    && best.is_none_or(|(_, nearest)| distance < nearest)
                {
                    best = Some((direction, distance));
                }
            }
            match best {
                Some((direction, distance)) => {
                    self.parent[p] = direction as u8;
                    self.stamp[p] = self.time;
                    self.distance[p] = distance + 1;
                }
                None => {
                    for direction in 0..DIRECTIONS {
                        let q = self.towards(p, direction);
                        if self.tree[q] != mine {
                            continue;
                        }
                        if self.room_from(mine, p, q, direction) > 0 {
                            // It may take this node back in later.
                            self.activate(q);
                        }
                        if usize::from(self.parent[q]) == direction ^ 4 {
                            self.orphan(q);
                        }
                    }
                    self.tree[p] = FREE;
                    self.parent[p] = NONE;
                }
            }
        }
    }

    /// The room for flow between `p` and its neighbour `q` in `direction`,
    /// the way a tree of kind `tree` would use it with `q` as the parent:
    /// from `q` to `p` in the source's tree, from `p` to `q` in the sink's.
    fn room_from(&self, tree: u8, p: usize, q: usize, direction: usize) -> i32 {
        if tree == SOURCE {
            self.room[q * DIRECTIONS + (direction ^ 4)]
        } else {
            self.room[p * DIRECTIONS + direction]
        }
    }

    /// How many links `node` is from its terminal by way of its parents, or
    /// `None` if they lead to an orphan instead.
    ///
    /// Every node on the way is marked with the answer for this adoption
    /// step. A marked node stays joined to its terminal until the step is
    /// over: a node comes loose only below an orphan that finds no parent,
    /// and nothing below an orphan can have been followed to a terminal.
    fn rooted(&mut self, node: usize) -> Option<u32> {
        let mut at = node;
        let mut links = 0u32;
        let total = loop {
            if self.stamp[at] == self.time {
                break self.distance[at] + links;
            }
            match self.parent[at] {
                TERMINAL => {
                    self.stamp[at] = self.time;
                    self.distance[at] = 1;
                    break 1 + links;
                }
                NONE | ORPHAN => return None,
                up => {
                    at = self.towards(at, usize::from(up));
                    links += 1;
                }
            }
        };
        let mut at = node;
        let mut distance = total;
        while self.stamp[at] != self.time {
            self.stamp[at] = self.time;
            self.distance[at] = distance;
            distance -= 1;
            at = self.towards(at, usize::from(self.parent[at]));
        }
        Some(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_fixtures::rng::Rng;

    /// A grid with links and terminals of its own to compare against.
    struct Case {
        width: usize,
        height: usize,
        /// `links[(y * width + x) * 4 + half]`.
        links: Vec<i32>,
        pulls: Vec<i32>,
    }

    impl Case {
        fn random(width: usize, height: usize, seed: u64, most: f64) -> Self {
            let mut rng = Rng::new(seed);
            let mut whole = |most: f64| rng.range(0.0, most) as i32;
            let links = (0..width * height * 4).map(|_| whole(most)).collect();
            let pulls = (0..width * height)
                .map(|_| whole(2.0 * most) - most as i32)
                .collect();
            Self {
                width,
                height,
                links,
                pulls,
            }
        }

        fn grid(&self) -> Grid {
            let mut grid = Grid::new(self.width, self.height);
            for y in 0..self.height {
                for x in 0..self.width {
                    for half in HALF {
                        grid.set_link(x, y, half, self.links[(y * self.width + x) * 4 + half]);
                    }
                    grid.set_terminal(x, y, self.pulls[y * self.width + x]);
                }
            }
            grid
        }

        /// What it costs to leave the pixels for which `with_source` says so
        /// with the source and the rest with the sink.
        fn cost(&self, with_source: impl Fn(usize, usize) -> bool) -> i64 {
            let mut cost = 0i64;
            for y in 0..self.height {
                for x in 0..self.width {
                    let pull = self.pulls[y * self.width + x];
                    let here = with_source(x, y);
                    if here && pull < 0 || !here && pull > 0 {
                        cost += i64::from(pull.abs());
                    }
                    for (half, (dx, dy)) in [(1i64, 0i64), (1, 1), (0, 1), (-1, 1)]
                        .into_iter()
                        .enumerate()
                    {
                        let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                        if nx < 0 || nx >= self.width as i64 || ny >= self.height as i64 {
                            continue;
                        }
                        if here != with_source(nx as usize, ny as usize) {
                            cost += i64::from(self.links[(y * self.width + x) * 4 + half]);
                        }
                    }
                }
            }
            cost
        }
    }

    #[test]
    fn the_cut_is_the_cheapest_of_every_way_to_divide_a_small_grid() {
        for seed in 0..40 {
            let case = Case::random(3, 3, seed, 20.0);
            let mut grid = case.grid();
            let flow = grid.solve();
            let cheapest = (0u32..1 << 9)
                .map(|bits| case.cost(|x, y| bits >> (y * 3 + x) & 1 == 1))
                .min()
                .unwrap();
            assert_eq!(flow, cheapest, "seed {seed}");
            assert_eq!(
                case.cost(|x, y| grid.with_source(x, y)),
                cheapest,
                "seed {seed}"
            );
        }
    }

    #[test]
    fn the_cut_costs_what_flows_on_a_grid_of_any_shape() {
        // The largest flow is the cheapest cut, so a cut that costs exactly
        // the flow is a cheapest one.
        for (width, height, seed) in [
            (40, 30, 1),
            (64, 64, 2),
            (1, 50, 3),
            (50, 1, 4),
            (97, 53, 5),
            (120, 90, 6),
        ] {
            for most in [3.0, 1000.0] {
                let case = Case::random(width, height, seed, most);
                let mut grid = case.grid();
                let flow = grid.solve();
                assert_eq!(
                    case.cost(|x, y| grid.with_source(x, y)),
                    flow,
                    "{width} x {height}, capacities up to {most}"
                );
            }
        }
    }

    #[test]
    fn a_grid_is_cut_the_same_again_with_new_terminals() {
        let case = Case::random(30, 20, 9, 50.0);
        let mut grid = case.grid();
        let first = grid.solve();
        let cut: Vec<bool> = (0..600).map(|i| grid.with_source(i % 30, i / 30)).collect();
        for y in 0..20 {
            for x in 0..30 {
                grid.set_terminal(x, y, case.pulls[y * 30 + x]);
            }
        }
        assert_eq!(grid.solve(), first);
        let again: Vec<bool> = (0..600).map(|i| grid.with_source(i % 30, i / 30)).collect();
        assert_eq!(cut, again);
    }

    #[test]
    fn a_strong_pull_is_never_cut_from_its_terminal() {
        // A dot pulled to the source harder than all its links together
        // stays with it, in a field pulled gently the other way.
        let mut grid = Grid::new(9, 9);
        for y in 0..9 {
            for x in 0..9 {
                for half in HALF {
                    grid.set_link(x, y, half, 10);
                }
                grid.set_terminal(x, y, if (x, y) == (4, 4) { 81 } else { -1 });
            }
        }
        grid.solve();
        for y in 0..9 {
            for x in 0..9 {
                assert_eq!(grid.with_source(x, y), (x, y) == (4, 4), "({x}, {y})");
            }
        }
    }

    #[test]
    fn nothing_flows_where_nothing_pulls_both_ways() {
        let mut grid = Grid::new(5, 4);
        for y in 0..4 {
            for x in 0..5 {
                for half in HALF {
                    grid.set_link(x, y, half, 7);
                }
                grid.set_terminal(x, y, 3);
            }
        }
        assert_eq!(grid.solve(), 0);
        assert!(grid.with_source(2, 2));
        assert_eq!(Grid::new(0, 0).solve(), 0);
    }
}
