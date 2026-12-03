//! Server-Side Ad Insertion
//!
//! Values of `imp.ssai`: whether server-side ad insertion (e.g., stitching an ad into an
//! audio or video stream) is in use, and the impact of this on asset and tracker retrieval.

use crate::spec_list;

spec_list! {
    /// Status unknown
    UNKNOWN = 0 => "Status Unknown",

    /// All client-side (i.e., not server-side)
    CLIENT_SIDE = 1 => "All Client-Side",

    /// Assets stitched server-side but tracking pixels fired client-side
    SERVER_SIDE_STITCHED_CLIENT_TRACKING = 2 => "Assets Stitched Server-Side, Tracking Pixels Fired Client-Side",

    /// All server-side
    SERVER_SIDE = 3 => "All Server-Side",
}
