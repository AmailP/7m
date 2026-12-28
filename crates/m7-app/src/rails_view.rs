//! Guard rails as drawn: a W-beam on posts every 2 m, straight until a car bends it.
//!
//! The chunk builder gives a chunk's rails as data (`chunk_rails`: each piece's two ends
//! with their heights, and whether a post stands at its first), and one function makes
//! their mesh (`rail_mesh`), a mesh of its own per chunk (`road_view::LAYER_RAILS`): the
//! rest of the chunk is fixed, this one is made again when a rail in it is bent
//! (`bend_rails`).
//!
//! A rail's bend is the world's (`changes::Changes`): how far each node of a piece (every
//! `contact::RAIL_NODE`) is pushed, and to which side. A drawn piece finds its bend by its
//! rail's name (`link`). A replay shows the rails as they were at its moment. A bent piece is
//! split at its nodes, each node drawn where its bend says; a post moves with its node.
//! Where two pieces meet, the end they share is drawn once, at the mean of what each says
//! (the contact spreads a dent from piece to piece by the distance along the beam, a
//! piece's own last node by whole nodes: the two differ by up to `RAIL_SLOPE` times half
//! a node, 5 cm, and each piece is pushed across its own line), so the beam runs on through
//! the joint. The beam's two faces stand off it along one sideways direction at each point
//! two spans share, inside a piece and from piece to piece (`shared_side`), so no slit opens
//! at a kink.
//!
//! A chunk is a 256 m square of a road scene or a level-15 cell of the world scene
//! (`Ground`); its rails are one mesh, beside its bricks (`place`) and in none of them, the
//! same in both details. The rails' lines are the ones the obstacles are made of: the road
//! scene's, or those of the world tile in memory. (World pictures stored before the rails had
//! a group of their own hold them with the other thin things, straight.)

use crate::changes::{At, Changes, Id, RailId};
use crate::contact::{rail_joined, rail_left, RAIL_NODE};
use crate::layout::{Layout, ObstacleKind, Shape};
use crate::meshes::MeshBuilder;
use crate::place::Area;
use crate::road_view::{self, v3, POST};
#[cfg(test)]
use crate::{road_view::CHUNK, scene::RoadScene};
use crate::sim::Sim;
use bevy::prelude::*;
use m7_scene::format::Line3;
use m7_scene::s2cell::Cell;
use m7_scene::s2frame::S2Frame;

const RAIL: [f32; 4] = [0.72, 0.74, 0.77, 1.0];

/// The bends as they are, or were, at a moment.
pub(crate) type Bends<'a> = (&'a Changes, At);

/// One piece of a guard rail.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Piece {
    /// Its two ends: x, the height of its foot, z [m].
    pub a: [f64; 3],
    pub b: [f64; 3],
    /// Whether a post stands at its first end.
    pub post: bool,
    /// The rail it is a piece of, once looked up (`link`): the name of its bend.
    pub rail: Option<RailId>,
    /// The rail pieces joined to its first and its second end.
    pub joined: [Vec<End>; 2],
}

/// An end of a rail piece, as its obstacle has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct End {
    rail: RailId,
    /// 0: its first end, 1: its second.
    end: usize,
    /// The piece's last node: 0 for one shorter than half of `RAIL_NODE`, pushed as a whole.
    last: usize,
    /// The unit direction to the piece's left.
    left: [f64; 2],
    /// The piece's length [m].
    len: f64,
}

impl End {
    /// The end `end` of `rail`.
    fn new(rail: RailId, end: usize) -> End {
        let [a, b] = rail.ends();
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        End {
            rail,
            end,
            last: (len / RAIL_NODE).round() as usize,
            left: rail_left(a, b),
            len,
        }
    }

    /// How far its node, and the next one into the piece, are pushed to the left [m].
    fn pushes(&self, bends: Bends) -> [f64; 2] {
        let nodes = match self.end {
            0 => [0, self.last.min(1)],
            _ => [self.last, self.last.saturating_sub(1)],
        };
        nodes.map(|k| bends.0.bend(self.rail, k, bends.1))
    }

    /// The unit direction the beam leaves this end in, into its piece, as its bend says.
    fn inward(&self, bends: Bends) -> [f64; 2] {
        let [q, next] = self.pushes(bends);
        // (as drawn: from node to node, the last span what is left of the piece)
        let span = match (self.end, self.last) {
            (_, 0 | 1) => self.len,
            (0, _) => RAIL_NODE,
            (_, n) => self.len - (n - 1) as f64 * RAIL_NODE,
        };
        let on = if self.end == 0 { 1.0 } else { -1.0 };
        let (l, slope) = (self.left, (next - q) / span);
        // (along a piece: its left turned a quarter to the right)
        let d = [-on * l[1] + slope * l[0], on * l[0] + slope * l[1]];
        let n = d[0].hypot(d[1]);
        [d[0] / n, d[1] / n]
    }
}

/// The pieces of one rail line, a post every 2 m of beam.
///
/// The 2 m are counted in the mesh's own f32 numbers, as they always were (`v3`, from the
/// origin of the meshes built on this thread): two pieces of 1 m sum to 2 m or just under
/// it by the last bit, so the posts stand where they did only if the line is walked from
/// the same origin (`road_view::scene_origin` for a streamed chunk).
pub(crate) fn pieces(pts: &[[f64; 3]]) -> impl Iterator<Item = Piece> + '_ {
    let mut since = 0.0f32;
    pts.windows(2).map(move |w| {
        let (a, b) = (v3(w[0][0], w[0][1], w[0][2]), v3(w[1][0], w[1][1], w[1][2]));
        since += (b - a).length();
        let post = since >= 2.0;
        if post {
            since = 0.0;
        }
        Piece {
            a: w[0],
            b: w[1],
            post,
            rail: None,
            joined: Default::default(),
        }
    })
}

/// The rails drawn into `tiles`: the pieces that start in its square, in the scene's order.
pub(crate) fn chunk_rails(lines: &[Line3], tiles: &road_view::Tiles) -> Vec<Piece> {
    let mut out = Vec::new();
    for l in lines {
        if tiles.overlaps(road_view::bbox2(l.pts.iter().map(|p| [p[0], p[2]])), 4.0) {
            out.extend(pieces(&l.pts).filter(|p| tiles.near(p.a[0], p.a[2], 0.0)));
        }
    }
    out
}

