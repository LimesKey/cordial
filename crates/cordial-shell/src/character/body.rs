//! Reading a body of fifteen parts that does not stand as `rig.rs` expects.
//!
//! Roblox's file has no names, but all these bodies share one of two layouts of
//! their texture, so a part's place in it says which one it is. Three things need
//! that: a part hidden under clothes is not in the file, a player can choose a pose
//! for their picture and the file is in that pose, and layered clothes are one mesh
//! over several parts that has to bend with them.

use std::collections::HashMap;

use super::math::*;
use super::model::Corner;
use super::rig::{limb, Bounds, Roles, ARM, CHEST, HEAD, HIPS, LEG, ROLES};

/// Each layout: where the character's right limbs begin from the left, where the
/// chest begins from below, and the same for a foot, a shin, a thigh, a hand, a
/// forearm and an upper arm. The numbers are halfway between what was seen.
const SHEETS: [(f32, f32, [f32; 6]); 2] =
    [(0.71, 0.62, [-0.1, 0.08, 0.17, 0.47, 0.58, 0.7]), (0.74, 0.785, [0.4, 0.48, 0.555, 0.67, 0.765, 0.83])];
/// The head and the trunk are left of this, and the limbs right of it.
const LIMBS: f32 = 0.425;

/// A plain body, to put a part where the file has none: the middle and half the
/// size of the head, the hips and the chest, then of a left leg and arm from above.
const PLAIN: [[Vec3; 2]; 9] = [
    [[0.0, 4.5, 0.0], [0.6, 0.6, 0.6]],
    [[0.0, 2.2, 0.0], [1.0, 0.2, 0.5]],
    [[0.0, 3.1, 0.0], [1.0, 0.8, 0.5]],
    [[0.5, 1.56, 0.0], [0.5, 0.63, 0.5]],
    [[0.5, 0.81, 0.0], [0.5, 0.62, 0.5]],
    [[0.5, 0.15, 0.0], [0.5, 0.15, 0.5]],
    [[1.5, 3.28, 0.0], [0.5, 0.6, 0.5]],
    [[1.5, 2.71, 0.0], [0.5, 0.55, 0.5]],
    [[1.5, 2.11, 0.0], [0.5, 0.19, 0.5]],
];

/// How far from a limb its clothes may be, and how much further away than the nearest
/// part a second one may be for cloth to move a little with that too. In studs.
const LOOSE: f64 = 0.45;
const SEAM: f64 = 0.25;
/// Cloth faces away from what it is worn around. So many studs count against a part
/// that it faces, or the side of a wide jumper would move with the arm beside it.
const FACING: f64 = 0.4;
/// How many times the shares are evened out between neighbours.
const EVEN: usize = 8;

/// Degrees the trunk, a leg and an arm may be off in a body that just stands. Of 29
/// avatars, those that stood had up to 6, 18 and 37, and the two posed ones 15 and 33 of
/// the trunk.
const TILTED: f64 = 10.0;
const BOWED: f64 = 20.0;
const RAISED: f64 = 55.0;

/// From where to where a part reaches, by its joints.
type Bones = Roles<[Vec3; 2]>;

/// Which part is in each role by its place in the texture, or `None` when that does
/// not tell. Parts that are not in the file are left out.
pub fn on_sheet(body: &[(usize, &[Corner])]) -> Option<Roles<Option<usize>>> {
    let role = |corners: &[Corner], (right, chest, rows): &(f32, f32, [f32; 6])| {
        let edge = |i: usize, pick: fn(f32, f32) -> f32| corners.iter().map(|c| c[i]).reduce(pick);
        // The file's v counts from below and a corner's from above.
        let (left, end, v) = (edge(6, f32::min)?, edge(6, f32::max)?, 1.0 - edge(7, f32::max)?);
        if left < LIMBS {
            // A head of its own kind has a texture of its own, all over.
            let head = end > LIMBS + 0.01 || v < chest - 0.13;
            return Some(if head { HEAD } else { HIPS + usize::from(v >= *chest) });
        }
        let row = rows.iter().rposition(|low| v >= *low)?;
        Some(limb(if row < 3 { LEG } else { ARM }, usize::from((left + end) / 2.0 < *right), 2 - row % 3))
    };
    SHEETS.iter().find_map(|sheet| {
        let mut part = [None; ROLES];
        for &(n, corners) in body {
            if part[role(corners, sheet)?].replace(n).is_some() {
                return None;
            }
        }
        // Without these there is nothing to hang the others on.
        (part[HEAD].is_some() && part[CHEST].or(part[HIPS]).is_some()).then_some(part)
    })
}

