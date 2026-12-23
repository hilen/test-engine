//! 2 frames of a video mixed into 1, what the export does around a cut with
//! a blend.

/// One plane of a frame. Each row takes `stride` bytes.
pub struct Plane<'a> {
    pub data:   &'a [u8],
    pub stride: usize,
}

/// Mixes the first `width` samples of every row of 2 planes into `target`,
/// which has `target_stride` bytes a row. `part` is how much of the mix is
/// `over`, from 0, nothing, to 256, all of it.
pub fn mix_plane(
    target: &mut [u8],
    target_stride: usize,
    width: usize,
    out: &Plane,
    over: &Plane,
    part: u32,
) {
    if width == 0 || target_stride < width || out.stride < width || over.stride < width {
        return;
    }
    let part = part.min(256);
    let kept = 256 - part;
    let rows = target
        .chunks_mut(target_stride)
        .zip(out.data.chunks(out.stride).zip(over.data.chunks(over.stride)));
    for (line, (out, over)) in rows {
        for (sample, (out, over)) in line.iter_mut().zip(out.iter().zip(over)).take(width) {
            let value = (u32::from(*out) * kept + u32::from(*over) * part + 128) >> 8;
            *sample = u8::try_from(value).expect("a mean of 2 samples fits u8");
        }
    }
}

#[cfg(test)]
mod test {
    use crate::{Plane, mix_plane};

    /// The strides differ and the padding after a row stays as it is.
    #[test]
    fn a_mix_goes_from_one_plane_to_the_other() {
        let out = Plane {
            data:   &[0, 100, 9, 200, 255, 9],
            stride: 3,
        };
        let over = Plane {
            data:   &[255, 200, 200, 0],
            stride: 2,
        };
        let mixed = |part: u32| {
            let mut target = [7_u8; 8];
            mix_plane(&mut target, 4, 2, &out, &over, part);
            target
        };
        assert_eq!(mixed(0), [0, 100, 7, 7, 200, 255, 7, 7]);
        assert_eq!(mixed(128), [128, 150, 7, 7, 200, 128, 7, 7]);
        assert_eq!(mixed(256), [255, 200, 7, 7, 200, 0, 7, 7]);
        assert_eq!(mixed(999), mixed(256));
    }
}