/// The ground whose rails one mesh draws, and what that mesh's numbers are measured from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ground {
    /// Its box: the pieces that start in it are its own ...
    pub area: Area,
    /// ... in the world scene, those that start in this cell.
    cell: Option<(S2Frame, Cell)>,
    /// Where its meshes are built from (`meshes::with_origin`).
    pub origin: [f64; 2],
    /// The corner its vertices are measured from.
    corner: [f64; 2],
}

impl Ground {
    /// Chunk `key` of a road scene.
    #[cfg(test)]
    pub(crate) fn chunk(road: &RoadScene, key: (i32, i32)) -> Ground {
        let (x, z) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
        Ground { area: [x, x + CHUNK, z, z + CHUNK], cell: None, origin: road_view::scene_origin(road), corner: [x, z] }
    }

    /// Chunk cell `c` of the world scene, its picture measured from `reference`.
    pub(crate) fn cell(f: &S2Frame, c: Cell, reference: [f64; 3]) -> Ground {
        Ground { area: f.bbox(c), cell: Some((*f, c)), origin: crate::world_bake::build_origin(f, c), corner: [reference[0], reference[2]] }
    }

    /// The pieces it draws with their obstacles (`chunk_rails`, `link`), from the rail lines
    /// the scene holds there; `None` while the world tile is not in memory.
    fn linked(&self, sim: &Sim) -> Option<Vec<Piece>> {
        let (_, c) = self.cell?;
        let tile = sim.world.as_ref()?.tile_of(c)?;
        let lines = &tile.scene.rails;
        Some(self.linked_from(lines, &sim.layout))
    }

    pub(crate) fn linked_from(&self, lines: &[Line3], layout: &Layout) -> Vec<Piece> {
        let mut p = crate::meshes::with_origin(self.origin, || chunk_rails(lines, &road_view::Tiles::chunk(self.area)));
        if let Some((f, c)) = &self.cell {
            p.retain(|p| f.cell(p.a[0], p.a[2], c.level) == *c);
        }
        link(&mut p, layout);
        p
    }

    /// The mesh of its rails (`pieces`) as bent now, as the chunk's own meshes are built, with
    /// its triangles and how many pieces are bent.
    pub(crate) fn mesh(&self, pieces: &[Piece], bends: Bends) -> (Mesh, usize, usize) {
        crate::meshes::with_origin(self.origin, || {
            let (mut b, bent) = rail_mesh(pieces, bends);
            let off = crate::meshes::to_f32(self.corner[0], self.corner[1]);
            for p in &mut b.pos {
                p[0] -= off[0];
                p[2] -= off[1];
            }
            let n = b.pos.len() / 3;
            let mut m = b.build();
            m.asset_usage = bevy::asset::RenderAssetUsages::RENDER_WORLD;
            (m, n, bent)
        })
    }
}

/// Looks up each piece's obstacle (the rail segment with the same two ends, in any scene's
/// layout) and the pieces joined to its ends. A piece with no obstacle (shorter than the
/// layout keeps) is drawn straight.
pub(crate) fn link(pieces: &mut [Piece], layout: &Layout) {
    let all: Vec<u32> = match layout.grid {
        Some(_) => Vec::new(),
        None => (0..layout.obstacles.len() as u32).collect(),
    };
    for p in pieces {
        let (pa, pb) = ([p.a[0], p.a[2]], [p.b[0], p.b[2]]);
        let near = match &layout.grid {
            Some(g) => g.query(pa[0], pa[1]),
            None => &all,
        };
        let found = near.iter().copied().find(|&i| {
            let ob = &layout.obstacles[i as usize];
            matches!((ob.kind, ob.shape), (ObstacleKind::Rail, Shape::Segment { a, b, .. }) if a == pa && b == pb)
        });
        let Some(o) = found else { continue };
        p.rail = RailId::of(&layout.obstacles[o as usize]);
        for end in 0..2 {
            p.joined[end] = rail_joined(layout, o, end)
                .into_iter()
                // (a piece that runs on the same way meets it with its other end)
                .filter_map(|(i, _, same)| {
                    Some(End::new(
                        RailId::of(&layout.obstacles[i as usize])?,
                        if same { 1 - end } else { end },
                    ))
                })
                .collect();
        }
    }
}

/// The foot of a piece's beam as drawn, from its first end to its second: `None` while it
/// is straight (its own two ends); bent, a point per node, each pushed across the piece
/// by its bend (`Changes::bend`), the two ends at the mean of this piece's push there and
/// those of the pieces joined to it.
pub(crate) fn line(p: &Piece, bends: Bends) -> Option<Vec<[f64; 3]>> {
    let rail = p.rail?;
    let (dx, dz) = (p.b[0] - p.a[0], p.b[2] - p.a[2]);
    let len = dx.hypot(dz);
    let left = rail_left([p.a[0], p.a[2]], [p.b[0], p.b[2]]);
    let last = (len / RAIL_NODE).round() as usize;
    let push: Vec<f64> = (0..=last).map(|k| bends.0.bend(rail, k, bends.1)).collect();
    let end = |e: usize| {
        let q = push[e * last];
        let mut sum = [q * left[0], q * left[1]];
        for j in &p.joined[e] {
            let [q, _] = j.pushes(bends);
            sum = [sum[0] + q * j.left[0], sum[1] + q * j.left[1]];
        }
        let n = (1 + p.joined[e].len()) as f64;
        [sum[0] / n, sum[1] / n]
    };
    let (d0, d1) = (end(0), end(1));
    let bent = push.iter().any(|&q| q != 0.0);
    if !bent && d0 == [0.0; 2] && d1 == [0.0; 2] {
        return None;
    }
    let mut out = vec![[p.a[0] + d0[0], p.a[1], p.a[2] + d0[1]]];
    if bent {
        for j in 1..last {
            // (the last node is the piece's end, wherever the whole nodes end: the ones
            // before it lie at least half a node short of it)
            let s = j as f64 * RAIL_NODE;
            if s >= len {
                break;
            }
            let (t, q) = (s / len, push[j]);
            out.push([
                p.a[0] + t * dx + q * left[0],
                p.a[1] + t * (p.b[1] - p.a[1]),
                p.a[2] + t * dz + q * left[1],
            ]);
        }
    }
    out.push([p.b[0] + d1[0], p.b[1], p.b[2] + d1[1]]);
    Some(out)
}

