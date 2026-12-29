//! The step between the game's frame and that of the model files (GLB, glTF 2.0 binary).
//!
//! The game's frame is X forward, Y up, Z right; glTF's is Z forward, Y up, X left. The
//! step between them is one quarter turn about Y, made by the functions of `axes` and
//! nowhere else: a swap and a change of sign, so exact in both directions.

/// Models written as such files, for the tests.
#[cfg(test)]
mod write;
#[cfg(test)]
pub use write::*;

/// Between the game's axes and glTF's.
pub mod axes {
    use bevy::math::Quat;
    #[cfg(test)]
    use bevy::math::Vec3;

    /// A point or a direction of the game in glTF's axes.
    pub fn vector(p: [f32; 3]) -> [f32; 3] {
        [-p[2], p[1], p[0]]
    }

    /// `vector` undone.
    pub fn vector_back(p: [f32; 3]) -> [f32; 3] {
        [p[2], p[1], -p[0]]
    }

    /// A rotation of the game's in glTF's axes, for a part whose own points are converted
    /// too: the same angle about the converted axis. (For the tests, which write models.)
    #[cfg(test)]
    pub fn rotation(q: Quat) -> Quat {
        let [x, y, z] = vector([q.x, q.y, q.z]);
        Quat::from_xyzw(x, y, z, q.w)
    }

    /// `rotation` undone.
    pub fn rotation_back(q: Quat) -> Quat {
        let [x, y, z] = vector_back([q.x, q.y, q.z]);
        Quat::from_xyzw(x, y, z, q.w)
    }

    /// Scales along a part's own axes, in glTF's order. (The same.)
    #[cfg(test)]
    pub fn scale(s: Vec3) -> Vec3 {
        Vec3::new(s.z, s.y, s.x)
    }
}
