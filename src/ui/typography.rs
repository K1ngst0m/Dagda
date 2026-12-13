use super::*;
use unicode_segmentation::UnicodeSegmentation;

fn breakable(a: &str, b: &str) -> bool {
    let l = a.chars().next().unwrap_or(' ');
    let r = b.chars().next().unwrap_or(' ');
    !"(（【「『《〈［".contains(l)
        && !"，。：；！？、）】」』》〉］ー….,!?;:".contains(r)
        && (l.is_whitespace() || l as u32 >= 0x2e80 || r as u32 >= 0x2e80)
}

impl Ui {
    pub(super) fn vector_text(&self, s: &str, bold: bool) -> bool {
        self.canvas.height() > H
            && s.chars().all(|c| {
                self.fonts[bold as usize].glyph_id(c).0 != 0
                    || self
                        .fallback
                        .as_ref()
                        .is_some_and(|font| font.glyph_id(c).0 != 0)
            })
    }
    pub(super) fn measure(&self, s: &str, size: f32, bold: bool) -> f32 {
        if let Some(width) = self
            .art
            .font
            .as_ref()
            .filter(|_| !self.vector_text(s, bold))
            .and_then(|f| f.span(s))
            .filter(|n| *n > 0 && *n <= 4096)
        {
            return width as f32 * size / 20.;
        }
        let primary = &self.fonts[bold as usize];
        s.chars()
            .map(|ch| {
                let f = if primary.glyph_id(ch).0 == 0 {
                    self.fallback.as_ref().unwrap_or(primary)
                } else {
                    primary
                };
                f.as_scaled(size).h_advance(f.glyph_id(ch))
            })
            .sum()
    }
    pub(super) fn pixels(&self, s: &str, px: f32) -> i32 {
        self.measure(&self.strings.get(s), Self::type_size(px), true)
            .ceil() as i32
    }
    pub(super) fn fit(&self, s: &str, size: f32, bold: bool, max: i32) -> Option<String> {
        let min = (size * 0.72).max(15.).min(size);
        let fits = |text: &str| self.measure(text, min, bold) <= max as f32;
        if fits(s) {
            return None;
        }
        let mut line = String::new();
        for g in s.graphemes(true) {
            let end = line.len();
            line.push_str(g);
            line.push('…');
            if !fits(&line) {
                line.truncate(end);
                break;
            }
            line.pop();
        }
        line.push('…');
        Some(line)
    }
    pub(super) fn wrap(
        &self,
        lines: &[String],
        px: f32,
        bold: bool,
        width: i32,
        count: usize,
    ) -> Vec<String> {
        let mut out = Vec::new();
        for line in lines {
            let text = self.strings.get(line);
            let mut s = text.trim();
            while !s.is_empty() && out.len() < count {
                if out.len() + 1 == count
                    || self.measure(s, Self::type_size(px), bold) <= width as f32
                {
                    out.push(s.to_owned());
                    break;
                }
                let mut end = 0;
                let mut legal = 0;
                let mut last = "";
                for (i, g) in s.grapheme_indices(true) {
                    if i > 0 && breakable(last, g) {
                        legal = i
                    }
                    if i > 0
                        && self.measure(&s[..i + g.len()], Self::type_size(px), bold) > width as f32
                    {
                        break;
                    }
                    end = i + g.len();
                    last = g;
                }
                let (a, b) = s.split_at(if legal > 0 { legal } else { end });
                out.push(a.trim_end().into());
                s = b.trim_start();
            }
        }
        out
    }
}
#[test]
fn japanese_line_boundaries() {
    assert!(breakable("東", "京"));
    assert!(!breakable("「", "東"));
    assert!(!breakable("京", "。"));
    assert!(!breakable("a", "b"));
}
