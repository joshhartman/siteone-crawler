// SiteOne Crawler - WCAG success criteria and the laws that refer to them
// (c) Jan Reges <jan.reges@siteone.cz>
//
// Every accessibility law the audit reports on names a version and level of WCAG, so each of them
// is a filter over the table of success criteria below (levels A and AA; level AAA is not
// required anywhere and not audited).

use std::fmt;

/// WCAG version in which a criterion first appeared, or against which a site is judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Version {
    V20,
    V21,
    V22,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    A,
    AA,
}

/// The standard the audit judges a site against, e.g. WCAG 2.2 level AA.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Standard {
    pub version: Version,
    pub level: Level,
}

/// Values of `--accessibility-standard`.
pub const STANDARD_VALUES: &[&str] = &["wcag22aa", "wcag22a", "wcag21aa", "wcag21a", "wcag20aa", "wcag20a"];

impl Default for Standard {
    fn default() -> Self {
        Standard {
            version: Version::V22,
            level: Level::AA,
        }
    }
}

impl fmt::Display for Standard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let level = match self.level {
            Level::A => "A",
            Level::AA => "AA",
        };
        write!(f, "WCAG {} Level {}", self.version, level)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Version::V20 => "2.0",
            Version::V21 => "2.1",
            Version::V22 => "2.2",
        })
    }
}

impl Standard {
    /// Parse an option value; `None` for one that is not in `STANDARD_VALUES`.
    pub fn parse(value: &str) -> Option<Self> {
        let rest = value.trim().to_ascii_lowercase();
        let rest = rest.strip_prefix("wcag")?;
        let (version, level) = rest.split_at_checked(2)?;
        Some(Standard {
            version: match version {
                "20" => Version::V20,
                "21" => Version::V21,
                "22" => Version::V22,
                _ => return None,
            },
            level: match level {
                "a" => Level::A,
                "aa" => Level::AA,
                _ => return None,
            },
        })
    }

    /// The option value for it.
    pub fn id(&self) -> String {
        self.to_string()
            .to_lowercase()
            .replace(" level ", "")
            .replace([' ', '.'], "")
    }

    /// The axe-core tags to run. Best practices always run; the report keeps them apart.
    pub fn engine_tags(&self) -> Vec<&'static str> {
        let mut tags = Vec::new();
        for (version, a, aa) in [
            (Version::V20, "wcag2a", "wcag2aa"),
            (Version::V21, "wcag21a", "wcag21aa"),
            (Version::V22, "wcag22a", "wcag22aa"),
        ] {
            if version <= self.version {
                tags.push(a);
                if self.level == Level::AA {
                    tags.push(aa);
                }
            }
        }
        tags.push("best-practice");
        tags
    }

    pub fn includes(&self, criterion: &Criterion) -> bool {
        criterion.version <= self.version && criterion.level <= self.level
    }

    /// Whether a rule belongs to the standard: one of its criteria does, or
    /// it has none (a best practice).
    pub fn includes_rule(&self, rule: &str) -> bool {
        let criteria = crate::accessibility::guide::criteria_of(rule);
        criteria.is_empty() || criteria.iter().any(|c| self.includes(c))
    }

    /// The criteria a site is judged by, in the order of WCAG.
    pub fn criteria(&self) -> impl Iterator<Item = &'static Criterion> {
        let standard = *self;
        CRITERIA.iter().filter(move |c| standard.includes(c))
    }
}

/// How much of a criterion the audit can decide without a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Automation {
    /// The typical failures are found automatically; a person still confirms the rest.
    Partly,
    /// Only a person can decide.
    Manual,
}

/// One WCAG success criterion.
#[derive(Debug)]
pub struct Criterion {
    pub number: &'static str,
    pub name: &'static str,
    pub level: Level,
    pub version: Version,
    /// Last part of its W3C "Understanding" page.
    pub slug: &'static str,
    pub automation: Automation,
    /// How a person checks it.
    pub manual_check: &'static str,
}

impl Criterion {
    pub fn understanding_url(&self) -> String {
        format!("https://www.w3.org/WAI/WCAG22/Understanding/{}.html", self.slug)
    }

