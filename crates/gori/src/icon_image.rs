use std::ptr;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::AnyThread;
use objc2_app_kit::{
    NSBaselineOffsetAttributeName, NSBezierPath, NSBitmapImageRep, NSColor, NSDeviceRGBColorSpace,
    NSFont, NSFontAttributeName, NSFontWeightMedium, NSGraphicsContext, NSImage, NSLineCapStyle,
};
use objc2_foundation::{
    ns_string, NSAttributedString, NSDictionary, NSNumber, NSPoint, NSSize, NSString,
};

const FONT_SIZE: f64 = 17.0;
const BASELINE_OFFSET: f64 = -1.5;

const SIZE: NSSize = NSSize {
    width: 16.0,
    height: 22.0,
};
const PIXELS_PER_POINT: f64 = 2.0;

type Stroke = [NSPoint; 2];

const LETTER_WIDTH: f64 = 2.0;
// The strokes with no length in V lie on its left side, where they do not show.
const VIETNAMESE: [Stroke; 4] = [
    stroke(3.25, 16.5, 8.0, 6.0),
    stroke(8.0, 6.0, 12.75, 16.5),
    stroke(3.25, 16.5, 3.25, 16.5),
    stroke(5.5, 11.5, 5.5, 11.5),
];
const ENGLISH: [Stroke; 4] = [
    stroke(5.0, 16.5, 5.0, 6.0),
    stroke(5.0, 6.0, 11.5, 6.0),
    stroke(5.0, 16.5, 11.5, 16.5),
    stroke(5.0, 11.5, 10.5, 11.5),
];
const CHECK_MARK: [Stroke; 2] = [stroke(2.5, 10.5, 6.3, 6.5), stroke(6.3, 6.5, 13.5, 16.0)];

const BAR_WIDTH: f64 = 1.5;
const BAR_LENGTH: f64 = 4.0;
const TRACK: Stroke = stroke(3.0, 2.25, 13.0, 2.25);
const TRACK_ALPHA: f64 = 0.2;

const fn stroke(start_x: f64, start_y: f64, end_x: f64, end_y: f64) -> Stroke {
    [
        NSPoint {
            x: start_x,
            y: start_y,
        },
        NSPoint { x: end_x, y: end_y },
    ]
}

/// Makes the menu bar text about as tall as the icons next to it. It has no color of its own, so
/// macOS keeps it readable on light and dark menu bars.
pub fn status_text(title: &NSString) -> Retained<NSAttributedString> {
    let font = NSFont::systemFontOfSize_weight(FONT_SIZE, unsafe { NSFontWeightMedium });
    let offset = NSNumber::new_f64(BASELINE_OFFSET);
    let attributes = NSDictionary::<NSString, AnyObject>::from_slices(
        &[unsafe { NSFontAttributeName }, unsafe {
            NSBaselineOffsetAttributeName
        }],
        &[font.as_ref(), offset.as_ref()],
    );
    unsafe { NSAttributedString::new_with_attributes(title, &attributes) }
}

/// Draws the mode letter, with a sliding bar below it when there is a bar position.
/// An English share of zero shows V, and a share of one shows E.
pub fn letter(english_share: f64, bar_position: Option<f64>) -> Option<Retained<NSImage>> {
    let image = template_image(|| {
        draw_strokes(&letter_strokes(english_share), LETTER_WIDTH, 1.0);
        if let Some(position) = bar_position {
            draw_strokes(&[TRACK], BAR_WIDTH, TRACK_ALPHA);
            draw_strokes(&[bar_stroke(position)], BAR_WIDTH, 1.0);
        }
    })?;
    let name = if english_share < 0.5 {
        ns_string!("V")
    } else {
        ns_string!("E")
    };
    image.setAccessibilityDescription(Some(name));
    Some(image)
}

/// Draws the check mark that shows Gori has restarted after an update.
pub fn check_mark() -> Option<Retained<NSImage>> {
    template_image(|| draw_strokes(&CHECK_MARK, LETTER_WIDTH, 1.0))
}

