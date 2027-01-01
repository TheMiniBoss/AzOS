//! Strips along the edges of a screen, in pixels.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
}

impl Area {
    /// The strip of this height along an edge.
    pub fn strip(self, edge: Edge, height: i32) -> Area {
        match edge {
            Edge::Top => Area {
                bottom: self.top + height,
                ..self
            },
            Edge::Bottom => Area {
                top: self.bottom - height,
                ..self
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strip_stays_at_its_edge() {
        let screen = Area {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1032,
        };
        let top = screen.strip(Edge::Top, 32);
        let bottom = screen.strip(Edge::Bottom, 80);
        assert_eq!((top.top, top.bottom), (0, 32));
        assert_eq!((bottom.top, bottom.bottom, bottom.left), (952, 1032, -1920));
    }
}
