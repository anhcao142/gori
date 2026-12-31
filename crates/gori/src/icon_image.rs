use std::f64::consts::TAU;
use std::ptr;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::AnyThread;
use objc2_app_kit::{
    NSAttributedStringNSStringDrawing, NSBaselineOffsetAttributeName, NSBezierPath,
    NSBitmapImageRep, NSColor, NSDeviceRGBColorSpace, NSFont, NSFontAttributeName,
    NSFontWeightMedium, NSForegroundColorAttributeName, NSGraphicsContext, NSImage, NSLineCapStyle,
    NSLineJoinStyle,
};
use objc2_foundation::{
    ns_string, NSAttributedString, NSDictionary, NSMutableAttributedString, NSNumber, NSPoint,
    NSRange, NSSize, NSString,
};

use crate::status_icon::LOADING_FRAME_COUNT;

const FONT_SIZE: f64 = 17.0;
const BASELINE_OFFSET: f64 = -1.5;

const SIZE: NSSize = NSSize {
    width: 16.0,
    height: 22.0,
};
const CENTER: NSPoint = NSPoint { x: 8.0, y: 11.0 };
const PIXELS_PER_POINT: f64 = 2.0;
// The status bar button draws its title higher than the same letter drawn as an image.
const TITLE_RISE: f64 = 1.0;
const SWITCH_DISTANCE: f64 = 14.0;
const SPOKE_START: f64 = 3.2;
const SPOKE_END: f64 = 6.2;
const LINE_WIDTH: f64 = 1.7;
const CHECK_MARK: [NSPoint; 3] = [
    NSPoint { x: 2.5, y: 10.5 },
    NSPoint { x: 6.3, y: 6.5 },
    NSPoint { x: 13.5, y: 16.0 },
];

/// Makes the menu bar letter about as tall as the icons next to it. It has no color of its own, so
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

/// Draws one frame of the switch between V and E. An English share of zero shows V,
/// and a share of one shows E.
pub fn switching(english_share: f64) -> Option<Retained<NSImage>> {
    let share = english_share * english_share * (3.0 - 2.0 * english_share);
    template_image(|| {
        draw_letter(ns_string!("V"), 1.0 - share, share * SWITCH_DISTANCE);
        draw_letter(ns_string!("E"), share, (share - 1.0) * SWITCH_DISTANCE);
    })
}

/// Draws one frame of the loading animation. The frame number sets which spoke is brightest.
pub fn loading(frame: usize) -> Option<Retained<NSImage>> {
    template_image(|| {
        for spoke in 0..LOADING_FRAME_COUNT {
            let age = (frame + LOADING_FRAME_COUNT - spoke) % LOADING_FRAME_COUNT;
            let alpha = 1.0 - 0.8 * age as f64 / (LOADING_FRAME_COUNT - 1) as f64;
            let (sin, cos) = (TAU * spoke as f64 / LOADING_FRAME_COUNT as f64).sin_cos();
            let points = [SPOKE_START, SPOKE_END].map(|radius| NSPoint {
                x: CENTER.x + radius * sin,
                y: CENTER.y + radius * cos,
            });
            draw_line(&points, alpha);
        }
    })
}

/// Draws the check mark that shows Gori has restarted after an update.
pub fn check_mark() -> Option<Retained<NSImage>> {
    template_image(|| draw_line(&CHECK_MARK, 1.0))
}

fn draw_letter(letter: &NSString, alpha: f64, rise: f64) {
    let text = NSMutableAttributedString::from_attributed_nsstring(&status_text(letter));
    unsafe {
        text.addAttribute_value_range(
            NSForegroundColorAttributeName,
            &black(alpha),
            NSRange::new(0, text.length()),
        );
    }
    text.drawAtPoint(NSPoint {
        x: (SIZE.width - text.size().width) / 2.0,
        y: TITLE_RISE + rise,
    });
}

fn draw_line(points: &[NSPoint], alpha: f64) {
    let path = NSBezierPath::bezierPath();
    path.setLineWidth(LINE_WIDTH);
    path.setLineCapStyle(NSLineCapStyle::Round);
    path.setLineJoinStyle(NSLineJoinStyle::Round);
    path.moveToPoint(points[0]);
    for point in &points[1..] {
        path.lineToPoint(*point);
    }
    black(alpha).set();
    path.stroke();
}

fn black(alpha: f64) -> Retained<NSColor> {
    NSColor::colorWithWhite_alpha(0.0, alpha)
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
