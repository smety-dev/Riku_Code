
use ratatui::{
    style::{Color, Style},
    text::{Line, Span},
};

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

pub fn render_fox() -> Vec<Line<'static>> {
    FOX.iter()
        .map(|row| {
            let pixels: Vec<Span<'static>> = row
                .chars()
                .map(|pixel| {
                    let color = match pixel {
                        '1' => Color::Rgb(240, 138, 57),
                        '2' => Color::Rgb(162, 77, 48),
                        '3' => Color::Rgb(33, 28, 32),
                        '4' => Color::Rgb(255, 226, 191),
                        _ => return Span::raw("  "),
                    };

                    Span::styled(
                        "██",
                        Style::default().fg(color),
                    )
                })
                .collect();

            Line::from(pixels)
        })
        .collect()
}
