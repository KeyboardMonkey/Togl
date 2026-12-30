//! A small reader for SVG path data, so the icons need no font and no image.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    /// Two control points and the end point.
    Cubic([f32; 6]),
    Close,
}

struct Reader<'a> {
    s: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn skip(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b',' | b'\n') {
            self.i += 1;
        }
    }

    fn number(&mut self) -> Option<f32> {
        self.skip();
        let start = self.i;
        let mut dot = false;
        while let Some(&c) = self.s.get(self.i) {
            match c {
                b'-' if self.i == start => {}
                b'.' if !dot => dot = true,
                b'0'..=b'9' => {}
                _ => break,
            }
            self.i += 1;
        }
        std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok()
    }

    /// Arc flags may be written without a separator after them.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let c = *self.s.get(self.i)?;
        self.i += 1;
        match c {
            b'0' => Some(false),
            b'1' => Some(true),
            _ => None,
        }
    }
}

/// Adds a circular arc as curves of a quarter turn or less.
fn arc(out: &mut Vec<Seg>, from: (f32, f32), to: (f32, f32), radius: f32, large: bool, sweep: bool) {
    let (hx, hy) = ((to.0 - from.0) / 2.0, (to.1 - from.1) / 2.0);
    let half = hx.hypot(hy);
    if half == 0.0 {
        return;
    }
    // A radius that is too short grows until it spans the two points.
    let r = radius.abs().max(half);
    let up = (r * r - half * half).max(0.0).sqrt() / half * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = (from.0 + hx - hy * up, from.1 + hy + hx * up);
    let start = (from.1 - cy).atan2(from.0 - cx);
    let mut turn = (to.1 - cy).atan2(to.0 - cx) - start;
    let full = std::f32::consts::TAU;
    if sweep && turn < 0.0 {
        turn += full;
    } else if !sweep && turn > 0.0 {
        turn -= full;
    }
    let n = (turn.abs() / (full / 4.0) - 0.001).ceil().max(1.0);
    let step = turn / n;
    let k = 4.0 / 3.0 * (step / 4.0).tan() * r;
    for i in 0..n as usize {
        let (a, b) = (start + step * i as f32, start + step * (i + 1) as f32);
        let (ax, ay, bx, by) = (cx + r * a.cos(), cy + r * a.sin(), cx + r * b.cos(), cy + r * b.sin());
        let curve = [ax - k * a.sin(), ay + k * a.cos(), bx + k * b.sin(), by - k * b.cos(), bx, by];
        out.push(Seg::Cubic(curve));
    }
}

/// Parses the commands M L H V C A Z, absolute and relative. Returns `None`
/// for anything else.
pub fn parse(path: &str) -> Option<Vec<Seg>> {
    let mut r = Reader { s: path.as_bytes(), i: 0 };
    let mut out = Vec::new();
    let (mut x, mut y, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut cmd = 0u8;
    loop {
        r.skip();
        let Some(&c) = r.s.get(r.i) else { return Some(out) };
        if c.is_ascii_alphabetic() {
            cmd = c;
            r.i += 1;
        } else if cmd == b'M' {
            cmd = b'L';
        } else if cmd == b'm' {
            cmd = b'l';
        } else if matches!(cmd, 0 | b'z' | b'Z') {
            return None;
        }
        let (dx, dy) = if cmd.is_ascii_lowercase() { (x, y) } else { (0.0, 0.0) };
        match cmd.to_ascii_uppercase() {
            b'M' => {
                x = r.number()? + dx;
                y = r.number()? + dy;
                (sx, sy) = (x, y);
                out.push(Seg::Move(x, y));
            }
            b'L' => {
                x = r.number()? + dx;
                y = r.number()? + dy;
                out.push(Seg::Line(x, y));
            }
            b'H' => {
                x = r.number()? + dx;
                out.push(Seg::Line(x, y));
            }
            b'V' => {
                y = r.number()? + dy;
                out.push(Seg::Line(x, y));
            }
            b'C' => {
                let mut p = [0.0; 6];
                for (i, v) in p.iter_mut().enumerate() {
                    *v = r.number()? + if i % 2 == 0 { dx } else { dy };
                }
                (x, y) = (p[4], p[5]);
                out.push(Seg::Cubic(p));
            }
            b'A' => {
                let radius = r.number()?;
                r.number()?;
                r.number()?;
                let (large, sweep) = (r.flag()?, r.flag()?);
                let from = (x, y);
                x = r.number()? + dx;
                y = r.number()? + dy;
                arc(&mut out, from, (x, y), radius, large, sweep);
            }
            b'Z' => {
                (x, y) = (sx, sy);
                out.push(Seg::Close);
            }
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_relative_and_packed_numbers() {
        let p = parse("M12 3v2M5.6 5.6l1.4-1.4").unwrap();
        assert_eq!(p[1], Seg::Line(12.0, 5.0));
        assert_eq!(p[3], Seg::Line(7.0, 4.2));
        let a = parse("M20 11a8 8 0 0 0-14.5-3.5z").unwrap();
        assert_eq!(a.last(), Some(&Seg::Close));
    }

    #[test]
    fn arcs_become_curves_on_the_circle() {
        // Three quarters of a circle around 0, 0, one way and the other.
        for (path, passes) in [("M5 0A5 5 0 1 1 0-5", (-5.0, 0.0)), ("M0-5A5 5 0 1 0 5 0", (-5.0, 0.0))] {
            let p = parse(path).unwrap();
            assert_eq!(p.len(), 4, "{path}");
            let ends: Vec<(f32, f32)> =
                p.iter().filter_map(|s| if let Seg::Cubic(c) = s { Some((c[4], c[5])) } else { None }).collect();
            assert!(ends.iter().all(|e| (e.0.hypot(e.1) - 5.0).abs() < 0.001));
            assert!(ends.iter().any(|e| (e.0 - passes.0).abs() < 0.001 && (e.1 - passes.1).abs() < 0.001), "{ends:?}");
        }
        // A quarter needs one curve.
        assert_eq!(parse("M5 0A5 5 0 0 1 0 5").unwrap().len(), 2);
    }

    #[test]
    fn refuses_nonsense() {
        assert!(parse("Q1 2 3 4").is_none());
        assert!(parse("M1").is_none());
        assert!(parse("1 2").is_none());
    }

    #[test]
    fn every_icon_can_be_drawn() {
        for t in crate::tiles::ALL {
            assert!(!parse(crate::icons::tile(t)).unwrap().is_empty(), "{t:?}");
        }
        for i in crate::icons::OTHERS {
            assert!(!parse(i).unwrap().is_empty());
        }
    }
}
