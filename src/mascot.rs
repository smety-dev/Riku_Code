use ratatui::{
    style::{Color, Style},
    text::{Line, Span},
};

use crate::app::Mood;

pub const ORANGE: Color = Color::Rgb(240, 138, 57);
pub const BACKGROUND: Color = Color::Rgb(12, 16, 22);
const FOX: &[&str] = &[
    "1100000000011",
    "1210000000121",
    "1221000001221",
    "1111100011111",
    "0111111111110",
    "0113311133110",
    "0111111111110",
    "0044111114400",
    "0004443444000",
    "0000444440000",
    "0000044400000",
];

fn pixel(row: usize, column: usize, mood: Mood) -> Color {
    let code = if mood != Mood::Awake && row == 5 {
        b"0111111111110"[column]
    } else if mood != Mood::Awake && row == 6 {
        b"0113311133110"[column]
    } else {
        FOX.get(row).map_or(b'0', |line| line.as_bytes()[column])
    };
    match code {
        b'1' => ORANGE,
        b'2' => Color::Rgb(162, 77, 48),
        b'3' => Color::Rgb(33, 28, 32),
        b'4' => Color::Rgb(255, 226, 191),
        _ => BACKGROUND,
    }
}

// Each half-block represents two pixels vertically. This keeps the
// original mascot compact while preserving its proportions.
pub fn render_fox(mood: Mood) -> Vec<Line<'static>> {
    (0..FOX.len()).step_by(2).map(|row| {
        Line::from((0..13).map(|column| {
            Span::styled("▀", Style::default()
                .fg(pixel(row, column, mood))
                .bg(pixel(row + 1, column, mood)))
        }).collect::<Vec<_>>())
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_frame_has_fixed_dimensions() {
        for mood in [Mood::Awake, Mood::Blink, Mood::Sleeping] {
            let lines = render_fox(mood);
            assert_eq!(lines.len(), 6);
            assert!(lines.iter().all(|line| line.width() == 13));
        }
    }

    #[test]
    fn blinking_changes_eye_pixels() {
        assert_ne!(pixel(5, 3, Mood::Awake), pixel(5, 3, Mood::Blink));
    }
}