/// The unit direction the beam's faces stand off in at end `e` of a piece, shared with the
/// piece joined there: across the mean of the ways the two run. `None` with no bend on
/// either side of the joint, or with no one piece to share it with: the piece's own.
pub(crate) fn shared_side(p: &Piece, bends: Bends, e: usize) -> Option<[f64; 2]> {
    let [other] = p.joined[e][..] else {
        return None;
    };
    let own = End::new(p.rail?, e);
    if [own, other].iter().all(|j| j.pushes(bends) == [0.0; 2]) {
        return None;
    }
    // (the way this piece runs, its first end to its second)
    let (u, v) = (own.inward(bends), other.inward(bends));
    let on = if e == 0 { 1.0 } else { -1.0 };
    let d = [on * (u[0] - v[0]), on * (u[1] - v[1])];
    let n = d[0].hypot(d[1]);
    // (a beam that turns back on itself has no such direction)
    (n > 0.1).then(|| [-d[1] / n, d[0] / n])
}

/// Draws one piece along `line`, the foot of its beam from end to end (two points for a
/// straight piece): the W-beam's two faces and its top between each two points, and its
/// post under the first. `ends`: the direction its faces stand off in at each end, where it
/// shares one (`shared_side`).
pub(crate) fn draw(bld: &mut MeshBuilder, post: bool, line: &[Vec3], ends: [Option<[f64; 2]>; 2]) {
    let run = |k: usize| (line[k + 1] - line[k]).with_y(0.0).normalize_or_zero();
    let across = |d: Vec3| Vec3::new(-d.z, 0.0, d.x);
    let last = line.len() - 1;
    let side_at = |k: usize, own: Vec3| {
        let given = if k == 0 {
            ends[0]
        } else if k == last {
            ends[1]
        } else {
            None
        };
        match given {
            Some(s) => Vec3::new(s[0] as f32, 0.0, s[1] as f32),
            None if k == 0 || k == last => own,
            None => across((run(k - 1) + run(k)).normalize_or_zero()),
        }
    };
    for (k, w) in line.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let dir = run(k);
        let side = across(dir) * 0.04;
        let (sa, sb) = (
            side_at(k, across(dir)) * 0.04,
            side_at(k + 1, across(dir)) * 0.04,
        );
        bld.colour = RAIL;
        for (lo, hi) in [(0.48f32, 0.62f32), (0.62, 0.78)] {
            let (a0, a1, b0, b1) = (
                a + Vec3::Y * lo,
                a + Vec3::Y * hi,
                b + Vec3::Y * lo,
                b + Vec3::Y * hi,
            );
            // Both faces (thin box without ends).
            bld.quad(a0 + sa, b0 + sb, b1 + sb, a1 + sa, Some(a + Vec3::Y * 0.6));
            bld.quad(a0 - sa, b0 - sb, b1 - sb, a1 - sa, Some(a + Vec3::Y * 0.6));
        }
        bld.quad(
            a + Vec3::Y * 0.78 + sa,
            b + Vec3::Y * 0.78 + sb,
            b + Vec3::Y * 0.78 - sb,
            a + Vec3::Y * 0.78 - sa,
            Some(a),
        );
        if post && k == 0 {
            bld.colour = POST;
            bld.cuboid(
                a + Vec3::Y * 0.36 - side * 2.0,
                Vec3::new(0.05, 0.40, 0.05),
                Quat::from_rotation_y((-dir.z).atan2(dir.x)),
            );
        }
    }
}

/// Draws a straight piece.
pub(crate) fn draw_straight(bld: &mut MeshBuilder, p: &Piece) {
    draw(
        bld,
        p.post,
        &[v3(p.a[0], p.a[1], p.a[2]), v3(p.b[0], p.b[1], p.b[2])],
        [None; 2],
    );
}

/// The mesh of a chunk's rails as they are bent (world coordinates, from the origin of
/// the meshes built on this thread), and how many of the pieces are drawn other than
/// straight: bent, or turned at an end to meet a bent one. Straight rails give the
/// triangles they always had.
pub(crate) fn rail_mesh(pieces: &[Piece], bends: Bends) -> (MeshBuilder, usize) {
    let mut b = MeshBuilder::new();
    let mut bent = 0;
    for p in pieces {
        let ends = [0, 1].map(|e| shared_side(p, bends, e));
        let l = line(p, bends);
        bent += (l.is_some() || ends != [None; 2]) as usize;
        let l = l.unwrap_or_else(|| vec![p.a, p.b]);
        let l: Vec<Vec3> = l.iter().map(|q| v3(q[0], q[1], q[2])).collect();
        draw(&mut b, p.post, &l, ends);
    }
    (b, bent)
}

/// A chunk's rails (`road_view::LAYER_RAILS`), on the entity that draws them.
#[derive(Component)]
pub(crate) struct ChunkRails {
    ground: Ground,
    /// Its pieces with their obstacles, looked up when a rail is first bent near it, and how
    /// many obstacles there were (the world scene's come in as it is driven: a piece's
    /// neighbour may be new).
    pieces: Option<(Vec<Piece>, usize)>,
    /// Drawn bent now.
    bent: bool,
    /// To be looked at: just shown, or a bend near it is new.
    dirty: bool,
    /// When it was last looked at or its mesh made again [s].
    last: f64,
}

impl ChunkRails {
    pub(crate) fn new(ground: Ground) -> Self {
        ChunkRails { ground, pieces: None, bent: false, dirty: true, last: f64::NEG_INFINITY }
    }

    /// Whether a bend at (x, z) may show in this chunk: within `REACH` of its box.
    fn near(&self, p: [f64; 2]) -> bool {
        crate::choice::distance(self.ground.area, p) <= REACH
    }
}

/// How far outside a chunk's box a bent rail piece's end may lie and still move a
/// piece the chunk draws: the piece itself starts in the box, or it is joined to one
/// that does and starts a piece's length away. The join lays a rail's points a metre
/// apart; `tests::ten_dents_and_their_triangles` holds its longest piece under this.
pub(crate) const REACH: f64 = 16.0;