/// The same role on the other side.
fn mirrored(role: usize) -> usize {
    if role < 3 {
        role
    } else {
        3 + (role - 3) / 6 * 6 + ((role - 3) % 6 + 3) % 6
    }
}

fn plain() -> Roles<Bounds> {
    std::array::from_fn(|role| {
        let right = role >= 3 && (role - 3) % 6 < 3;
        let [mut middle, half] = PLAIN[if role < 3 { role } else { 3 + (role - 3) / 6 * 3 + (role - 3) % 3 }];
        middle[0] *= if right { -1.0 } else { 1.0 };
        Bounds { low: sub(middle, half), high: add(middle, half) }
    })
}

/// A box for each role: the part's own, or its twin's on the other side, or a plain
/// body's at this one's size.
pub fn filled(boxes: &Roles<Option<Bounds>>) -> Roles<Bounds> {
    let plain = plain();
    let around = |of: &Roles<Bounds>, i: usize| {
        let known = || (0..ROLES).filter(|&role| boxes[role].is_some()).map(|role| of[role]);
        let low = known().map(|b| b.low[i]).fold(f64::MAX, f64::min);
        (low, known().map(|b| b.high[i]).fold(f64::MIN, f64::max) - low)
    };
    let given = boxes.map(|b| b.unwrap_or(Bounds { low: [0.0; 3], high: [0.0; 3] }));
    let fit: [(f64, f64, f64); 3] = std::array::from_fn(|i| {
        let ((from, wide), (to, real)) = (around(&plain, i), around(&given, i));
        (from, to, real / wide)
    });
    let fitted = |p: Vec3| std::array::from_fn(|i| fit[i].1 + (p[i] - fit[i].0) * fit[i].2);
    std::array::from_fn(|role| {
        boxes[role]
            .or_else(|| {
                let Bounds { low, high } = boxes[mirrored(role)]?;
                Some(Bounds { low: [-high[0], low[1], low[2]], high: [-low[0], high[1], high[2]] })
            })
            .unwrap_or(Bounds { low: fitted(plain[role].low), high: fitted(plain[role].high) })
    })
}

/// The joints from the boxes alone, whatever the pose: two neighbours meet in the
/// middle of where their boxes overlap, and a limb's first joint is opposite its
/// second.
pub fn bones(boxes: &Roles<Bounds>) -> Bones {
    let middle = |role: usize| boxes[role].middle();
    let meet = |a: usize, b: usize| {
        let (a, b) = (boxes[a], boxes[b]);
        std::array::from_fn(|i| (a.low[i].max(b.low[i]) + a.high[i].min(b.high[i])) / 2.0)
    };
    let beyond = |joint: Vec3, role: usize| add_scaled(joint, sub(middle(role), joint), 2.0);
    let mut bones = [[[0.0; 3]; 2]; ROLES];
    let (waist, neck) = (meet(HIPS, CHEST), meet(CHEST, HEAD));
    bones[HIPS] = [beyond(waist, HIPS), waist];
    bones[CHEST] = [waist, neck];
    bones[HEAD] = [neck, beyond(neck, HEAD)];
    for (what, side) in [(LEG, 0), (LEG, 1), (ARM, 0), (ARM, 1)] {
        let [a, b, c] = [0, 1, 2].map(|piece| limb(what, side, piece));
        let (bend, end) = (meet(a, b), meet(b, c));
        bones[a] = [beyond(bend, a), bend];
        bones[b] = [bend, end];
        bones[c] = [end, beyond(end, c)];
    }
    bones
}

/// The turn that takes the direction `from` to `to` the short way.
fn swing(from: Vec3, to: Vec3) -> Mat {
    let (from, to) = (unit(from), unit(to));
    let (axis, c) = (cross(from, to), dot(from, to));
    // Opposite: which way round is not known, and no joint does that.
    if c < -0.999 {
        return UNMOVED;
    }
    let [x, y, z] = axis;
    let k = [[0.0, -z, y], [z, 0.0, -x], [-y, x, 0.0]];
    let mut turn = UNMOVED;
    for i in 0..3 {
        for j in 0..3 {
            turn[i][j] += k[i][j] + (0..3).map(|n| k[i][n] * k[n][j]).sum::<f64>() / (1.0 + c);
        }
    }
    turn
}

