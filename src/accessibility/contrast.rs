// SiteOne Crawler - Suggest a color that passes the contrast requirement
// (c) Jan Reges <jan.reges@siteone.cz>
//
// A contrast finding is only useful with a color to use instead: the closest one of the same hue
// that passes, for the text and, as the alternative, for the background.

use serde::{Deserialize, Serialize};

use crate::accessibility::page_audit::Contrast;

/// Measured colors of a component and what would pass.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContrastAdvice {
    pub text: String,
    pub background: String,
    pub ratio: f64,
    pub required: f64,
    pub font: String,
    /// The closest passing text color on the same background, and its ratio.
    pub better_text: Option<(String, f64)>,
    /// The closest passing background for the same text, and its ratio.
    pub better_background: Option<(String, f64)>,
}

impl ContrastAdvice {
    pub fn of(contrast: &Contrast) -> Option<Self> {
        let text = parse(&contrast.fg)?;
        let background = parse(&contrast.bg)?;
        let required = contrast.required.unwrap_or(4.5);
        Some(Self {
            text: contrast.fg.clone(),
            background: contrast.bg.clone(),
            ratio: contrast.ratio.unwrap_or_else(|| round(ratio(text, background))),
            required,
            font: contrast.font.clone(),
            better_text: closest(text, background, required),
            better_background: closest(background, text, required),
        })
    }
}

type Rgb = [f64; 3];

fn parse(color: &str) -> Option<Rgb> {
    let hex = color.trim().strip_prefix('#')?;
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok().map(f64::from);
    Some([channel(0)?, channel(2)?, channel(4)?])
}

fn hex(color: Rgb) -> String {
    let [r, g, b] = color.map(|c| c.round().clamp(0.0, 255.0) as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Relative luminance as WCAG defines it.
fn luminance(color: Rgb) -> f64 {
    let [r, g, b] = color.map(|c| {
        let c = c / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn ratio(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Rounded down, so that a ratio just below a limit is never shown as the limit.
fn round(ratio: f64) -> f64 {
    (ratio * 100.0).floor() / 100.0
}

/// The color closest to `color` that has the required ratio to `other`, on the way to black or to
/// white, whichever needs the smaller change. `None` when neither gets there or it passes already.
fn closest(color: Rgb, other: Rgb, required: f64) -> Option<(String, f64)> {
    if ratio(color, other) >= required {
        return None;
    }
    let towards = |target: f64| {
        (1..=100).find_map(|step| {
            let share = f64::from(step) / 100.0;
            // Rounded to a real color before it is measured.
            let mixed = color.map(|c| (c + (target - c) * share).round());
            (ratio(mixed, other) >= required).then_some((step, mixed))
        })
    };
    let (_, best) = [towards(0.0), towards(255.0)]
        .into_iter()
        .flatten()
        .min_by_key(|(step, _)| *step)?;
    Some((hex(best), round(ratio(best, other))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn advice(fg: &str, bg: &str, required: f64) -> ContrastAdvice {
        ContrastAdvice::of(&Contrast {
            fg: fg.to_string(),
            bg: bg.to_string(),
            ratio: None,
            required: Some(required),
            font: String::new(),
        })
        .unwrap()
    }

    #[test]
    fn ratios_match_the_definition() {
        assert_eq!(advice("#000000", "#ffffff", 4.5).ratio, 21.0);
        assert_eq!(advice("#777777", "#ffffff", 4.5).ratio, 4.47);
        assert_eq!(advice("#767676", "#ffffff", 4.5).ratio, 4.54);
    }

    #[test]
    fn a_suggestion_passes_and_is_close() {
        for (fg, bg, required) in [
            ("#777777", "#ffffff", 4.5),
            ("#ffffff", "#ff9900", 4.5),
            ("#555555", "#17181c", 4.5),
            ("#4e79a7", "#4e79a7", 3.0),
            ("#808080", "#808080", 4.5),
        ] {
            let advice = advice(fg, bg, required);
            let mut suggestions = 0;
            for (color, ratio_to_other) in advice.better_text.iter().chain(&advice.better_background) {
                assert!(*ratio_to_other >= required, "{fg} on {bg}: {color}");
                suggestions += 1;
            }
            assert!(suggestions > 0, "{fg} on {bg}");
        }
        // Nearly passing, so nearly the same color.
        assert_eq!(advice("#777777", "#ffffff", 4.5).better_text.unwrap().0, "#767676");
        // Dark background: the text gets lighter, not darker.
        let (lighter, _) = advice("#555555", "#17181c", 4.5).better_text.unwrap();
        assert!(luminance(parse(&lighter).unwrap()) > luminance(parse("#555555").unwrap()));
    }

    #[test]
    fn a_color_that_passes_needs_no_suggestion() {
        let advice = advice("#000000", "#ffffff", 4.5);
        assert!(advice.better_text.is_none() && advice.better_background.is_none());
    }

    #[test]
    fn unknown_notations_are_refused() {
        for color in ["", "red", "#fff", "#gggggg", "#éé00", "rgb(0,0,0)"] {
            assert!(parse(color).is_none(), "{color}");
        }
    }
}