/// A chunk's rails are made again at most this often [s]: ten times a second.
const GAP: f64 = 0.1;

/// Draws the rails as the cars have bent them: a chunk's rails are made again when a
/// bend near it is new (or the chunk is shown while rails are bent), at most ten times a
/// second each; the rest of the chunk is not touched. One job a frame, the chunk nearest
/// to a car first: its mesh, and the first time its pieces' obstacles. The two together
/// took 0.6 ms for the chunk with most rail, on an Apple laptop. A chunk shown while rails are bent is
/// drawn straight until its turn: a frame for each nearer chunk that waits.
///
/// While a replay is on screen the rails are drawn as they were at its moment.
pub(crate) fn bend_rails(
    sim: Res<crate::SimRes>,
    time: Res<Time>,
    rewind: Res<crate::telemetry::Rewind>,
    mut seen: Local<(u64, At)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
    mut chunks: Query<(Entity, &mut ChunkRails, &mut Mesh3d)>,
) {
    let (changes, at) = (&sim.0.changes, At::shown(&rewind));
    let next_seen = (changes.bends_seq(), at);
    if next_seen == *seen && !chunks.iter().any(|(_, c, _)| c.dirty) {
        return;
    }
    let layout = &sim.0.layout;
    let (n, was) = std::mem::replace(&mut *seen, next_seen);
    let since = changes.since(n);
    // (the rails were put back straight: a new scene's)
    let cleared = since.is_none();
    let bent_since = since
        .or_else(|| changes.since(0))
        .into_iter()
        .flatten()
        .filter_map(|id| match id {
            Id::Node(r, _) => Some(r),
            _ => None,
        });
    let new: Vec<[f64; 2]> = bent_since
        .chain(changes.bent_between(was, at))
        .flat_map(|r| r.ends())
        .collect();
    let now = time.elapsed_secs_f64();
    let cars: Vec<[f64; 2]> = sim
        .0
        .cars
        .iter()
        .map(|c| c.car.chassis_pose().translation)
        .map(|t| [t.x, t.z])
        .collect();
    let mut next: Option<(f64, Entity)> = None;
    for (e, mut c, _) in &mut chunks {
        if !c.dirty && ((cleared && c.bent) || new.iter().any(|p| c.near(*p))) {
            c.dirty = true;
        }
        if c.dirty && !c.bent && changes.bends().next().is_none() {
            c.dirty = false;
        }
        if c.dirty && now - c.last >= GAP {
            let d = cars
                .iter()
                .map(|p| crate::choice::distance(c.ground.area, *p))
                .fold(f64::MAX, f64::min);
            if next.is_none_or(|(n, _)| d < n) {
                next = Some((d, e));
            }
        }
    }
    let Some((e, mut c, mut mesh)) = next.and_then(|(_, e)| chunks.get_mut(e).ok()) else {
        return;
    };
    let c = &mut *c;
    // (also when it draws none of the bend: it waits its turn like the others)
    c.last = now;
    let count = layout.obstacles.len();
    if c.pieces.as_ref().is_none_or(|p| p.1 != count) {
        c.pieces = c.ground.linked(&sim.0).map(|p| (p, count));
    }
    let Some((pieces, _)) = &c.pieces else { return };
    c.dirty = false;
    let (m, _, bent) = c.ground.mesh(pieces, (changes, at));
    if !c.bent && bent == 0 {
        return;
    }
    c.bent = bent > 0;
    if let Some(aabb) = bevy::camera::primitives::MeshAabb::get_aabb(&m) {
        // (a scene switch may despawn the chunk in this very frame: `world::sync_world`)
        commands.entity(e).try_insert(aabb);
    }
    mesh.0 = meshes.add(m);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::cars::CarKind;
    use crate::contact::spread_dent;
    use crate::road_view::{Tiles, LAYER_RAILS};

    /// A mesh's triangles to the bit: corners, normals, colours, in order.
    fn bits(b: &MeshBuilder) -> Vec<[u32; 10]> {
        (0..b.pos.len())
            .map(|i| {
                let (p, n, c) = (b.pos[i], b.nor[i], b.col[i]);
                [p[0], p[1], p[2], n[0], n[1], n[2], c[0], c[1], c[2], c[3]].map(f32::to_bits)
            })
            .collect()
    }

    /// The number of `p`'s rail in `layout`.
    pub(crate) fn obstacle(p: &Piece, layout: &Layout) -> u32 {
        layout
            .obstacles
            .iter()
            .position(|o| RailId::of(o) == p.rail)
            .unwrap() as u32
    }

    /// The pieces chunk `key` draws, with their rails.
    fn linked(road: &RoadScene, layout: &Layout, key: (i32, i32)) -> Vec<Piece> {
        Ground::chunk(road, key).linked_from(&road.scene.rails, layout)
    }

    /// The chunks that draw a rail piece, with the metres of rail each draws.
    pub(crate) fn rail_chunks(lines: &[Line3]) -> std::collections::BTreeMap<(i32, i32), f64> {
        let mut out = std::collections::BTreeMap::new();
        for l in lines {
            for w in l.pts.windows(2) {
                let key = (
                    (w[0][0] / CHUNK).floor() as i32,
                    (w[0][2] / CHUNK).floor() as i32,
                );
                *out.entry(key).or_insert(0.0) += (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2]);
            }
        }
        out
    }

    /// The made-up country: two guard rails, a kilometre and a half apart.
    fn country() -> std::sync::Arc<RoadScene> {
        std::sync::Arc::new(RoadScene::made(crate::made::country()))
    }

    /// Chunk `key` of `road` as it is spawned, its pieces looked up in `layout` already (in the
    /// game they are those of the tile in memory, `Ground::linked`).
    fn spawned(road: &RoadScene, layout: &Layout, key: (i32, i32)) -> ChunkRails {
        let pieces = Some((linked(road, layout, key), layout.obstacles.len()));
        ChunkRails { pieces, ..ChunkRails::new(Ground::chunk(road, key)) }
    }

    /// The chunk builder's rail layer is the mesh `rail_mesh` makes of the chunk's pieces with
    /// no rail bent, to the bit and in order: a chunk whose rails are straight again looks as
    /// it was built. In the three chunks with most rail.
    #[test]
    fn straight_rails_are_the_ones_the_chunk_is_built_with() {
        let road = country();
        let layout = crate::layout::Layout::road_scene(&road);
        let sh = road_view::shared(&road.terrain, &road.scene);
        let mut most: Vec<_> = rail_chunks(&road.scene.rails).into_iter().collect();
        most.sort_by(|a, b| b.1.total_cmp(&a.1));
        assert!(most.len() >= 3, "{most:?}");
        crate::meshes::with_origin(road_view::scene_origin(&road), || {
            for &(key, _) in most.iter().take(3) {
                let (now, bent) = rail_mesh(&linked(&road, &layout, key), (&Changes::default(), At::Now));
                let built = road_view::chunk_tiles(&road, &sh, key, Tiles::chunk(Ground::chunk(&road, key).area))
                    .into_layers()
                    .find(|((_, _, layer), _)| *layer == LAYER_RAILS)
                    .unwrap()
                    .1;
                assert!(bent == 0 && bits(&built) == bits(&now), "chunk {key:?}");
            }
        });
    }

    /// The car rolls on for `secs`, no hand on the wheel.
    fn drive(sim: &mut crate::sim::Sim, secs: f64) {
        for _ in 0..(secs / crate::sim::DT) as usize {
            sim.tick(&crate::rail_tests::none());
        }
    }

    /// The flat rail of `rail_tests::flat_sim` as drawn pieces, with their obstacles.
    fn flat_pieces(sim: &crate::sim::Sim) -> Vec<Piece> {
        let pts: Vec<[f64; 3]> = (0..=300).map(|k| [-150.0 + k as f64, 0.0, 0.0]).collect();
        let mut ps: Vec<Piece> = pieces(&pts).collect();
        // (a piece built the other way round is the obstacle with its ends the other way)
        for p in &mut ps {
            let turned = sim.layout.obstacles.iter().any(|ob| matches!(ob.shape, Shape::Segment { a, b, .. } if a == [p.b[0], p.b[2]] && b == [p.a[0], p.a[2]]));
            if turned {
                std::mem::swap(&mut p.a, &mut p.b);
            }
        }
        link(&mut ps, &sim.layout);
        assert!(
            ps.iter().all(|p| p.rail.is_some()),
            "every drawn piece finds its obstacle"
        );
        ps
    }

    /// After a crash the drawn beam is at each node where its bend says, within 1 mm, on
    /// the side away from the car; where two pieces meet it is drawn once, between what
    /// the two say; its mesh is the straight one with a span more for each node a bent
    /// piece is split at. With every third piece, and the pieces of one stretch, built
    /// the other way round, the dent runs on through them to the same side. No slit opens:
    /// each corner a span ends with is a corner of the next span too.
    #[test]
    fn a_crash_bends_the_drawn_beam_where_the_contact_says() {
        for (name, turned) in [
            ("all one way", (|_| false) as fn(usize) -> bool),
            ("some the other way", |k| {
                k % 3 == 0 || (152..158).contains(&k)
            }),
        ] {
            // (the hatchback 4x4 at 130 km/h and 20 degrees, from z < 0 towards +z)
            let mut sim =
                crate::rail_tests::flat_sim(CarKind::Camoscio, 130.0, 20.0, 0.0, turned);
            drive(&mut sim, 3.0);
            let deepest = crate::contact::max_rail_deflection(&sim.changes);
            let bends = (&sim.changes, At::Now);
            assert!(deepest > 0.3, "{name}: the rail is bent {deepest:.2} m");
            let ps = flat_pieces(&sim);
            let (mut nodes, mut bent_pieces, mut turned_ends, mut spans, mut ends) =
                (0, 0, 0, 0, Vec::new());
            for (k, p) in ps.iter().enumerate() {
                // (1 m: three nodes)
                let push = [0, 1, 2].map(|n| sim.changes.bend(p.rail.unwrap(), n, At::Now));
                let Some(l) = line(p, bends) else {
                    assert!(
                        push == [0.0; 3],
                        "{name}: piece {k} is bent and drawn straight"
                    );
                    spans += 1;
                    turned_ends += (0..2).any(|e| shared_side(p, bends, e).is_some()) as usize;
                    continue;
                };
                assert_eq!(l.len(), 3, "{name}: piece {k} is split at its middle node");
                bent_pieces += 1;
                spans += 2;
                // The side kept is the piece's own: the car pushes towards +z, which is
                // the right of a piece built towards +x and the left of one built back.
                let want = if turned(k) { 1.0 } else { -1.0 };
                assert!(
                    push.iter().all(|q| q * want >= 0.0),
                    "{name}: piece {k} pushed {push:?}"
                );
                // Its middle node: where its bend says, away from the car.
                assert!(
                    (l[1][2] - push[1].abs()).abs() < 1e-3 && l[1][2] >= 0.0,
                    "{name}: piece {k} drawn at z {} for a bend of {}",
                    l[1][2],
                    push[1]
                );
                assert!((l[1][0] - 0.5 * (p.a[0] + p.b[0])).abs() < 1e-9 && l[1][1] == 0.0);
                nodes += 1;
                // Its ends: between its own bend there and the next piece's.
                for (e, q) in [(0, l[0]), (1, l[2])] {
                    let own = push[2 * e].abs();
                    let other: Vec<f64> = p.joined[e]
                        .iter()
                        .map(|j| j.pushes(bends)[0].abs())
                        .collect();
                    assert_eq!(
                        other.len(),
                        1,
                        "{name}: piece {k} is joined to one piece at each end"
                    );
                    let (lo, hi) = (own.min(other[0]), own.max(other[0]));
                    assert!(
                        q[2] >= lo - 1e-9 && q[2] <= hi + 1e-9 && hi - lo <= 0.2 * 0.25 + 1e-9,
                        "{name}: piece {k} end {e} drawn at z {} between {lo} and {hi}",
                        q[2]
                    );
                    ends.push(([p.a, p.b][e], q));
                }
            }
            // One beam: the end two pieces share is drawn at one point.
            for (at, q) in &ends {
                for (at2, q2) in &ends {
                    assert!(
                        at != at2 || (q[2] - q2[2]).abs() < 1e-12,
                        "{name}: the joint at x {} is drawn at z {} and {}",
                        at[0],
                        q[2],
                        q2[2]
                    );
                }
            }
            assert!(nodes >= 8, "{name}: {nodes} bent pieces");
            // The mesh: every beam vertex within the beam's half thickness of the line,
            // none on the car's side of the straight rail, the deepest where the bend is.
            let (b, bent) = rail_mesh(&ps, bends);
            assert_eq!(bent, bent_pieces + turned_ends);
            let posts = ps.iter().filter(|p| p.post).count();
            assert_eq!(b.pos.len() / 3, 10 * spans + 12 * posts, "{name}");
            assert!(shared_sides_are_its_own(&ps, bends) >= 16, "{name}");
            let widest = widest_slit(&b, |p| p[0].abs() < 149.0);
            assert!(widest < 1e-4, "{name}: a slit of {:.1} mm", 1e3 * widest);
            let zs: Vec<f32> = (0..b.pos.len())
                .filter(|&i| b.col[i] == RAIL)
                .map(|i| b.pos[i][2])
                .collect();
            let (lo, hi) = zs
                .iter()
                .fold((f32::MAX, f32::MIN), |m, &z| (m.0.min(z), m.1.max(z)));
            assert!(
                lo >= -0.0401 && (hi as f64 - deepest - 0.04).abs() < 1e-3,
                "{name}: beam from z {lo} to {hi}, bent {deepest}"
            );
            eprintln!("{name}: rail bent {deepest:.3} m, {bent_pieces} pieces drawn bent, {} triangles ({} straight)", b.pos.len() / 3, 10 * ps.len() + 12 * posts);
        }
    }

    /// The widest slit in a beam drawn [m]: how far a corner of a span's top edge, kept by
    /// `at`, lies from the nearest corner of another span.
    fn widest_slit(b: &MeshBuilder, at: impl Fn(&[f32; 3]) -> bool) -> f32 {
        let beam: Vec<[f32; 3]> = (0..b.pos.len())
            .filter(|&i| b.col[i] == RAIL)
            .map(|i| b.pos[i])
            .collect();
        // (a span is ten triangles)
        let spans: Vec<Vec<[f32; 3]>> = beam
            .chunks(30)
            .map(|s| s.iter().copied().filter(|p| p[1] > 0.77).collect())
            .collect();
        let mut widest = 0.0f32;
        for (k, s) in spans.iter().enumerate() {
            for p in s.iter().filter(|p| at(p)) {
                let next = spans
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| *j != k)
                    .flat_map(|(_, o)| o)
                    .map(|q| (p[0] - q[0]).hypot(p[2] - q[2]))
                    .fold(f32::MAX, f32::min);
                widest = widest.max(next);
            }
        }
        widest
    }

    /// The faces stand off on the piece's own side at each end that shares a direction, and
    /// how many do: turned to the other side the beam would be twisted.
    fn shared_sides_are_its_own(ps: &[Piece], bends: Bends) -> usize {
        let mut n = 0;
        for (p, e) in ps.iter().flat_map(|p| [(p, 0), (p, 1)]) {
            if let Some(s) = shared_side(p, bends, e) {
                let (dx, dz) = (p.b[0] - p.a[0], p.b[2] - p.a[2]);
                let own = (dx * s[1] - dz * s[0]) / dx.hypot(dz);
                assert!(own > 0.8, "end {e} of {p:?} stands off {s:?}");
                n += 1;
            }
        }
        n
    }

    /// No slit either (as after the crash above) on a sharp corner of the rail with a piece of 12 cm in it (in
    /// a corner of 52 and 23 degrees): a piece with one node, pushed as a whole, whichever
    /// way each piece was built.
    #[test]
    fn a_short_piece_in_a_corner_has_no_slits() {
        let mut pts = vec![[0.0f64, 0.0, 0.0]];
        for (len, yaw) in [
            (1.0, 0.0f64),
            (1.0, 0.0),
            (0.122, 52.0),
            (1.0, 75.0),
            (1.0, 75.0),
        ] {
            let [x, _, z] = pts[pts.len() - 1];
            let yaw = yaw.to_radians();
            pts.push([x + len * yaw.cos(), 0.0, z + len * yaw.sin()]);
        }
        for turned in 0..32 {
            let mut ps: Vec<Piece> = pieces(&pts).collect();
            for (k, p) in ps.iter_mut().enumerate() {
                if turned >> k & 1 == 1 {
                    std::mem::swap(&mut p.a, &mut p.b);
                }
            }
            let obstacles: Vec<_> = ps
                .iter()
                .map(|p| crate::layout::Obstacle {
                    shape: Shape::Segment {
                        a: [p.a[0], p.a[2]],
                        b: [p.b[0], p.b[2]],
                        r: 0.12,
                        y: crate::layout::RAIL_BEAM,
                    },
                    kind: ObstacleKind::Rail,
                })
                .collect();
            let layout = Layout {
                obstacles,
                ..Default::default()
            };
            link(&mut ps, &layout);
            for (o, side) in [(2, 1.0), (2, -1.0), (1, 1.0), (3, -1.0)] {
                let mut changes = Changes::default();
                spread_dent(&layout, &mut changes, o, 0, 0.5, side, 0);
                let bends = (&changes, At::Now);
                assert_eq!(shared_sides_are_its_own(&ps, bends), 8, "the four joints");
                // (the rail's own two ends have no next span)
                let (first, last) = (line(&ps[0], bends), line(&ps[4], bends));
                let ends = [
                    first.unwrap()[2 * (turned & 1)],
                    last.unwrap()[2 * (1 - (turned >> 4 & 1))],
                ];
                let widest = widest_slit(&rail_mesh(&ps, bends).0, |p| {
                    ends.iter()
                        .all(|q| (p[0] as f64 - q[0]).hypot(p[2] as f64 - q[2]) > 0.05)
                });
                assert!(
                    widest < 1e-4,
                    "pieces turned {turned:05b}, piece {o} hit: a slit of {:.1} mm",
                    1e3 * widest
                );
            }
        }
    }

    /// A straight piece, corner by corner: the beam's two faces 4 cm either side of its line,
    /// from 0.48 to 0.78 m, its top, and the post under its first end, behind the beam.
    #[test]
    fn a_straight_piece_of_rail() {
        let mut b = MeshBuilder::new();
        let mut p = pieces(&[[0.0; 3], [2.0, 0.0, 0.0]]).next().unwrap();
        assert!(p.post, "2 m of beam: a post");
        draw_straight(&mut b, &p);
        assert_eq!(b.pos.len(), 3 * (10 + 12));
        let near = |a: f32, of: &[f32]| of.iter().any(|v| (a - v).abs() < 1e-6);
        for q in &b.pos[..30] {
            assert!(
                near(q[0], &[0.0, 2.0])
                    && near(q[1], &[0.48, 0.62, 0.78])
                    && near(q[2], &[-0.04, 0.04]),
                "{q:?}"
            );
        }
        for q in &b.pos[30..] {
            assert!(
                near(q[0], &[-0.05, 0.05])
                    && near(q[1], &[-0.04, 0.76])
                    && near(q[2], &[-0.13, -0.03]),
                "{q:?}"
            );
        }
        p.post = false;
        let mut b = MeshBuilder::new();
        draw_straight(&mut b, &p);
        assert_eq!(b.pos.len(), 30, "no post, the beam alone");
    }

    /// Ten dents 1 m deep, spread over a road's rails, and what they add to the triangles drawn:
    /// each bent piece is split at its nodes. (The design note reckons about 110 triangles a
    /// dent.) The longest rail piece is shorter than `REACH`.
    #[test]
    fn ten_dents_and_their_triangles() {
        const DENTS: usize = 10;
        let road = country();
        let layout = crate::layout::Layout::road_scene(&road);
        let rail_obs: Vec<u32> = (0..layout.obstacles.len() as u32)
            .filter(|&i| layout.obstacles[i as usize].kind == ObstacleKind::Rail)
            .collect();
        let longest = rail_obs
            .iter()
            .map(|&i| match layout.obstacles[i as usize].shape {
                Shape::Segment { a, b, .. } => (b[0] - a[0]).hypot(b[1] - a[1]),
                _ => 0.0,
            })
            .fold(0.0, f64::max);
        assert!(longest < REACH, "a rail piece of {longest:.1} m");
        let mut changes = Changes::default();
        for d in 0..DENTS {
            let o = rail_obs[(2 * d + 1) * rail_obs.len() / (2 * DENTS)];
            spread_dent(&layout, &mut changes, o, 0, 1.0, 1.0, 0);
        }
        let bends = (&changes, At::Now);
        let (mut straight, mut dented, mut bent_pieces, mut chunks) = (0, 0, 0, 0);
        let mut sides = std::collections::BTreeMap::<_, Vec<[f64; 2]>>::new();
        crate::meshes::with_origin(road_view::scene_origin(&road), || {
            for &key in rail_chunks(&road.scene.rails).keys() {
                let ps = linked(&road, &layout, key);
                let s = rail_mesh(&ps, (&Changes::default(), At::Now)).0.pos.len() / 3;
                let (b, bent) = rail_mesh(&ps, bends);
                straight += s;
                dented += b.pos.len() / 3;
                bent_pieces += bent;
                chunks += (bent > 0) as usize;
                for (p, e) in ps.iter().flat_map(|p| [(p, 0), (p, 1)]) {
                    if let Some(s) = shared_side(p, bends, e) {
                        let at = [p.a, p.b][e].map(f64::to_bits);
                        sides.entry(at).or_default().push(s);
                    }
                }
            }
        });
        // (the two pieces of a joint stand off alike, also over a chunk's border; a
        // piece built the other way round has its left on the other side)
        assert!(sides.len() >= DENTS, "{} joints", sides.len());
        for (at, s) in &sides {
            assert!(
                s.len() == 2 && (s[0][0] * s[1][1] - s[0][1] * s[1][0]).abs() < 1e-9,
                "at {:?} the sides are {s:?}",
                at.map(f64::from_bits)
            );
        }
        let more = dented - straight;
        eprintln!("longest rail piece {longest:.2} m; {DENTS} dents 1 m deep bend {bent_pieces} pieces in {chunks} chunks: {more} triangles more than the {straight} of all the rails straight");
        assert!(bent_pieces >= DENTS && more <= 112 * DENTS, "{more} triangles more");
    }

    /// The system: a chunk's rail entity keeps its mesh while no rail is bent, takes a new
    /// one when a rail in it is bent (not one 300 m away), not again within a tenth of a
    /// second, and a chunk shown after the bend is drawn bent in the next frame.
    #[test]
    fn a_bend_makes_its_chunks_rails_again() {
        let road = country();
        let sim = Sim::on(&road);
        let chunks = rail_chunks(&road.scene.rails);
        let (&key, _) = chunks.iter().max_by(|a, b| a.1.total_cmp(b.1)).unwrap();
        let far = *chunks
            .keys()
            .find(|k| (k.0 - key.0).abs() > 1 || (k.1 - key.1).abs() > 1)
            .unwrap();
        let o = obstacle(&linked(&road, &sim.layout, key)[3], &sim.layout);
        let mut app = App::new();
        app.insert_resource(crate::SimRes(sim))
            .init_resource::<Time>()
            .init_resource::<crate::telemetry::Rewind>()
            .init_resource::<Assets<Mesh>>()
            .add_systems(Update, bend_rails);
        let spawn = |app: &mut App, key| {
            let rails = spawned(&road, &app.world().resource::<crate::SimRes>().0.layout, key);
            app.world_mut()
                .spawn((rails, Mesh3d::default()))
                .id()
        };
        let (e, e_far) = (spawn(&mut app, key), spawn(&mut app, far));
        let mesh = |app: &App, e: Entity| app.world().get::<Mesh3d>(e).unwrap().0.clone();
        let step = |app: &mut App, secs: f64| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f64(secs));
            app.update();
        };
        let dent = |app: &mut App, tick: u64, top: f64| {
            let sim = &mut app.world_mut().resource_mut::<crate::SimRes>().0;
            let layout = sim.layout.clone();
            sim.changes.from_tick(tick);
            spread_dent(&layout, &mut sim.changes, o, 0, top, 1.0, 0);
        };
        let replay = |app: &mut App, t: Option<f64>| {
            use crate::rewind::{Frame, Pose, NCH};
            let mut r = app.world_mut().resource_mut::<crate::telemetry::Rewind>();
            let p = Pose {
                p: Vec3::ZERO,
                q: Quat::IDENTITY,
            };
            for t in [0.0, 1.0] {
                r.ring.push(Frame::new(
                    t,
                    p,
                    [0.0; 3],
                    Vec3::ZERO,
                    [p; 4],
                    &[],
                    [0.0; NCH],
                    false,
                ));
            }
            r.view = r.ring.view_at(0.0, [0.0; 2]);
            assert!(r.view.is_some());
            r.active = t.is_some();
            r.head.t = t.unwrap_or(0.0);
        };
        step(&mut app, 1.0);
        assert!(
            mesh(&app, e) == Handle::default() && mesh(&app, e_far) == Handle::default(),
            "no bend: the meshes as built"
        );
        dent(&mut app, 500, 0.3);
        // (one job a frame: this chunk and any beside it)
        for _ in 0..4 {
            step(&mut app, 1.0);
        }
        let first = mesh(&app, e);
        assert!(
            first != Handle::default(),
            "the bent chunk's rails are made again"
        );
        assert!(
            mesh(&app, e_far) == Handle::default(),
            "a chunk away from the bend keeps its mesh"
        );
        assert!(
            app.world()
                .get::<bevy::camera::primitives::Aabb>(e)
                .is_some(),
            "with its box"
        );
        step(&mut app, 1.0);
        assert!(mesh(&app, e) == first, "nothing new: nothing made");
        let points = |app: &App, h: &Handle<Mesh>| {
            let m = app.world().resource::<Assets<Mesh>>().get(h).unwrap();
            m.attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
                .to_vec()
        };
        let first_dent = points(&app, &first);
        dent(&mut app, 1500, 0.5);
        step(&mut app, 0.03);
        let deeper = mesh(&app, e);
        assert!(deeper != first, "made again with the deeper bend");
        dent(&mut app, 1600, 0.7);
        step(&mut app, 0.03);
        assert!(
            mesh(&app, e) == deeper,
            "not again within a tenth of a second"
        );
        step(&mut app, 0.1);
        let second = mesh(&app, e);
        assert!(second != deeper, "then with the deepest");
        // (a chunk that comes into view after the bend)
        let late = spawn(&mut app, key);
        step(&mut app, 0.02);
        assert!(
            mesh(&app, late) != Handle::default(),
            "a chunk shown after the bend is drawn bent"
        );
        assert!(mesh(&app, e) == second);
        // (a replay: before the first dent straight, back to now bent)
        replay(&mut app, Some(0.0));
        step(&mut app, 1.0);
        assert!(
            !app.world().get::<ChunkRails>(e).unwrap().bent,
            "straight at a moment before"
        );
        // (between the first dent, at tick 500, and the next: as deep as it was then)
        replay(&mut app, Some(0.9));
        step(&mut app, 1.0);
        let then = mesh(&app, e);
        assert!(
            app.world().get::<ChunkRails>(e).unwrap().bent,
            "bent at a moment after"
        );
        replay(&mut app, Some(0.95));
        step(&mut app, 1.0);
        assert!(mesh(&app, e) == then, "the same bend, no new mesh");
        assert!(points(&app, &then) == first_dent, "as after the first dent");
        replay(&mut app, None);
        step(&mut app, 1.0);
        assert!(
            app.world().get::<ChunkRails>(e).unwrap().bent,
            "bent again, live"
        );
        let second = mesh(&app, e);
        // (the rails put back straight)
        app.world_mut()
            .resource_mut::<crate::SimRes>()
            .0
            .changes
            .clear();
        step(&mut app, 1.0);
        assert!(
            mesh(&app, e) != second && !app.world().get::<ChunkRails>(e).unwrap().bent,
            "straight again"
        );
    }

    /// A bend growing every frame beside a chunk's border: the chunk over the border, all
    /// its own rails straight, does not hold back the bent one, whichever comes first.
    #[test]
    fn a_straight_chunk_does_not_hold_back_the_bent_one() {
        let road = country();
        let sim = Sim::on(&road);
        let chunks = rail_chunks(&road.scene.rails);
        // A rail piece 4 to 14 m inside its chunk's border, with rails over the border.
        let (key, beside, o) = chunks
            .keys()
            .find_map(|&key| {
                let beside = (key.0 + 1, key.1);
                chunks.get(&beside)?;
                let edge = Ground::chunk(&road, key).area[1];
                let p = linked(&road, &sim.layout, key)
                    .into_iter()
                    .find(|p| (4.0..14.0).contains(&(edge - p.a[0].max(p.b[0]))))?;
                Some((key, beside, obstacle(&p, &sim.layout)))
            })
            .expect("a rail beside a chunk's border");
        let mut app = App::new();
        app.insert_resource(crate::SimRes(sim))
            .init_resource::<Time>()
            .init_resource::<crate::telemetry::Rewind>()
            .init_resource::<Assets<Mesh>>()
            .add_systems(Update, bend_rails);
        let ids = [beside, key, beside].map(|k| {
            let rails = spawned(&road, &app.world().resource::<crate::SimRes>().0.layout, k);
            app.world_mut()
                .spawn((rails, Mesh3d::default()))
                .id()
        });
        // (the car over the border, so the straight chunk is the nearer one)
        let q = Ground::chunk(&road, beside).area;
        app.world_mut().resource_mut::<crate::SimRes>().0.teleport(
            0,
            [q[0] + 100.0, q[2] + 100.0],
            0.0,
        );
        let mut made = 0;
        let mut was = Handle::default();
        for f in 0..60 {
            {
                let sim = &mut app.world_mut().resource_mut::<crate::SimRes>().0;
                let layout = sim.layout.clone();
                spread_dent(
                    &layout,
                    &mut sim.changes,
                    o,
                    0,
                    0.1 + 0.002 * f as f64,
                    1.0,
                    0,
                );
            }
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
            app.update();
            let now = app.world().get::<Mesh3d>(ids[1]).unwrap().0.clone();
            made += (now != was) as usize;
            was = now;
        }
        assert!((7..=10).contains(&made), "made {made} times in a second");
        assert!(
            app.world().get::<Mesh3d>(ids[0]).unwrap().0 == Handle::default(),
            "the straight chunk keeps its mesh"
        );
    }
}