    pub fn level_name(&self) -> &'static str {
        match self.level {
            Level::A => "A",
            Level::AA => "AA",
        }
    }
}

pub fn criterion(number: &str) -> Option<&'static Criterion> {
    CRITERIA.iter().find(|c| c.number == number)
}

/// The criterion of an axe-core tag such as `wcag143` or `wcag1412`.
pub fn criterion_of_tag(tag: &str) -> Option<&'static Criterion> {
    let digits = tag.strip_prefix("wcag")?;
    if digits.len() < 3 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    criterion(&format!("{}.{}.{}", &digits[..1], &digits[1..2], &digits[2..]))
}

/// A law or policy, and the WCAG version and level it asks for.
#[derive(Debug)]
pub struct Regulation {
    pub name: &'static str,
    pub applies_to: &'static str,
    pub standard: Standard,
    pub note: &'static str,
}

const WCAG20AA: Standard = Standard {
    version: Version::V20,
    level: Level::AA,
};
const WCAG21AA: Standard = Standard {
    version: Version::V21,
    level: Level::AA,
};
const WCAG22AA: Standard = Standard {
    version: Version::V22,
    level: Level::AA,
};

/// Checked against the official sources in December 2026. EN 301 549 moves to WCAG 2.2 once the
/// Official Journal of the EU cites version 4.1.1.
pub const REGULATIONS: &[Regulation] = &[
    Regulation {
        name: "ADA Title II (USA)",
        applies_to: "State and local governments and what vendors run for them",
        standard: WCAG21AA,
        note: "28 CFR Part 35, Subpart H. A rule of April 2026 set the start dates 26 April 2027 (population of 50,000 or more) and 26 April 2028 (smaller entities and special districts). Dates have changed before, so check ada.gov.",
    },
    Regulation {
        name: "ADA Title III (USA)",
        applies_to: "Businesses open to the public",
        standard: WCAG21AA,
        note: "No regulation names a technical standard; this report uses WCAG 2.1 Level AA as a benchmark. Settlements and court orders have used WCAG 2.0 or 2.1 Level AA.",
    },
    Regulation {
        name: "Section 508 (USA)",
        applies_to: "Technology that federal agencies develop, buy or use",
        standard: WCAG20AA,
        note: "Revised 508 Standards, 36 CFR Part 1194 (E205.4). Chapters 3 to 6 add requirements that a website scan does not cover.",
    },
    Regulation {
        name: "Section 504, HHS (USA)",
        applies_to: "Recipients of funding from the Department of Health and Human Services",
        standard: WCAG21AA,
        note: "45 CFR Part 84, Subpart I. A rule of May 2026 set the start dates 11 May 2027 (15 or more employees) and 10 May 2028 (fewer than 15). Dates have changed before, so check hhs.gov.",
    },
    Regulation {
        name: "EN 301 549 (EU)",
        applies_to: "Public bodies in the EU (Web Accessibility Directive)",
        standard: WCAG21AA,
        note: "Based on version 3.2.1, clause 9 (WCAG 2.1 Level AA). Version 4.1.1 of September 2026 uses WCAG 2.2 Level AA. It gives a presumption of conformity once the EU Official Journal cites it.",
    },
    Regulation {
        name: "PSBAR 2018 (UK)",
        applies_to: "Public sector bodies",
        standard: WCAG22AA,
        note: "Public Sector Bodies Accessibility Regulations. They point to the current W3C guidelines at Levels A and AA. Government monitoring tests against WCAG 2.2 Level AA.",
    },
];

macro_rules! criteria {
    ($($number:literal $name:literal $level:ident $version:ident $automation:ident $slug:literal $check:literal;)*) => {
        &[$(Criterion {
            number: $number,
            name: $name,
            level: Level::$level,
            version: Version::$version,
            automation: Automation::$automation,
            slug: $slug,
            manual_check: $check,
        }),*]
    };
}