/// `turn`, corrected until the part's sides face along its own axes. The joints do not
/// show a limb's turn about its length, and nothing changes for a round one.
fn squared(turn: Mat, corners: &[Corner]) -> Mat {
    let point = |c: &Corner| [-f64::from(c[0]), f64::from(c[1]), -f64::from(c[2])];
    let sides = corners
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| cross(sub(point(&t[1]), point(&t[0])), sub(point(&t[2]), point(&t[0]))));
    let sides: Vec<Vec3> = sides.collect();
    let all = sides.iter().map(|&n| size(n)).sum::<f64>().max(1e-9);
    let mut now = turn;
    for _ in 0..30 {
        let back = transposed(&now);
        let twist = sides.iter().fold([0.0; 3], |sum, &n| {
            let n = at(&back, n);
            let most = (1..3).fold(0, |k, i| if n[i].abs() > n[k].abs() { i } else { k });
            let mut axis = [0.0; 3];
            axis[most] = n[most].signum();
            add(sum, cross(axis, n))
        });
        let [x, y, z] = twist.map(|c| (c / all).to_degrees());
        now = product(&[now, rx(x), ry(y), rz(z)]);
    }
    // Further than that it found another side than the one meant.
    if angle(&mul(&transposed(&turn), &now)) < 50.0 {
        now
    } else {
        turn
    }
}

fn angle(m: &Mat) -> f64 {
    ((m[0][0] + m[1][1] + m[2][2] - 1.0) / 2.0).clamp(-1.0, 1.0).acos().to_degrees()
}

/// How each part was turned from standing straight, or `None` for a body that stands.
fn turned(bones: &Bones, corners: &Roles<&[Corner]>) -> Option<Roles<Mat>> {
    let along = |role: usize| sub(bones[role][1], bones[role][0]);
    let trunk = |role: usize, what: usize| {
        let aside = sub(bones[limb(what, 1, 0)][0], bones[limb(what, 0, 0)][0]);
        let y = unit(along(role));
        let x = unit(add_scaled(aside, y, -dot(aside, y)));
        let z = cross(x, y);
        let row = |i: usize| [x[i], y[i], z[i], 0.0];
        [row(0), row(1), row(2), [0.0, 0.0, 0.0, 1.0]]
    };
    // The hips are too flat for a direction of their own.
    let (chest, hips) = (trunk(CHEST, ARM), trunk(CHEST, LEG));
    // In every file arms hang a little forward and out, and some legs are bowed.
    let hangs = |what: usize, most: f64| {
        let mut pieces = [0, 1, 3, 4].into_iter().map(|n| unit(along(limb(what, n / 3, n % 3))));
        pieces.all(|way| -way[1] > most.to_radians().cos())
    };
    if angle(&chest).max(angle(&hips)) < TILTED && hangs(LEG, BOWED) && hangs(ARM, RAISED) {
        return None;
    }
    let mut turn = [UNMOVED; ROLES];
    turn[CHEST] = squared(chest, corners[CHEST]);
    turn[HIPS] = squared(hips, corners[HIPS]);
    turn[HEAD] = squared(turn[CHEST], corners[HEAD]);
    for (what, on) in [(LEG, HIPS), (ARM, CHEST)] {
        for side in [0, 1] {
            let mut parent = turn[on];
            for piece in 0..2 {
                let role = limb(what, side, piece);
                parent = squared(mul(&swing(at(&parent, [0.0, -1.0, 0.0]), along(role)), &parent), corners[role]);
                turn[role] = parent;
            }
            let end = limb(what, side, 2);
            turn[end] = squared(parent, corners[end]);
        }
    }
    Some(turn)
}

/// A matrix for each part that stands a posed body up straight, or `None` when it
/// does already.
pub fn straightened(bones: &Bones, corners: &Roles<&[Corner]>) -> Option<Roles<Mat>> {
    let turn = turned(bones, corners)?;
    let mut back = [UNMOVED; ROLES];
    let hips = bones[HIPS][1];
    back[HIPS] = pin(&transposed(&turn[HIPS]), hips, [0.0, hips[1], 0.0]);
    let mut hang = |role: usize, on: usize, joint: Vec3| {
        back[role] = pin(&transposed(&turn[role]), joint, at(&back[on], joint));
    };
    hang(CHEST, HIPS, bones[CHEST][0]);
    hang(HEAD, CHEST, bones[HEAD][0]);
    for (what, on) in [(LEG, HIPS), (ARM, CHEST)] {
        for side in [0, 1] {
            let [a, b, c] = [0, 1, 2].map(|piece| limb(what, side, piece));
            for (role, on) in [(a, on), (b, a), (c, b)] {
                hang(role, on, bones[role][0]);
            }
        }
    }
    Some(back)
}