fn letter_strokes(english_share: f64) -> [Stroke; 4] {
    std::array::from_fn(|index| {
        let [v_start, v_end] = VIETNAMESE[index];
        let [e_start, e_end] = ENGLISH[index];
        [
            point_between(v_start, e_start, english_share),
            point_between(v_end, e_end, english_share),
        ]
    })
}

fn bar_stroke(position: f64) -> Stroke {
    let [track_start, track_end] = TRACK;
    let start_x = track_start.x + position * (track_end.x - track_start.x - BAR_LENGTH);
    stroke(start_x, track_start.y, start_x + BAR_LENGTH, track_start.y)
}

fn point_between(from: NSPoint, to: NSPoint, share: f64) -> NSPoint {
    NSPoint {
        x: from.x + share * (to.x - from.x),
        y: from.y + share * (to.y - from.y),
    }
}

fn draw_strokes(strokes: &[Stroke], width: f64, alpha: f64) {
    let path = NSBezierPath::bezierPath();
    path.setLineWidth(width);
    path.setLineCapStyle(NSLineCapStyle::Round);
    for [start, end] in strokes {
        path.moveToPoint(*start);
        path.lineToPoint(*end);
    }
    NSColor::colorWithWhite_alpha(0.0, alpha).set();
    path.stroke();
}

/// Creates an image that macOS colors to match the menu bar.
/// Returns `None` if the image cannot be drawn.
fn template_image(draw: impl FnOnce()) -> Option<Retained<NSImage>> {
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            ptr::null_mut(),
            (SIZE.width * PIXELS_PER_POINT) as isize,
            (SIZE.height * PIXELS_PER_POINT) as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            0,
            0,
        )
    }?;
    bitmap.setSize(SIZE);
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
    NSGraphicsContext::setCurrentContext(Some(&context));
    draw();
    NSGraphicsContext::setCurrentContext(None);

    let image = NSImage::initWithSize(NSImage::alloc(), SIZE);
    image.addRepresentation(&bitmap);
    image.setTemplate(true);
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_starts_as_v_and_ends_as_e() {
        assert_eq!(letter_strokes(0.0), VIETNAMESE);
        assert_eq!(letter_strokes(1.0), ENGLISH);
    }

    #[test]
    fn every_stroke_end_is_halfway_in_the_middle_of_a_switch() {
        let expected = [
            stroke(4.125, 16.5, 6.5, 6.0),
            stroke(6.5, 6.0, 12.125, 11.25),
            stroke(4.125, 16.5, 7.375, 16.5),
            stroke(5.25, 11.5, 8.0, 11.5),
        ];
        assert_eq!(letter_strokes(0.5), expected);
    }

    #[test]
    fn the_letter_stays_in_one_piece_during_a_switch() {
        for step in 0..=20 {
            let [side, base, top, middle] = letter_strokes(f64::from(step) / 20.0);
            assert_eq!(side[1], base[0], "step {step}");
            assert_eq!(side[0], top[0], "step {step}");
            let height_share = (middle[0].y - side[0].y) / (side[1].y - side[0].y);
            let side_x = side[0].x + height_share * (side[1].x - side[0].x);
            assert!((middle[0].x - side_x).abs() < 0.05, "step {step}");
        }
    }

    #[test]
    fn the_bar_slides_from_one_end_of_the_track_to_the_other() {
        let [track_start, track_end] = TRACK;
        assert_eq!(bar_stroke(0.0)[0], track_start);
        assert_eq!(bar_stroke(0.5), stroke(6.0, 2.25, 10.0, 2.25));
        assert_eq!(bar_stroke(1.0)[1], track_end);
    }

    #[test]
    fn the_bar_never_touches_the_letter() {
        let letter_bottom = VIETNAMESE[0][1].y - LETTER_WIDTH / 2.0;
        let bar_top = TRACK[0].y + BAR_WIDTH / 2.0;
        assert!(letter_bottom - bar_top >= 1.0);
    }
}