/// Success criteria of levels A and AA in WCAG 2.2, in order. 4.1.1 Parsing is left out: W3C
/// removed it from WCAG 2.2 and considers it always satisfied in the older versions.
#[rustfmt::skip]
pub const CRITERIA: &[Criterion] = criteria![
    "1.1.1" "Non-text Content" A V20 Partly "non-text-content"
        "Look at each meaningful image, icon and chart and read its alternative text. Does the text give the same information? Decorative images need an empty alt attribute.";
    "1.2.1" "Audio-only and Video-only (Prerecorded)" A V20 Manual "audio-only-and-video-only-prerecorded"
        "Find recordings that are only sound or only picture. Each needs a transcript, or an audio track that tells what the silent video shows.";
    "1.2.2" "Captions (Prerecorded)" A V20 Partly "captions-prerecorded"
        "Play each video with the captions on. They must be complete, in sync, and include who speaks and important sounds. Uncorrected automatic captions are not enough.";
    "1.2.3" "Audio Description or Media Alternative (Prerecorded)" A V20 Manual "audio-description-or-media-alternative-prerecorded"
        "Listen to each video without looking. If you miss something that is only shown, it needs an audio description or a full text alternative.";
    "1.2.4" "Captions (Live)" AA V20 Manual "captions-live"
        "Check that live streams with sound have live captions.";
    "1.2.5" "Audio Description (Prerecorded)" AA V20 Manual "audio-description-prerecorded"
        "Check that videos with information that is only shown offer an audio-described version.";
    "1.3.1" "Info and Relationships" A V20 Partly "info-and-relationships"
        "Compare what you see with the markup: what looks like a heading, list, table or group of fields must be marked up as one.";
    "1.3.2" "Meaningful Sequence" A V20 Manual "meaningful-sequence"
        "Read the page with a screen reader or with style sheets turned off. The order must still make sense.";
    "1.3.3" "Sensory Characteristics" A V20 Manual "sensory-characteristics"
        "Look for instructions such as \"use the round button on the right\". They must also work without seeing shape, colour or position.";
    "1.3.4" "Orientation" AA V21 Manual "orientation"
        "Turn a phone or tablet. The page must work in portrait and in landscape.";
    "1.3.5" "Identify Input Purpose" AA V21 Partly "identify-input-purpose"
        "Fields that ask for the user's own data (name, e-mail, address, phone) need the matching autocomplete attribute.";
    "1.4.1" "Use of Color" A V20 Partly "use-of-color"
        "View the page in greyscale. Links in text, required fields, errors, states and charts must still be recognisable.";
    "1.4.2" "Audio Control" A V20 Partly "audio-control"
        "Check that sound which starts by itself for more than three seconds can be paused or muted near the top of the page.";
    "1.4.3" "Contrast (Minimum)" AA V20 Partly "contrast-minimum"
        "Measure text on photos, gradients and videos by hand. It needs a contrast of 4.5:1, or 3:1 for large text (24 px, or 18.7 px bold).";
    "1.4.4" "Resize Text" AA V20 Partly "resize-text"
        "Zoom the browser to 200 %. All text must stay readable and all functions usable.";
    "1.4.5" "Images of Text" AA V20 Manual "images-of-text"
        "Look for text inside images. Use real text instead; logos are allowed.";
    "1.4.10" "Reflow" AA V21 Partly "reflow"
        "Zoom to 400 % in a window 1280 pixels wide. Content must fit without scrolling sideways; tables, maps and diagrams are exempt.";
    "1.4.11" "Non-text Contrast" AA V21 Manual "non-text-contrast"
        "Measure borders of fields, icons, focus outlines and parts of charts. They need a contrast of 3:1 against what is next to them.";
    "1.4.12" "Text Spacing" AA V21 Partly "text-spacing"
        "Apply a text spacing bookmarklet. No text may be cut off or overlap.";
    "1.4.13" "Content on Hover or Focus" AA V21 Manual "content-on-hover-or-focus"
        "Open each tooltip and hover menu. It must close with Escape, stay open while the pointer is on it, and not vanish by itself.";
    "2.1.1" "Keyboard" A V20 Partly "keyboard"
        "Put the mouse away. Every menu, dialog, form and widget must work with Tab, Shift+Tab, Enter, Space, arrow keys and Escape.";
    "2.1.2" "No Keyboard Trap" A V20 Partly "no-keyboard-trap"
        "Tab through the whole page, including embedded players and maps. You must always be able to move on.";
    "2.1.4" "Character Key Shortcuts" A V21 Manual "character-key-shortcuts"
        "If single letters or digits trigger functions, there must be a way to turn them off or change them.";
    "2.2.1" "Timing Adjustable" A V20 Partly "timing-adjustable"
        "Find time limits such as session timeouts. Users must be able to turn off, adjust or extend them.";
    "2.2.2" "Pause, Stop, Hide" A V20 Partly "pause-stop-hide"
        "Carousels, tickers and animations that run longer than five seconds need a pause button.";
    "2.3.1" "Three Flashes or Below Threshold" A V20 Manual "three-flashes-or-below-threshold"
        "Make sure nothing flashes more than three times per second, videos included.";
    "2.4.1" "Bypass Blocks" A V20 Partly "bypass-blocks"
        "Press Tab once on a fresh page. A \"Skip to content\" link should appear and work; landmarks and headings help as well.";
    "2.4.2" "Page Titled" A V20 Partly "page-titled"
        "Read the title of the browser tab. It must say what this page is about, not only the name of the site.";
    "2.4.3" "Focus Order" A V20 Manual "focus-order"
        "Tab through the page. The order must follow the content, and focus must move into an opened dialog and back when it closes.";
    "2.4.4" "Link Purpose (In Context)" A V20 Partly "link-purpose-in-context"
        "Read each link with its sentence or list item. It must be clear where it goes.";
    "2.4.5" "Multiple Ways" AA V20 Manual "multiple-ways"
        "Check that pages can be found in at least two ways, such as navigation and search or a sitemap. Steps of a process are exempt.";
    "2.4.6" "Headings and Labels" AA V20 Manual "headings-and-labels"
        "Read only the headings and field labels. Each must describe what follows.";
    "2.4.7" "Focus Visible" AA V20 Partly "focus-visible"
        "Tab through the page. You must always see where you are, in every browser you support.";
    "2.4.11" "Focus Not Obscured (Minimum)" AA V22 Partly "focus-not-obscured-minimum"
        "Tab through the page and watch for sticky headers, chat buttons and cookie bars that cover the focused element completely.";
    "2.5.1" "Pointer Gestures" A V21 Manual "pointer-gestures"
        "Anything that needs a swipe or pinch, such as a carousel or map, also needs simple buttons.";
    "2.5.2" "Pointer Cancellation" A V21 Manual "pointer-cancellation"
        "Press the mouse button on a control, move away and release. The action must not run.";
    "2.5.3" "Label in Name" A V21 Partly "label-in-name"
        "The visible text of a control must be part of its accessible name, so that voice control users can say what they see.";
    "2.5.4" "Motion Actuation" A V21 Manual "motion-actuation"
        "Functions triggered by shaking or tilting a device need a button as well, and a way to turn the motion off.";
    "2.5.7" "Dragging Movements" AA V22 Manual "dragging-movements"
        "Everything that works by dragging, such as sliders, sortable lists and maps, must also work with single clicks.";
    "2.5.8" "Target Size (Minimum)" AA V22 Partly "target-size-minimum"
        "Buttons and links outside of text must be at least 24 by 24 CSS pixels, or have that much space around them.";
    "3.1.1" "Language of Page" A V20 Partly "language-of-page"
        "The lang attribute must match the language the page is really written in.";
    "3.1.2" "Language of Parts" AA V20 Partly "language-of-parts"
        "Passages in another language need their own lang attribute. Names and common loanwords do not.";
    "3.2.1" "On Focus" A V20 Manual "on-focus"
        "Tab to each control. Focus alone must not open a page, submit a form or move you elsewhere.";
    "3.2.2" "On Input" A V20 Manual "on-input"
        "Change each field and select box. Nothing unexpected may happen, such as loading another page, unless the page said so before.";
    "3.2.3" "Consistent Navigation" AA V20 Manual "consistent-navigation"
        "Compare several pages. Repeated menus must keep the same order.";
    "3.2.4" "Consistent Identification" AA V20 Manual "consistent-identification"
        "Controls with the same function must have the same name on all pages, for example always \"Search\".";
    "3.2.6" "Consistent Help" A V22 Manual "consistent-help"
        "Contact details, chat and help links must be in the same place on every page that has them.";
    "3.3.1" "Error Identification" A V20 Manual "error-identification"
        "Submit each form with mistakes. The message must say in text which field is wrong and why.";
    "3.3.2" "Labels or Instructions" A V20 Partly "labels-or-instructions"
        "Every field needs a visible label, and required fields and formats must be explained before the user fills them in.";
    "3.3.3" "Error Suggestion" AA V20 Manual "error-suggestion"
        "Error messages must say how to correct the mistake, for example the expected date format.";
    "3.3.4" "Error Prevention (Legal, Financial, Data)" AA V20 Manual "error-prevention-legal-financial-data"
        "Orders, contracts and changes of personal data must be reversible, checked, or confirmed before they are sent.";
    "3.3.7" "Redundant Entry" A V22 Manual "redundant-entry"
        "Within one process, users must not have to type the same information twice. Offer it for selection or fill it in.";
    "3.3.8" "Accessible Authentication (Minimum)" AA V22 Manual "accessible-authentication-minimum"
        "Signing in must not depend on remembering or transcribing. Allow password managers and pasting; avoid puzzles.";
    "4.1.2" "Name, Role, Value" A V20 Partly "name-role-value"
        "Go through custom widgets with a screen reader. Each must announce what it is, its name, and its state when it changes.";
    "4.1.3" "Status Messages" AA V21 Manual "status-messages"
        "Messages such as \"Added to cart\" or \"3 results\" must be announced by a screen reader without moving the focus.";
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_criteria_of_each_standard_are_complete() {
        // WCAG 2.0 has 38 criteria at levels A and AA, 2.1 has 50; both without 4.1.1 here.
        assert_eq!(WCAG20AA.criteria().count(), 37);
        assert_eq!(WCAG21AA.criteria().count(), 49);
        assert_eq!(WCAG22AA.criteria().count(), 55);
        let wcag20a = Standard::parse("wcag20a").unwrap();
        assert_eq!(wcag20a.criteria().count(), 24);
    }

    #[test]
    fn criteria_are_in_order_and_unique() {
        let keys: Vec<Vec<u32>> = CRITERIA
            .iter()
            .map(|c| c.number.split('.').map(|n| n.parse().unwrap()).collect())
            .collect();
        assert!(keys.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn every_option_value_parses() {
        for value in STANDARD_VALUES {
            assert_eq!(Standard::parse(value).unwrap().id(), *value);
        }
        assert_eq!(Standard::parse("wcag22aa"), Some(Standard::default()));
        for value in ["", "wcag", "wcag23aa", "wcag22aaa", "22aa", "wcagé2aa"] {
            assert_eq!(Standard::parse(value), None, "{value}");
        }
    }

    #[test]
    fn engine_tags_follow_the_standard() {
        assert_eq!(WCAG20AA.engine_tags(), ["wcag2a", "wcag2aa", "best-practice"]);
        assert_eq!(
            Standard::parse("wcag21a").unwrap().engine_tags(),
            ["wcag2a", "wcag21a", "best-practice"]
        );
        assert_eq!(WCAG22AA.engine_tags().len(), 7);
    }

    #[test]
    fn a_tag_names_its_criterion() {
        assert_eq!(criterion_of_tag("wcag143").unwrap().number, "1.4.3");
        assert_eq!(criterion_of_tag("wcag1412").unwrap().number, "1.4.12");
        assert!(criterion_of_tag("wcag2aa").is_none());
        assert!(criterion_of_tag("wcag411").is_none());
        assert!(criterion_of_tag("best-practice").is_none());
    }
}