/// For each point of a garment the two roles it moves with, and the second one's share.
pub type Hangs = Vec<[f32; 3]>;

/// How clothes hang on the body. `None` for what is not worn around arms or legs and stays
/// stiff, such as a sword or wings. `points` are places and the directions they face,
/// and all is of the same pose.
pub fn garment(points: &[[Vec3; 2]], boxes: &Roles<Bounds>, bones: &Bones) -> Option<Hangs> {
    // How far a point is along a bone, from 0 to 1, and from it. And how thick the part is.
    let from = |p: Vec3, role: usize| {
        let [a, b] = bones[role];
        let (way, d) = (sub(b, a), sub(p, a));
        let along = dot(d, way) / dot(way, way).max(1e-6);
        (along, sub(d, way.map(|c| c * along.clamp(0.0, 1.0))))
    };
    let thick = |role: usize| {
        let sides = sub(boxes[role].high, boxes[role].low);
        (sides[0] + sides[2]) / 4.0
    };
    // Cloth is on all four sides of what it is worn around.
    let around = |aside: &dyn Fn(Vec3) -> Option<Vec3>| {
        let quarter = |d: Vec3| 1u8 << (usize::from(d[0] > 0.0) * 2 + usize::from(d[2] > 0.0));
        points.iter().filter_map(|&[p, _]| aside(p)).fold(0, |seen, d| seen | quarter(d)) == 15
    };
    let beside = |p: Vec3, role: usize| Some(from(p, role)).filter(|(along, _)| (0.2..0.9).contains(along));
    let pieces = [LEG, ARM].into_iter().flat_map(|what| [0, 1, 3, 4].map(|n| limb(what, n / 3, n % 3)));
    let near = |p: Vec3, role: usize| beside(p, role).map(|(_, d)| d).filter(|&d| size(d) < thick(role) + LOOSE);
    let mut on: Vec<usize> = pieces.filter(|&role| around(&|p| near(p, role))).collect();
    // A skirt is around both legs and not around each.
    let thighs = [0, 1].map(|side| limb(LEG, side, 0));
    let between = add(boxes[thighs[0]].middle(), boxes[thighs[1]].middle()).map(|c| c / 2.0);
    let skirt = |p: Vec3| thighs.iter().any(|&role| beside(p, role).is_some()).then(|| sub(p, between));
    if !on.contains(&thighs[0]) && around(&skirt) {
        on.extend([0, 1].into_iter().flat_map(|side| [limb(LEG, side, 0), limb(LEG, side, 1)]));
    }
    // One is a bracelet.
    if on.len() < 2 {
        return None;
    }
    // Cloth around a thigh reaches the shin, and around a shin the thigh.
    let whole = on.iter().flat_map(|role| [(role - 3) / 3 * 3 + 3, (role - 3) / 3 * 3 + 4]);
    on = whole.collect();
    on.sort_unstable();
    on.dedup();
    // What is below where the legs begin moves with them.
    let mut hips = boxes[HIPS];
    hips.low[1] = thighs.iter().map(|&role| bones[role][0][1]).fold(hips.low[1], f64::max);
    // Below 0 inside.
    let trunk = |p: Vec3, Bounds { low, high }: Bounds| {
        let out: Vec3 = std::array::from_fn(|i| (low[i] - p[i]).max(p[i] - high[i]));
        size(out.map(|c| c.max(0.0))) + out.into_iter().fold(f64::MIN, f64::max).min(0.0)
    };
    let hang = |&[p, n]: &[Vec3; 2]| {
        let facing = |d: Vec3| FACING / 2.0 * (1.0 - dot(d, n) / (size(d) * size(n)).max(1e-6));
        let limb = |&role: &usize| {
            let (_, d) = from(p, role);
            (size(d) - thick(role) + facing(d), role)
        };
        let middle = |role: usize, shape: Bounds| {
            let d = sub(p, shape.middle());
            (trunk(p, shape) + facing([d[0], 0.0, d[2]]), role)
        };
        let mut near: Vec<(f64, usize)> =
            on.iter().map(limb).chain([middle(HIPS, hips), middle(CHEST, boxes[CHEST])]).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let share = (0.5 - (near[1].0 - near[0].0) / (2.0 * SEAM)).max(0.0);
        let mut all = [0.0; ROLES];
        all[near[0].1] = 1.0 - share;
        all[near[1].1] = share;
        all
    };
    // Corners in the same place are one point of the cloth, and stay together.
    let mut known = HashMap::new();
    let mut shares: Vec<Roles<f64>> = Vec::new();
    let which: Vec<usize> = points
        .iter()
        .map(|point| {
            *known.entry(point[0].map(|c| (c * 1e3).round() as i64)).or_insert_with(|| {
                shares.push(hang(point));
                shares.len() - 1
            })
        })
        .collect();
    // A few times the mean of the neighbours, or cloth tears where two of them went
    // with different parts.
    for _ in 0..EVEN {
        let mut sums: Vec<(Roles<f64>, f64)> = shares.iter().map(|own| (*own, 1.0)).collect();
        for t in which.as_chunks::<3>().0 {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                for (to, from) in [(a, b), (b, a)] {
                    sums[to].1 += 1.0;
                    sums[to].0.iter_mut().zip(&shares[from]).for_each(|(sum, c)| *sum += c);
                }
            }
        }
        shares = sums.into_iter().map(|(all, count)| all.map(|c| c / count)).collect();
    }
    let two = |all: &Roles<f64>| {
        let mut order: [usize; ROLES] = std::array::from_fn(|role| role);
        order.sort_by(|&a, &b| all[b].total_cmp(&all[a]));
        let [a, b] = [order[0], order[1]];
        [a as f32, b as f32, (all[b] / (all[a] + all[b])) as f32]
    };
    let two: Vec<[f32; 3]> = shares.iter().map(two).collect();
    Some(which.into_iter().map(|n| two[n]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::rig::Rig;

    /// A plain body as in a file, with the first layout's texture and each part moved.
    fn body(pose: &Roles<Mat>) -> Roles<Vec<Corner>> {
        const ROWS: [f32; 6] = [0.27, 0.12, 0.0, 0.77, 0.62, 0.5];
        // Two triangles for each side of a box.
        const SIDES: [[usize; 4]; 6] =
            [[0, 2, 1, 3], [4, 5, 6, 7], [0, 1, 4, 5], [2, 6, 3, 7], [0, 4, 2, 6], [1, 3, 5, 7]];
        let plain = plain();
        std::array::from_fn(|role| {
            let (left, v) = match role {
                0..3 => (0.0, [0.0, 0.53, 0.7][role]),
                _ if (role - 3) % 6 < 3 => (0.71, ROWS[(role - 3) / 6 * 3 + (role - 3) % 3]),
                _ => (0.43, ROWS[(role - 3) / 6 * 3 + (role - 3) % 3]),
            };
            let Bounds { low, high } = plain[role];
            let corner = |n: usize| {
                let p = std::array::from_fn(|i| if n >> i & 1 == 0 { low[i] } else { high[i] });
                let [x, y, z] = at(&pose[role], p).map(|c| c as f32);
                [-x, y, -z, 0.0, 0.0, 1.0, left + 0.28 * (n & 1) as f32, 1.0 - v]
            };
            SIDES.iter().flat_map(|&[a, b, c, d]| [a, b, c, c, b, d]).map(corner).collect()
        })
    }

    fn bounds(corners: &[Corner]) -> Bounds {
        let edge = |i: usize, pick: fn(f32, f32) -> f32| f64::from(corners.iter().map(|c| c[i]).reduce(pick).unwrap());
        Bounds { low: [0, 1, 2].map(|i| edge(i, f32::min)), high: [0, 1, 2].map(|i| edge(i, f32::max)) }
    }

    /// As one may for a picture: turned, striding, an arm up.
    fn stride() -> Roles<Mat> {
        let bones = bones(&plain());
        let mut pose = [UNMOVED; ROLES];
        let hips = pin(&ry(25.0), [0.0; 3], [0.0; 3]);
        (pose[HIPS], pose[CHEST], pose[HEAD]) = (hips, hips, hips);
        for (what, side, lift, bend) in
            [(LEG, 0, -35.0, 30.0), (LEG, 1, 25.0, 20.0), (ARM, 0, -100.0, -30.0), (ARM, 1, 20.0, -15.0)]
        {
            let mut on = hips;
            for (piece, angle) in [(0, lift), (1, bend), (2, 0.0)] {
                let role = limb(what, side, piece);
                let joint = bones[role][0];
                on = mul(&on, &pin(&rx(angle), joint, joint));
                pose[role] = on;
            }
        }
        pose
    }

    #[test]
    fn a_part_is_known_by_its_texture_and_may_be_hidden() {
        let file = body(&stride());
        let all: Vec<(usize, &[Corner])> = file.iter().enumerate().rev().map(|(n, c)| (n, &c[..])).collect();
        assert_eq!(on_sheet(&all), Some(std::array::from_fn(Some)));
        let hidden = [HIPS, limb(ARM, 0, 0), limb(LEG, 1, 2)];
        let fewer: Vec<_> = all.iter().copied().filter(|(n, _)| !hidden.contains(n)).collect();
        assert_eq!(on_sheet(&fewer), Some(std::array::from_fn(|n| (!hidden.contains(&n)).then_some(n))));
        // Two in one place: it is not this kind of texture.
        assert_eq!(on_sheet(&[&all[..], &all[..1]].concat()), None);
        assert_eq!(on_sheet(&[]), None);
    }

    #[test]
    fn a_hidden_part_is_where_its_twin_or_a_plain_body_has_it() {
        let whole = plain();
        let mut known = whole.map(Some);
        for role in [HIPS, limb(ARM, 0, 0), limb(LEG, 0, 0), limb(LEG, 1, 0)] {
            known[role] = None;
        }
        for (got, want) in filled(&known).iter().zip(&whole) {
            assert!(size(sub(got.low, want.low)) + size(sub(got.high, want.high)) < 1e-6, "{got:?} and not {want:?}");
        }
    }

    #[test]
    fn a_posed_body_is_stood_up_and_a_standing_one_is_left() {
        let pose = stride();
        let file = body(&pose);
        let turned = |c: &[Corner]| {
            let Bounds { low, high } = bounds(c);
            Bounds { low: [-high[0], low[1], -high[2]], high: [-low[0], high[1], -low[2]] }
        };
        let corners: Roles<&[Corner]> = std::array::from_fn(|role| &file[role][..]);
        let back = straightened(&bones(&corners.map(turned)), &corners).unwrap();
        for role in 0..ROLES {
            let left = angle(&mul(&back[role], &pose[role]));
            assert!(left < 3.0, "role {role} is still turned by {left}");
        }
        assert!(straightened(&bones(&plain()), &corners).is_none());

        // And without some of its parts one that stands is drawn, and a posed one is not.
        let rig = |file: &Roles<Vec<Corner>>, without: usize| {
            let parts: Vec<_> =
                (0..ROLES).filter(|&n| n != without).map(|n| ("Player", bounds(&file[n]), &file[n][..])).collect();
            Rig::new(&parts).is_some()
        };
        let standing = body(&[UNMOVED; ROLES]);
        assert!(rig(&standing, HIPS) && rig(&file, ROLES) && !rig(&file, HIPS) && !rig(&standing, HEAD));
    }

    #[test]
    fn sleeves_bend_with_their_arms_and_wings_are_stiff() {
        let boxes = plain();
        let ring = |role: usize| {
            let middle = boxes[role].middle();
            let corners = [[-0.6, 0.0, -0.6], [0.6, 0.0, -0.6], [-0.6, 0.0, 0.6], [0.6, 0.0, 0.6]];
            [0, 1, 2, 2, 1, 3].map(|n| corners[n]).map(|d| [add(middle, d), d])
        };
        let arms = [0, 1].map(|side| limb(ARM, side, 0));
        let sleeves = arms.map(ring).concat();
        let hangs = garment(&sleeves, &boxes, &bones(&boxes)).unwrap();
        for (n, [first, _, share]) in hangs.into_iter().enumerate() {
            assert!((first as usize - 3) / 3 == (arms[n / 6] - 3) / 3 && (0.0..=0.5).contains(&share), "{n}: {first}");
        }
        let wings: Vec<_> = sleeves.iter().map(|&[p, d]| [[p[0], p[1], -0.6], d]).collect();
        assert!(garment(&wings, &boxes, &bones(&boxes)).is_none());
        assert!(garment(&ring(arms[0]), &boxes, &bones(&boxes)).is_none());
    }
}
