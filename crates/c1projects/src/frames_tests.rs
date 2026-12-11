//! Tests of frames: how each frames a photo, and the library.

use super::*;

fn exact(w_mm: u32, h_mm: u32, mat_mm: u32, fit: Fit) -> FrameType {
    FrameType {
        id: FrameTypeId::new(),
        name: "f".into(),
        size: FrameSize::Exact { w_mm, h_mm, turns: true },
        mat_mm,
        face_mm: 20,
        fit,
        outer: false,
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn an_exact_frame_fits_a_photo_of_another_shape_with_the_mat_wider_on_one_side() {
    // 50×70 turned wide (70×50) for a 3:2 photo: the opening 60 × 40 in, the photo 60 wide.
    let f = exact(500, 700, 50, Fit::Fit).framing(1.5, None);
    assert_eq!(f.glass, (700.0, 500.0));
    assert!(close(f.opening.0, 600.0) && close(f.opening.1, 400.0));
    assert!(!f.fitted && f.crop == 0.0);
    // A square photo in it: 40 × 40, the mat 15 cm at the sides.
    let f = exact(500, 700, 50, Fit::Fit).framing(1.0, None);
    assert_eq!(f.glass, (500.0, 700.0));
    assert!(close(f.opening.0, 400.0) && close(f.opening.1, 400.0) && f.fitted);
    assert_eq!(f.outer(), (540.0, 740.0));
}

#[test]
fn an_exact_frame_that_fills_crops_the_photo_to_the_frames_shape() {
    // A square opening (40 × 40 in a 50×50) and a 3:2 photo: a third of its width is cut.
    let f = exact(500, 500, 50, Fit::Fill).framing(1.5, None);
    assert_eq!(f.opening, (400.0, 400.0));
    assert!(close(f.crop, 1.0 / 3.0), "{}", f.crop);
    // A print's own choice over the frame's.
    let fitted = exact(500, 500, 50, Fit::Fill).framing(1.5, Some(Fit::Fit));
    assert!(fitted.fitted && fitted.crop == 0.0);
    // With no mat the photo fills the glass.
    let bare = exact(500, 700, 0, Fit::Fill).framing(1.5, None);
    assert_eq!(bare.opening, (700.0, 500.0));
    assert!(bare.crop > 0.0);
}

#[test]
fn a_frame_by_its_long_edge_matches_the_photo_rounded_up_to_a_centimetre() {
    let f = FrameType {
        id: FrameTypeId::new(),
        name: "long".into(),
        size: FrameSize::LongEdge { long_mm: 500 },
        mat_mm: 50,
        face_mm: 20,
        fit: Fit::Fill,
        outer: false,
    };
    // A 3:2 photo: 40 wide, 26.67 high; the glass 50 × 36.67, up to 37 cm.
    let wide = f.framing(1.5, None);
    assert_eq!(wide.glass, (500.0, 370.0));
    assert!(close(wide.opening.0, 400.0) && close(wide.opening.1, 400.0 / 1.5));
    assert!(!wide.fitted && wide.crop == 0.0, "never fitted nor cropped, whatever its fit");
    // Upright, it turns; a side already whole stays.
    let upright = f.framing(2.0 / 3.0, None);
    assert_eq!(upright.glass, (370.0, 500.0));
    let square = f.framing(1.0, None);
    assert_eq!(square.glass, (500.0, 500.0));
}

#[test]
fn a_frame_says_what_is_wrong_with_it() {
    assert!(exact(500, 700, 50, Fit::Fit).problem().is_none());
    assert!(exact(40, 700, 0, Fit::Fit).problem().is_some());
    assert!(exact(500, 700, 260, Fit::Fit).problem().is_some(), "the mat leaves no room");
    let unnamed = FrameType { name: "  ".into(), ..exact(500, 700, 50, Fit::Fit) };
    assert!(unnamed.problem().is_some());
    let newer: FrameType =
        serde_json::from_str(r#"{"id":"00000000-0000-0000-0000-000000000001","name":"n","size":{"type":"oval"}}"#)
            .unwrap();
    assert!(!newer.is_known() && newer.problem().is_some());
}

#[test]
fn an_earlier_builds_frame_reads_as_the_same_frame_each_time() {
    let a = FrameType::legacy(PrintSize::Standard { w_mm: 500, h_mm: 700 }, 50, 20);
    let b = FrameType::legacy(PrintSize::Standard { w_mm: 500, h_mm: 700 }, 50, 20);
    assert_eq!(a, b);
    assert_eq!(a.name, "50×70, mat 5");
    let custom = FrameType::legacy(PrintSize::Custom { w_mm: 400, h_mm: 900 }, 0, 20);
    assert_ne!(custom.id, a.id);
    assert_eq!(custom.size, FrameSize::Exact { w_mm: 400, h_mm: 900, turns: false });
    assert_eq!(custom.name, "40×90 as given, no mat");
}

#[test]
fn the_library_starts_with_frames_and_keeps_and_drops_them() {
    let mut lib = Library::seeded();
    assert_eq!(lib.frames.len(), 8);
    assert!(lib.frames.iter().all(|f| f.problem().is_none()));
    let mut f = exact(300, 300, 30, Fit::Fill);
    f.name = "  Square  ".into();
    lib.save_frame(f.clone()).unwrap();
    assert_eq!(lib.frames.last().unwrap().name, "Square");
    lib.save_frame(FrameType { mat_mm: 40, ..f.clone() }).unwrap();
    assert_eq!(lib.frames.len(), 9);
    assert_eq!(lib.frames.last().unwrap().mat_mm, 40);
    assert!(lib.save_frame(FrameType { mat_mm: 200, ..f.clone() }).is_err());
    lib.remove_frame(f.id).unwrap();
    assert!(lib.remove_frame(f.id).is_err());
    let back: Library = serde_json::from_str(&serde_json::to_string(&lib).unwrap()).unwrap();
    assert_eq!(back, lib);
}

#[test]
fn an_outer_size_has_the_face_inside_it() {
    let glass = exact(500, 700, 50, Fit::Fit);
    let outer =
        FrameType { outer: true, size: FrameSize::Exact { w_mm: 540, h_mm: 740, turns: true }, ..glass.clone() };
    let (a, b) = (glass.framing(1.5, None), outer.framing(1.5, None));
    // 54×74 outer with a 2 cm face is 50×70 glass: the same frame.
    assert_eq!((a.glass, a.opening, a.outer()), (b.glass, b.opening, b.outer()));
    assert_eq!(b.outer(), (740.0, 540.0));
    // By its long edge: the outer edge 50 cm, the outer short side up to a whole cm.
    let long = FrameType { outer: true, size: FrameSize::LongEdge { long_mm: 500 }, ..glass.clone() };
    let f = long.framing(1.5, None);
    assert_eq!(f.outer().0, 500.0);
    assert!(close(f.outer().1 % 10.0, 0.0) && f.outer().1 >= (500.0 - 140.0) / 1.5 + 140.0);
    assert!(close(f.opening.0, 500.0 - 140.0) && close(f.opening.0 / f.opening.1, 1.5));
    // The face counts in what is left for the photo.
    let tight =
        FrameType { outer: true, size: FrameSize::Exact { w_mm: 140, h_mm: 140, turns: false }, ..glass.clone() };
    assert_eq!(tight.problem(), Some("the face and the mat leave no room for the photo"));
    assert!(FrameType { outer: false, ..tight.clone() }.problem().is_none());
    // An earlier build's frame (no `outer`) is the glass's; the library starts outer.
    let old: FrameType = serde_json::from_str(r#"{"id":"00000000-0000-0000-0000-000000000001","name":"x","size":{"type":"exact","w_mm":500,"h_mm":700,"turns":true},"mat_mm":50,"face_mm":20}"#).unwrap();
    assert!(!old.outer);
    assert!(Library::seeded().frames.iter().all(|f| f.outer));
}
